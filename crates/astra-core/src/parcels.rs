//! Parcels on their way: "Tu pedido llega hoy", "En reparto", "Entregado"
//! from the notifications of shops, couriers and mail (ASTRA reads no email
//! and asks no tracking service), and a tracking number pasted in the palette
//! or Settings opened on its carrier's own tracking page. Pure and
//! platform-independent.
//!
//! A notification is a parcel's news only when both are there:
//! - who: a shop's or courier's app (Amazon, Correos, SEUR, MRW, GLS, DHL,
//!   UPS, InPost, AliExpress, SHEIN, Vinted, Wallapop), or its name in the
//!   notification of another app (a mail app, an SMS through Phone Link) —
//!   never in a chat app's (a friend writing "Amazon" and "en camino");
//! - what: a delivery phrase in Spanish, English or Catalan ("en reparto",
//!   "out for delivery", "lliurat"…).
//!
//! A tracking number tells its carrier by its shape only where the shape is
//! the carrier's own (UPS's "1Z…", Amazon's "TBA…", a postal "RR123456789ES");
//! a number of digits alone may be several carriers', and all of them are
//! offered for the user to pick.

use serde::Serialize;

use crate::actions::normalize;

/// Who brings it (or sold it, for the shops that use many couriers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Carrier {
    Amazon,
    Correos,
    Seur,
    Mrw,
    Gls,
    Dhl,
    Ups,
    Inpost,
    Aliexpress,
    Shein,
    Vinted,
    Wallapop,
}

impl Carrier {
    pub const ALL: [Carrier; 12] = [
        Carrier::Amazon,
        Carrier::Correos,
        Carrier::Seur,
        Carrier::Mrw,
        Carrier::Gls,
        Carrier::Dhl,
        Carrier::Ups,
        Carrier::Inpost,
        Carrier::Aliexpress,
        Carrier::Shein,
        Carrier::Vinted,
        Carrier::Wallapop,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Carrier::Amazon => "amazon",
            Carrier::Correos => "correos",
            Carrier::Seur => "seur",
            Carrier::Mrw => "mrw",
            Carrier::Gls => "gls",
            Carrier::Dhl => "dhl",
            Carrier::Ups => "ups",
            Carrier::Inpost => "inpost",
            Carrier::Aliexpress => "aliexpress",
            Carrier::Shein => "shein",
            Carrier::Vinted => "vinted",
            Carrier::Wallapop => "wallapop",
        }
    }

    pub fn from_id(id: &str) -> Option<Carrier> {
        Carrier::ALL.into_iter().find(|c| c.id() == id)
    }

    /// The name as written in a notification. The short ones that are also
    /// words ("correos" are e-mails, "ups" an interjection) count only as
    /// the brand writes them (`case_sensitive`).
    fn names(self) -> (&'static [&'static str], bool) {
        match self {
            Carrier::Amazon => (&["amazon"], false),
            Carrier::Correos => (&["Correos"], true),
            Carrier::Seur => (&["seur"], false),
            Carrier::Mrw => (&["MRW"], true),
            Carrier::Gls => (&["GLS"], true),
            Carrier::Dhl => (&["dhl"], false),
            Carrier::Ups => (&["UPS"], true),
            Carrier::Inpost => (&["inpost"], false),
            Carrier::Aliexpress => (&["aliexpress"], false),
            Carrier::Shein => (&["shein"], false),
            Carrier::Vinted => (&["vinted"], false),
            Carrier::Wallapop => (&["wallapop"], false),
        }
    }

    /// The carrier's own tracking page for `number` (already checked by
    /// `tracking_number`). The shops have none of their own for a number.
    pub fn tracking_url(self, number: &str) -> Option<String> {
        let n = number;
        Some(match self {
            Carrier::Correos => {
                format!("https://www.correos.es/es/es/herramientas/localizador/envios/detalle?tracking-number={n}")
            }
            Carrier::Seur => format!("https://www.seur.com/livetracking/?segOnlineIdentificador={n}&segOnlineIdioma=es"),
            Carrier::Mrw => format!("https://www.mrw.es/seguimiento_envios/MRW_resultados_consultas.asp?modo=nacional&envio={n}"),
            Carrier::Gls => format!("https://gls-group.com/ES/es/seguimiento-envios?match={n}"),
            Carrier::Dhl => format!("https://www.dhl.com/es-es/home/tracking.html?tracking-id={n}&submit=1"),
            Carrier::Ups => format!("https://www.ups.com/track?loc=es_ES&tracknum={n}"),
            Carrier::Inpost => format!("https://inpost.es/seguimiento-envio/?number={n}"),
            Carrier::Amazon => format!("https://track.amazon.es/tracking/{n}"),
            Carrier::Aliexpress => format!("https://global.cainiao.com/newDetail.htm?mailNoList={n}"),
            Carrier::Shein | Carrier::Vinted | Carrier::Wallapop => return None,
        })
    }
}

