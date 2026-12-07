//! The iPhone app behind a Windows notification from Phone Link («Enlace
//! Móvil»), so the drop can show it as WhatsApp, Mensajes or Teléfono with
//! its own logo instead of all under Phone Link (Settings › iPhone, «Avisos
//! del iPhone con su app», off unless switched on). Pure: only what Windows'
//! notification listener gives — the sending app's id (AppUserModelID), its
//! display name and the toast's text lines. The listener gives no images,
//! launch arguments, tag or group (Microsoft Learn, "Notification listener:
//! Access all notifications":
//! <https://learn.microsoft.com/windows/apps/design/shell/tiles-and-notifications/notification-listener>,
//! which reads `AppInfo.DisplayInfo.DisplayName` and the binding's text
//! elements, first one as the title).
//!
//! What Phone Link's toasts are known to carry (no Microsoft document says;
//! read from open-source tools that read them, MIT licensed, December 2026):
//!
//! - The app id: Phone Link's package `Microsoft.YourPhone_8wekyb3d8bbwe`
//!   (`!App`), or — for a phone app's notifications — one id per phone app,
//!   `Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_<bundle id>`,
//!   e.g. `…_com.apple.MobileSMS`, `…_com.microsoft.Office.Outlook`, and
//!   sometimes a GUID instead of the bundle id; on Windows 11 also the Cross
//!   Device Experience Host, `MicrosoftWindows.CrossDevice_cw5n1h2txyewy!App`
//!   (benjamin-di/otp-clipboard, `NotificationSource.cs` and its tests:
//!   <https://github.com/benjamin-di/otp-clipboard>).
//! - The text, iPhone: the phone app's name as its first line, then the
//!   sender, then the message — "Messages / Example Sender / 638251 is your
//!   verification code." — or the app's name and the message alone (the same
//!   project's `OtpParserTests.cs`, "Multi-line iOS Phone Link toast format";
//!   Phone Link's own feed labels its cards the same way, "Messages  Bank  Your
//!   code is 654321", `PhoneLinkNotificationReaderTests.cs`).
//! - Calls: Phone Link rings with its own toast (caller and "Incoming call",
//!   Answer and Decline buttons), which `calls` already reads; the buttons
//!   cannot be pressed by another app.
//!
//! So the app is found, most reliable first: the bundle id in the app id (a
//! table of common iPhone apps), the display name Windows gives when it is
//! one of those apps, a first line that is one of those apps' names (taken
//! off the text: what is left is sender and message), and — none of them —
//! a call read in the text, which is the iPhone's Phone app. An app outside
//! the table is named only by a bundle id Windows gives a name for; else the
//! notification stays Phone Link's, as before.
//!
//! Nothing here keeps or logs the text.

use serde::Serialize;

use crate::actions::normalize;
use crate::calls;

/// ASTRA's own app ids for iPhone apps start so ("iphone:whatsapp"). Never a
/// Windows app id: nothing of Windows (its banner switch) is done with them.
pub const PREFIX: &str = "iphone:";

/// Phone Link's packages (lower case), as the start of an app id.
const PACKAGES: &[&str] = &["microsoft.yourphone_", "microsoftwindows.crossdevice_"];

/// What comes before a phone app's bundle id in Phone Link's per-app ids.
const PER_APP: &str = "yourphonenotifications_";