/// Where the parcel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Sent, on its way (not today yet).
    Shipped,
    /// Arrives today.
    Arriving,
    /// With the courier, out for delivery.
    Out,
    /// Waiting at a pick-up point or locker.
    Pickup,
    /// Delivered.
    Delivered,
    /// A delivery that could not be made (nobody home, an incident).
    Failed,
}

/// A parcel's news in a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Parcel {
    pub carrier: Carrier,
    pub status: Status,
}

/// The phrases of each status (normalised: lower case, no accents, words
/// apart by single spaces), in the order they are looked for: a failed
/// attempt says "entrega" too, "will be delivered today" says "delivered".
const PHRASES: &[(Status, &[&str])] = &[
    (
        Status::Failed,
        &[
            "intento de entrega",
            "no hemos podido entregar",
            "no se ha podido entregar",
            "no pudimos entregar",
            "entrega fallida",
            "incidencia en la entrega",
            "incidencia con tu envio",
            "delivery attempt",
            "attempted delivery",
            "could not be delivered",
            "couldn t be delivered",
            "we couldn t deliver",
            "we missed you",
            "missed delivery",
            "intent de lliurament",
            "no s ha pogut lliurar",
            "no hem pogut lliurar",
            "no s ha pogut entregar",
        ],
    ),
    (
        Status::Arriving,
        &[
            "llega hoy",
            "llegara hoy",
            "llegan hoy",
            "entrega hoy",
            "se entregara hoy",
            "entrega prevista hoy",
            "entrega prevista para hoy",
            "lo recibiras hoy",
            "recibiras hoy",
            "arriving today",
            "arrives today",
            "arrive today",
            "will be delivered today",
            "delivery today",
            "out today",
            "arriba avui",
            "arribara avui",
            "s entregara avui",
            "lliurament avui",
            "el rebras avui",
            "rebras avui",
        ],
    ),
    (
        Status::Out,
        &[
            "en reparto",
            "esta en reparto",
            "salido para entrega",
            "salido a reparto",
            "en ruta de entrega",
            "con el repartidor",
            "el repartidor esta de camino",
            "out for delivery",
            "on its way to you today",
            "with the driver",
            "en repartiment",
            "en ruta de lliurament",
            "amb el repartidor",
        ],
    ),
    (
        Status::Pickup,
        &[
            "listo para recoger",
            "lista para recoger",
            "listo para su recogida",
            "disponible para recoger",
            "disponible para su recogida",
            "ya puedes recoger",
            "puedes recogerlo",
            "puedes recoger tu",
            "esta en tu locker",
            "ready for pickup",
            "ready for collection",
            "ready to collect",
            "ready to be collected",
            "ready to pick up",
            "a punt per recollir",
            "llest per recollir",
            "disponible per recollir",
            "ja pots recollir",
        ],
    ),
    (
        Status::Delivered,
        &[
            "entregado",
            "entregada",
            "ha sido entregado",
            "se ha entregado",
            "hemos entregado",
            "delivered",
            "has been delivered",
            "was delivered",
            "lliurat",
            "lliurada",
            "entregat",
            "entregada",
            "s ha lliurat",
        ],
    ),
    (
        Status::Shipped,
        &[
            "enviado",
            "ha sido enviado",
            "ya esta en camino",
            "esta en camino",
            "en camino",
            "en transito",
            "ha salido",
            "shipped",
            "has shipped",
            "on its way",
            "on the way",
            "in transit",
            "dispatched",
            "enviat",
            "en cami",
            "de cami",
            "en transit",
        ],
    ),
];

/// Words that undo a phrase right before it ("no entregado", "not delivered").
const NOT: &[&str] = &["no", "not", "sin", "never"];