/// A common iPhone app: ASTRA's key (its logo in the UI), the name it shows
/// when nothing else names it, the names it goes by on an iPhone in the
/// languages ASTRA speaks and a few more (normalised), and its bundle ids.
struct Known {
    key: &'static str,
    name: &'static str,
    names: &'static [&'static str],
    bundles: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known {
        key: "messages",
        name: "Messages",
        names: &[
            "messages",
            "mensajes",
            "missatges",
            "imessage",
            "nachrichten",
            "messaggi",
            "mensagens",
        ],
        bundles: &["com.apple.MobileSMS"],
    },
    Known {
        key: "phone",
        name: "Phone",
        names: &["phone", "telefono", "telefon", "telephone", "telefone"],
        bundles: &["com.apple.mobilephone"],
    },
    Known {
        key: "facetime",
        name: "FaceTime",
        names: &["facetime"],
        bundles: &["com.apple.facetime"],
    },
    Known {
        key: "mail",
        name: "Mail",
        names: &["mail", "correo", "correu"],
        bundles: &["com.apple.mobilemail"],
    },
    Known {
        key: "calendar",
        name: "Calendar",
        names: &["calendar", "calendario", "calendari", "calendrier", "kalender"],
        bundles: &["com.apple.mobilecal"],
    },
    Known {
        key: "reminders",
        name: "Reminders",
        names: &[
            "reminders",
            "recordatorios",
            "recordatoris",
            "rappels",
            "erinnerungen",
            "promemoria",
            "lembretes",
        ],
        bundles: &["com.apple.reminders"],
    },
    Known {
        key: "findmy",
        name: "Find My",
        names: &["find my", "buscar", "localiser", "wo ist", "dov e", "encontrar"],
        bundles: &["com.apple.findmy"],
    },
    Known {
        key: "whatsapp",
        name: "WhatsApp",
        names: &["whatsapp", "whatsapp business"],
        bundles: &["net.whatsapp.WhatsApp", "net.whatsapp.WhatsAppSMB"],
    },
    Known {
        key: "telegram",
        name: "Telegram",
        names: &["telegram"],
        bundles: &["ph.telegra.Telegraph"],
    },
    Known {
        key: "instagram",
        name: "Instagram",
        names: &["instagram"],
        bundles: &["com.burbn.instagram"],
    },
    Known {
        key: "signal",
        name: "Signal",
        names: &["signal"],
        bundles: &["org.whispersystems.signal"],
    },
    Known {
        key: "messenger",
        name: "Messenger",
        names: &["messenger"],
        bundles: &["com.facebook.Messenger"],
    },
    Known {
        key: "gmail",
        name: "Gmail",
        names: &["gmail"],
        bundles: &["com.google.Gmail"],
    },
    Known {
        key: "outlook",
        name: "Outlook",
        names: &["outlook", "microsoft outlook"],
        bundles: &["com.microsoft.Office.Outlook"],
    },
];

/// Phone Link's own display names (normalised): a display name like these
/// names no phone app.
const PHONE_LINK_NAMES: &[&str] = &[
    "phone link",
    "enlace movil",
    "enllac mobil",
    "your phone",
    "tu telefono",
    "el teu telefon",
    "mobile connecte",
    "smartphone link",
    "collegamento al telefono",
    "ligacao ao telemovel",
    "vincular ao celular",
    "cross device experience host",
];

/// The iPhone app a Phone Link notification came from, and its text without
/// the app's name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneApp {
    /// ASTRA's id for it ("iphone:whatsapp"): its group in the drop, and what
    /// is muted when it is silenced.
    pub app_id: String,
    /// One of the common apps (its logo and name in the UI's language):
    /// "messages", "whatsapp"…; `None` for another app.
    pub key: Option<String>,
    /// Its name: as the notification or Windows wrote it, else the table's.
    pub name: String,
    /// The text, the app's name taken off: who, then what.
    pub title: String,
    pub body: String,
}

/// Whether the app id is Phone Link's (any of its per-app ids too).
pub fn is_phone_link(app_id: &str) -> bool {
    let id = app_id.to_ascii_lowercase();
    PACKAGES.iter().any(|p| id.starts_with(p))
}

/// Whether the id is one of ASTRA's iPhone app ids.
pub fn is_iphone_id(app_id: &str) -> bool {
    app_id.starts_with(PREFIX)
}

/// The phone app's bundle id in Phone Link's per-app id, if it has one (not
/// a GUID): "…!YourPhoneNotifications_com.apple.MobileSMS" → "com.apple.MobileSMS".
pub fn bundle_of(app_id: &str) -> Option<&str> {
    if !is_phone_link(app_id) {
        return None;
    }
    let (_, app) = app_id.split_once('!')?;
    let lower = app.to_ascii_lowercase();
    let bundle = lower.strip_prefix(PER_APP).map(|_| &app[PER_APP.len()..])?;
    let guid = bundle.len() == 36 && bundle.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    let plausible = bundle.contains('.')
        && bundle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    (plausible && !guid).then_some(bundle)
}

fn by_bundle(bundle: &str) -> Option<&'static Known> {
    KNOWN
        .iter()
        .find(|k| k.bundles.iter().any(|b| b.eq_ignore_ascii_case(bundle)))
}

fn by_name(name: &str) -> Option<&'static Known> {
    let n = normalize(name);
    let n = n.trim();
    (!n.is_empty()).then(|| KNOWN.iter().find(|k| k.names.contains(&n))).flatten()
}

/// A steady id for an app outside the table, from its name ("Revolut" →
/// "iphone:revolut").
fn slug(name: &str) -> String {
    let s: String = normalize(name).trim().replace(' ', "-").chars().take(40).collect();
    format!("{PREFIX}{s}")
}

/// The first line and the rest of a text.
fn first_line(text: &str) -> (&str, &str) {
    match text.split_once('\n') {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (text.trim(), ""),
    }
}

/// The text with the app's name taken off its first line, when that is what
/// the first line is: what is left is the sender (if two lines or more are
/// left) and the message.
fn without_header(title: &str, body: &str, is_app: impl Fn(&str) -> bool) -> Option<(String, String)> {
    if body.trim().is_empty() || !is_app(title) {
        return None;
    }
    let (first, rest) = first_line(body);
    Some(if rest.is_empty() {
        (String::new(), first.to_string())
    } else {
        (first.to_string(), rest.to_string())
    })
}

/// The iPhone app behind a Phone Link notification (`app_id`, its display
/// name `app`, and its text), or `None`: not Phone Link's, or nothing names
/// the app (then it stays Phone Link's).
pub fn resolve(app_id: &str, app: &str, title: &str, body: &str) -> Option<PhoneApp> {
    if !is_phone_link(app_id) {
        return None;
    }
    let bundle = bundle_of(app_id);
    let display = app.trim();
    let display_is_phone_link = {
        let d = normalize(display);
        let d = d.trim();
        d.is_empty() || PHONE_LINK_NAMES.contains(&d)
    };
    // 1. The bundle id, then the display name, then the first line.
    let known = bundle
        .and_then(by_bundle)
        .or_else(|| (!display_is_phone_link).then(|| by_name(display)).flatten());
    if let Some(k) = known {
        let named = |line: &str| by_name(line).is_some_and(|o| o.key == k.key);
        let (t, b) = without_header(title, body, named).unwrap_or_else(|| (title.to_string(), body.to_string()));
        let name = if by_name(display).is_some_and(|o| o.key == k.key) {
            display.to_string()
        } else if named(title) {
            title.trim().to_string()
        } else {
            k.name.to_string()
        };
        return Some(found(k, name, t, b));
    }
    if let Some((t, b)) = without_header(title, body, |l| by_name(l).is_some()) {
        let k = by_name(title)?;
        return Some(found(k, title.trim().to_string(), t, b));
    }
    // 2. An app outside the table: the name Windows gives its own id.
    if bundle.is_some() && !display_is_phone_link {
        return Some(PhoneApp {
            app_id: slug(display),
            key: None,
            name: display.to_string(),
            title: title.to_string(),
            body: body.to_string(),
        });
    }
    // 3. A call: the iPhone's Phone app (Phone Link rings with its own toast).
    if calls::call_signal(title, body).is_some() {
        let k = KNOWN.iter().find(|k| k.key == "phone")?;
        return Some(found(k, k.name.to_string(), title.to_string(), body.to_string()));
    }
    None
}