/// Chat apps: a friend's message naming a shop is no delivery news.
const CHAT_APPS: &[&str] = &[
    "whatsapp",
    "discord",
    "telegram",
    "signal",
    "teams",
    "slack",
    "messenger",
    "instagram",
];

/// The status a text tells, if any.
pub fn status_of(text: &str) -> Option<Status> {
    let t = format!(" {} ", normalize(text));
    for (status, phrases) in PHRASES {
        for p in *phrases {
            let needle = format!(" {p} ");
            let mut from = 0;
            while let Some(i) = t[from..].find(&needle) {
                let at = from + i;
                let before = t[..at].split(' ').next_back().unwrap_or("");
                if !NOT.contains(&before) {
                    return Some(*status);
                }
                from = at + 1;
            }
        }
    }
    None
}

/// Whether `text` names the carrier (as a word).
fn names(text: &str, carrier: Carrier) -> bool {
    let (names, exact) = carrier.names();
    names.iter().any(|n| {
        if exact {
            text.split(|c: char| !c.is_alphanumeric()).any(|w| w == *n)
        } else {
            let t = format!(" {} ", normalize(text));
            t.contains(&format!(" {n} "))
        }
    })
}

/// The carrier whose app sent it, by its app id or name.
fn carrier_of_app(app_id: &str, app: &str) -> Option<Carrier> {
    let id = app_id.to_ascii_lowercase();
    let name = normalize(app);
    let tokens: Vec<&str> = id
        .split(|c: char| !c.is_ascii_alphanumeric())
        .chain(name.split(' '))
        .filter(|t| !t.is_empty())
        .collect();
    Carrier::ALL.into_iter().find(|c| {
        let key = c.id();
        // The short names whole ("Microsoft.Groups" is no UPS); the long
        // ones may start a word ("AmazonShopping").
        tokens.iter().any(|t| *t == key || (key.len() > 4 && t.starts_with(key)))
    })
}

fn is_chat_app(app_id: &str, app: &str) -> bool {
    let id = format!("{} {}", app_id.to_ascii_lowercase(), app.to_ascii_lowercase());
    CHAT_APPS.iter().any(|c| id.contains(c))
}

/// The parcel news a notification carries, if any.
pub fn classify(app_id: &str, app: &str, title: &str, body: &str) -> Option<Parcel> {
    let text = format!("{title}\n{body}");
    let status = status_of(&text)?;
    let carrier = match carrier_of_app(app_id, app) {
        Some(c) => c,
        None if is_chat_app(app_id, app) => return None,
        // Another app (mail, SMS): the carrier named in it, the first listed.
        None => Carrier::ALL.into_iter().find(|c| names(&text, *c))?,
    };
    Some(Parcel { carrier, status })
}

/// A tracking number as typed or pasted ("1Z 999 AA1 01 2345 6784"): its
/// letters and digits in capitals, when it can be one — 8 to 30 of them, at
/// least 6 digits, nothing but letters, digits, spaces and dashes.
pub fn tracking_number(input: &str) -> Option<String> {
    let t = input.trim();
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-')) {
        return None;
    }
    let n: String = t
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    let digits = n.chars().filter(char::is_ascii_digit).count();
    ((8..=30).contains(&n.len()) && digits >= 6).then_some(n)
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn all_letters(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_uppercase())
}