fn found(k: &Known, name: String, title: String, body: String) -> PhoneApp {
    PhoneApp {
        app_id: format!("{PREFIX}{}", k.key),
        key: Some(k.key.to_string()),
        name,
        title,
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calls::CallSignal;
    use crate::otp;

    const PL: &str = "Microsoft.YourPhone_8wekyb3d8bbwe!App";
    const SMS: &str = "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_com.apple.MobileSMS";

    fn app(app_id: &str, app: &str, title: &str, body: &str) -> Option<(String, String, String, String)> {
        resolve(app_id, app, title, body).map(|p| (p.app_id, p.name, p.title, p.body))
    }

    fn some(a: &str, name: &str, title: &str, body: &str) -> Option<(String, String, String, String)> {
        Some((a.into(), name.into(), title.into(), body.into()))
    }

    #[test]
    fn phone_link_is_told_by_its_packages() {
        assert!(is_phone_link(PL));
        assert!(is_phone_link(SMS));
        assert!(is_phone_link("microsoft.yourphone_8wekyb3d8bbwe!App"));
        assert!(is_phone_link("MicrosoftWindows.CrossDevice_cw5n1h2txyewy!App"));
        assert!(!is_phone_link("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"));
        assert!(!is_phone_link("shrimqy.Seki-PhoneLink_9yhjgvpvzzxz2!App"));
        assert!(!is_phone_link(""));
        assert_eq!(
            resolve("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", "WhatsApp", "Marta", "Hola"),
            None
        );
    }

    #[test]
    fn the_bundle_id_in_the_app_id_names_the_app() {
        assert_eq!(bundle_of(SMS), Some("com.apple.MobileSMS"));
        assert_eq!(
            bundle_of("Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_com.microsoft.Office.Outlook"),
            Some("com.microsoft.Office.Outlook")
        );
        // A GUID is no bundle id; nor is Phone Link's own entry.
        assert_eq!(
            bundle_of("Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_a93464d5-285d-43c5-8256-931228818dcd"),
            None
        );
        assert_eq!(bundle_of(PL), None);
        assert_eq!(bundle_of("Other_x!YourPhoneNotifications_com.apple.MobileSMS"), None);
        assert_eq!(
            app(SMS, "Enlace Móvil", "BBVA", "Tu código es 482913"),
            some("iphone:messages", "Messages", "BBVA", "Tu código es 482913")
        );
        let wa = "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_net.whatsapp.WhatsApp";
        assert_eq!(
            app(wa, "WhatsApp", "Marta", "¿Bajas a cenar?"),
            some("iphone:whatsapp", "WhatsApp", "Marta", "¿Bajas a cenar?")
        );
    }

    #[test]
    fn the_first_line_names_the_app_and_is_taken_off() {
        // "Messages / Example Sender / 638251 is your verification code."
        assert_eq!(
            app(
                PL,
                "Phone Link",
                "Messages",
                "Example Sender\n638251 is your verification code."
            ),
            some(
                "iphone:messages",
                "Messages",
                "Example Sender",
                "638251 is your verification code."
            )
        );
        assert_eq!(
            app(PL, "Enlace Móvil", "Mensajes", "Tu código de verificación es 482910."),
            some("iphone:messages", "Mensajes", "", "Tu código de verificación es 482910.")
        );
        assert_eq!(
            app(PL, "Enlace Móvil", "WhatsApp", "Marta\n¿Bajas a cenar?\nYa está la mesa"),
            some("iphone:whatsapp", "WhatsApp", "Marta", "¿Bajas a cenar?\nYa está la mesa")
        );
        assert_eq!(
            app(PL, "Enllaç mòbil", "Recordatoris", "Comprar pa"),
            some("iphone:reminders", "Recordatoris", "", "Comprar pa")
        );
        assert_eq!(
            app(PL, "Enlace Móvil", "Calendario", "Dentista\nHoy a las 17:00"),
            some("iphone:calendar", "Calendario", "Dentista", "Hoy a las 17:00")
        );
        // The per-app id and the same name first: taken off too.
        assert_eq!(
            app(SMS, "Enlace Móvil", "Mensajes", "BBVA\nTu clave es 4821"),
            some("iphone:messages", "Mensajes", "BBVA", "Tu clave es 4821")
        );
    }

    #[test]
    fn a_sender_is_not_an_app() {
        // A person's name first: Phone Link's, as before.
        assert_eq!(app(PL, "Enlace Móvil", "Marta", "¿Bajas a cenar?"), None);
        // An app's name alone, without a message: nothing to take off.
        assert_eq!(app(PL, "Enlace Móvil", "WhatsApp", ""), None);
        // Mid-sentence it is text.
        assert_eq!(app(PL, "Phone Link", "Nuevo mensaje de WhatsApp", "Marta: hola"), None);
    }

    #[test]
    fn an_app_outside_the_table_goes_by_the_name_windows_gives() {
        let id = "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_com.revolut.revolut";
        assert_eq!(
            app(id, "Revolut", "Pago con tarjeta", "12,50 € en Mercadona"),
            some("iphone:revolut", "Revolut", "Pago con tarjeta", "12,50 € en Mercadona")
        );
        // Windows names it Phone Link: nothing names it.
        assert_eq!(app(id, "Enlace Móvil", "Pago con tarjeta", "12,50 €"), None);
        // The display name of a known app names it without a bundle id.
        assert_eq!(
            app(
                "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_6f1c0e2a-1111-2222-3333-444455556666",
                "Telegram",
                "Lucía",
                "Mira esto"
            ),
            some("iphone:telegram", "Telegram", "Lucía", "Mira esto")
        );
    }

    #[test]
    fn calls_ring_from_the_phone_app() {
        // Phone Link's own call toast: the iPhone's Phone app.
        let p = resolve(PL, "Enlace Móvil", "Marta", "Llamada entrante").unwrap();
        assert_eq!(p.app_id, "iphone:phone");
        assert_eq!(
            calls::call_signal(&p.title, &p.body),
            Some(CallSignal::Ringing {
                who: Some("Marta".into()),
                video: false
            })
        );
        let p = resolve(PL, "Phone Link", "Incoming call", "+34 600 11 22 33").unwrap();
        assert_eq!(p.app_id, "iphone:phone");
        assert_eq!(calls::call_signal(&p.title, &p.body).unwrap().who(), Some("+34 600 11 22 33"));
        // The Phone app's own notification: a missed call.
        let p = resolve(PL, "Enlace Móvil", "Teléfono", "Marta\nLlamada perdida").unwrap();
        assert_eq!((p.app_id.as_str(), p.name.as_str()), ("iphone:phone", "Teléfono"));
        assert_eq!(
            calls::call_signal(&p.title, &p.body),
            Some(CallSignal::Missed {
                who: Some("Marta".into())
            })
        );
        let p = resolve(PL, "Phone Link", "Phone", "Missed call from Mum").unwrap();
        assert_eq!(
            calls::call_signal(&p.title, &p.body),
            Some(CallSignal::Missed { who: Some("Mum".into()) })
        );
        // A WhatsApp call through the iPhone stays WhatsApp's.
        let p = resolve(PL, "Enlace Móvil", "WhatsApp", "Marta\nLlamada de voz entrante").unwrap();
        assert_eq!(p.app_id, "iphone:whatsapp");
        assert!(calls::call_signal(&p.title, &p.body).is_some_and(|s| s.is_ringing()));
        // Without the app's name off, the three lines read as no call at all.
        assert_eq!(calls::call_signal("Teléfono", "Marta\nLlamada perdida"), None);
    }

    #[test]
    fn codes_by_sms_from_the_iphone_are_found() {
        let cases = [
            (
                SMS,
                "Enlace Móvil",
                "BBVA",
                "Tu clave de un solo uso para la operación de 49,90 EUR es 482913. No la compartas.",
                "482913",
            ),
            (
                PL,
                "Phone Link",
                "Messages",
                "Example Sender\n638251 is your verification code.",
                "638251",
            ),
            (
                PL,
                "Phone Link",
                "Messages",
                "Your verification code is 482910.\n\n@example.com #482910 %example.com",
                "482910",
            ),
            (
                PL,
                "Enlace Móvil",
                "Mensajes",
                "Google\nG-583920 es tu código de verificación de Google.",
                "583920",
            ),
            (
                PL,
                "Enllaç mòbil",
                "Missatges",
                "CaixaBank\nEl teu codi de verificació és 583920",
                "583920",
            ),
            (
                SMS,
                "Enlace Móvil",
                "22000",
                "Código: 4821. No lo compartas con nadie.",
                "4821",
            ),
        ];
        for (id, name, title, body, code) in cases {
            let p = resolve(id, name, title, body).unwrap();
            assert_eq!(p.app_id, "iphone:messages", "{title}");
            assert_eq!(otp::find_code(&p.title, &p.body).as_deref(), Some(code), "{title} / {body}");
        }
        // Not a code: a parcel's number, an amount.
        let p = resolve(
            SMS,
            "Enlace Móvil",
            "Correos",
            "Tu envío PQ4F6P0700012340128001P está en reparto",
        )
        .unwrap();
        assert_eq!(otp::find_code(&p.title, &p.body), None);
    }

    #[test]
    fn ids_are_astra_s_own() {
        assert!(is_iphone_id("iphone:whatsapp"));
        assert!(!is_iphone_id(PL));
        assert_eq!(slug("Mi Banco Ñ"), "iphone:mi-banco-n");
        // Every known app is found by its bundle and by each of its names.
        for k in KNOWN {
            for b in k.bundles {
                assert_eq!(by_bundle(b).map(|f| f.key), Some(k.key));
            }
            for n in k.names {
                assert_eq!(by_name(n).map(|f| f.key), Some(k.key), "{n}");
            }
        }
    }
}