/// The carriers a tracking number may be from, the likeliest first (empty:
/// none known). `number` as `tracking_number` gives it.
pub fn carriers_for(number: &str) -> Vec<Carrier> {
    let n = number;
    let len = n.len();
    // UPS: "1Z" and 16 more.
    if len == 18 && n.starts_with("1Z") {
        return vec![Carrier::Ups];
    }
    // Amazon Logistics: "TBA" (or TBC, TBM) and 12 digits.
    if len == 15 && (n.starts_with("TBA") || n.starts_with("TBC") || n.starts_with("TBM")) && all_digits(&n[3..]) {
        return vec![Carrier::Amazon];
    }
    // Cainiao (AliExpress): "LP" and 14 digits.
    if len == 16 && n.starts_with("LP") && all_digits(&n[2..]) {
        return vec![Carrier::Aliexpress];
    }
    // A postal item (UPU S10): two letters, nine digits, the country.
    if len == 13 && all_letters(&n[..2]) && all_digits(&n[2..11]) && all_letters(&n[11..]) {
        return match &n[11..] {
            "CN" => vec![Carrier::Aliexpress, Carrier::Correos],
            _ => vec![Carrier::Correos],
        };
    }
    // Correos' parcels ("PQ…", "PK…"): 23 letters and digits.
    if len == 23 && (n.starts_with("PQ") || n.starts_with("PK")) {
        return vec![Carrier::Correos];
    }
    // DHL Parcel ("JJD…", "JVGL…").
    if (n.starts_with("JJD") || n.starts_with("JVGL")) && len >= 14 {
        return vec![Carrier::Dhl];
    }
    if !all_digits(n) {
        return Vec::new();
    }
    match len {
        10 => vec![Carrier::Dhl, Carrier::Seur],
        11 => vec![Carrier::Gls],
        12 => vec![Carrier::Mrw, Carrier::Seur],
        13..=15 => vec![Carrier::Seur, Carrier::Gls, Carrier::Mrw],
        16..=22 => vec![Carrier::Seur, Carrier::Dhl],
        24 => vec![Carrier::Inpost],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AMAZON: &str = "com.amazon.shopping";
    const OUTLOOK: &str = "Microsoft.Office.OUTLOOK.EXE.15";
    const PHONE: &str = "Microsoft.YourPhone_8wekyb3d8bbwe!App";

    fn parcel(carrier: Carrier, status: Status) -> Option<Parcel> {
        Some(Parcel { carrier, status })
    }

    #[test]
    fn shop_and_courier_apps_in_spanish() {
        assert_eq!(
            classify(
                AMAZON,
                "Amazon",
                "Llega hoy",
                "Tu paquete con «Auriculares Sony…» llega hoy entre las 14:00 y las 18:00."
            ),
            parcel(Carrier::Amazon, Status::Arriving)
        );
        assert_eq!(
            classify(
                AMAZON,
                "Amazon",
                "Entregado",
                "Tu paquete se ha entregado. Se dejó en el buzón."
            ),
            parcel(Carrier::Amazon, Status::Delivered)
        );
        assert_eq!(
            classify(
                "Correos.App",
                "Correos",
                "Tu envío está en reparto",
                "PQ4F6P0700012340128001P saldrá hoy a reparto"
            ),
            parcel(Carrier::Correos, Status::Out)
        );
        assert_eq!(
            classify(
                "SEUR",
                "SEUR",
                "Tu pedido",
                "Hemos intentado entregar tu envío pero no estabas. Intento de entrega 1 de 2."
            ),
            parcel(Carrier::Seur, Status::Failed)
        );
        assert_eq!(
            classify(
                "InPost.App",
                "InPost",
                "¡Tu paquete te espera!",
                "Tu paquete está listo para recoger en el Locker BCN123 hasta el 12/12."
            ),
            parcel(Carrier::Inpost, Status::Pickup)
        );
        assert_eq!(
            classify(
                "AliExpress",
                "AliExpress",
                "Pedido enviado",
                "Tu pedido 8123456789 ha sido enviado"
            ),
            parcel(Carrier::Aliexpress, Status::Shipped)
        );
        assert_eq!(
            classify(
                "Vinted",
                "Vinted",
                "Tu artículo está en camino",
                "El vendedor ha enviado «Chaqueta vaquera»."
            ),
            parcel(Carrier::Vinted, Status::Shipped)
        );
        assert_eq!(
            classify(
                "Wallapop",
                "Wallapop",
                "¡Ya está aquí!",
                "Tu envío ha sido entregado. Confirma que todo está bien."
            ),
            parcel(Carrier::Wallapop, Status::Delivered)
        );
    }

    #[test]
    fn english_and_catalan() {
        assert_eq!(
            classify(
                "UPS",
                "UPS My Choice",
                "Out for Delivery",
                "Your package 1Z999AA10123456784 is out for delivery."
            ),
            parcel(Carrier::Ups, Status::Out)
        );
        assert_eq!(
            classify(
                "DHL.Express",
                "DHL",
                "Shipment update",
                "Your shipment will be delivered today between 10:00 and 13:00"
            ),
            parcel(Carrier::Dhl, Status::Arriving)
        );
        assert_eq!(
            classify("SHEIN", "SHEIN", "Order delivered", "Your order has been delivered!"),
            parcel(Carrier::Shein, Status::Delivered)
        );
        assert_eq!(
            classify("GLS", "GLS", "Paquet", "El teu paquet arriba avui"),
            parcel(Carrier::Gls, Status::Arriving)
        );
        assert_eq!(
            classify("MRW", "MRW", "Enviament", "El teu enviament està en repartiment"),
            parcel(Carrier::Mrw, Status::Out)
        );
        assert_eq!(
            classify("Correos", "Correos", "Enviament", "El teu paquet s'ha lliurat"),
            parcel(Carrier::Correos, Status::Delivered)
        );
    }

    #[test]
    fn mail_and_sms_need_the_carrier_named() {
        assert_eq!(
            classify(OUTLOOK, "Outlook", "SEUR: tu envío está en reparto", "Hoy entre 9 y 14h"),
            parcel(Carrier::Seur, Status::Out)
        );
        assert_eq!(
            classify(
                PHONE,
                "Enlace Móvil",
                "+34 600 000 000",
                "Correos: Tu envio PQ123 esta disponible para recoger en tu oficina."
            ),
            parcel(Carrier::Correos, Status::Pickup)
        );
        assert_eq!(
            classify(OUTLOOK, "Outlook", "Tu pedido ha sido enviado", "Gracias por tu compra"),
            None
        );
        // E-mails ("correos") and an "¡Ups!" are not carriers.
        assert_eq!(classify(OUTLOOK, "Outlook", "3 correos nuevos", "Factura entregada"), None);
        assert_eq!(
            classify(OUTLOOK, "Outlook", "¡Ups! Algo ha ido mal", "El documento ha sido enviado"),
            None
        );
    }

    #[test]
    fn chats_and_negations_are_not_news() {
        assert_eq!(
            classify(
                "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
                "WhatsApp",
                "Marta",
                "Lo de Amazon ya está en camino jaja"
            ),
            None
        );
        assert_eq!(
            classify(
                "com.squirrel.Discord.Discord",
                "Discord",
                "Pablo",
                "my amazon order got delivered"
            ),
            None
        );
        assert_eq!(
            classify(AMAZON, "Amazon", "Oferta del día", "Hasta -40% en auriculares"),
            None
        );
        assert_eq!(status_of("Tu pedido no entregado"), None);
        assert_eq!(status_of("Your parcel was not delivered"), None);
        assert_eq!(status_of("Pedido entregado"), Some(Status::Delivered));
    }

    #[test]
    fn tracking_numbers_tell_their_carrier() {
        let of = |s: &str| tracking_number(s).map(|n| carriers_for(&n)).unwrap_or_default();
        assert_eq!(
            tracking_number(" 1z 999 aa1 01 2345 6784 ").as_deref(),
            Some("1Z999AA10123456784")
        );
        assert_eq!(of("1Z999AA10123456784"), vec![Carrier::Ups]);
        assert_eq!(of("TBA123456789012"), vec![Carrier::Amazon]);
        assert_eq!(of("LP00123456789012"), vec![Carrier::Aliexpress]);
        assert_eq!(of("RR123456789ES"), vec![Carrier::Correos]);
        assert_eq!(of("LX123456789CN"), vec![Carrier::Aliexpress, Carrier::Correos]);
        assert_eq!(of("PQ4F6P0700012340128001P"), vec![Carrier::Correos]);
        assert_eq!(of("JJD000390007982775432"), vec![Carrier::Dhl]);
        assert_eq!(of("1234567890"), vec![Carrier::Dhl, Carrier::Seur]);
        assert_eq!(of("62012345678901234567890 1"), vec![Carrier::Inpost]);
        // Not a number: words, a phone, a URL, too short.
        assert_eq!(tracking_number("hola mundo que tal"), None);
        assert_eq!(tracking_number("https://x.com/1234567"), None);
        assert_eq!(tracking_number("12345"), None);
        assert_eq!(of("ABCDEFGH123456"), Vec::<Carrier>::new());
    }

    #[test]
    fn every_carrier_with_a_page_builds_it_from_the_number() {
        for c in Carrier::ALL {
            assert_eq!(Carrier::from_id(c.id()), Some(c));
            if let Some(url) = c.tracking_url("1Z999AA10123456784") {
                assert!(url.starts_with("https://"), "{url}");
                assert!(url.contains("1Z999AA10123456784"));
            }
        }
        assert_eq!(Carrier::Vinted.tracking_url("123"), None);
    }
}
