//! Calls told apart from other notifications: a call ringing now ("Llamada
//! de voz entrante") or one that was missed ("Llamada perdida"), from what a
//! Windows notification says — its app, title and text — since Windows does
//! not tell anyone else a toast is an incoming call.
//!
//! Only whole phrases count, in the words the calling apps use (WhatsApp,
//! Phone Link, Teams, Discord, Telegram…; Spanish, English, Catalan and a few
//! more): "Llamada entrante", "Videollamada entrante de Marta", "Marta te
//! está llamando". A message that merely says "te estoy llamando" is a
//! message.

use crate::actions::normalize;

/// What a notification says about a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallSignal {
    /// Ringing now: who (when the notification says), and whether with video.
    Ringing { who: Option<String>, video: bool },
    /// Not answered: who, when it says.
    Missed { who: Option<String> },
}

impl CallSignal {
    pub fn is_ringing(&self) -> bool {
        matches!(self, CallSignal::Ringing { .. })
    }

    pub fn who(&self) -> Option<&str> {
        match self {
            CallSignal::Ringing { who, .. } | CallSignal::Missed { who } => who.as_deref(),
        }
    }
}

/// A call ringing, as a whole text (normalised: lower case, no accents or
/// punctuation). `true`: with video.
const RINGING: &[(&str, bool)] = &[
    // Spanish
    ("llamada entrante", false),
    ("llamada de voz entrante", false),
    ("llamada de audio entrante", false),
    ("llamada grupal entrante", false),
    ("llamada de voz grupal entrante", false),
    ("videollamada entrante", true),
    ("videollamada grupal entrante", true),
    ("llamada de video entrante", true),
    ("llamada de video grupal entrante", true),
    ("te esta llamando", false),
    ("esta llamando", false),
    ("te esta llamando por video", true),
    ("te esta videollamando", true),
    // English
    ("incoming call", false),
    ("incoming voice call", false),
    ("incoming audio call", false),
    ("incoming group call", false),
    ("incoming group voice call", false),
    ("incoming video call", true),
    ("incoming group video call", true),
    ("is calling you", false),
    ("is calling", false),
    ("is video calling you", true),
    ("calling you", false),
    // Catalan
    ("trucada entrant", false),
    ("trucada de veu entrant", false),
    ("trucada d audio entrant", false),
    ("trucada de grup entrant", false),
    ("videotrucada entrant", true),
    ("trucada de video entrant", true),
    ("t esta trucant", false),
    ("esta trucant", false),
    // French, German, Italian, Portuguese
    ("appel entrant", false),
    ("appel vocal entrant", false),
    ("appel video entrant", true),
    ("eingehender anruf", false),
    ("eingehender sprachanruf", false),
    ("eingehender videoanruf", true),
    ("chiamata in arrivo", false),
    ("chiamata vocale in arrivo", false),
    ("videochiamata in arrivo", true),
    ("chamada recebida de voz", false),
    ("chamada de voz a receber", false),
    ("chamada de video a receber", true),
];

/// A call not answered, as a whole text (normalised).
const MISSED: &[&str] = &[
    "llamada perdida",
    "llamadas perdidas",
    "llamada de voz perdida",
    "llamadas de voz perdidas",
    "videollamada perdida",
    "videollamadas perdidas",
    "llamada de video perdida",
    "llamada grupal perdida",
    "missed call",
    "missed calls",
    "missed voice call",
    "missed voice calls",
    "missed video call",
    "missed video calls",
    "missed group call",
    "missed audio call",
    "trucada perduda",
    "trucades perdudes",
    "trucada de veu perduda",
    "videotrucada perduda",
    "trucada de video perduda",
    "appel manque",
    "appels manques",
    "verpasster anruf",
    "verpasste anrufe",
    "chiamata persa",
    "chiamate perse",
    "videochiamata persa",
    "chamada perdida",
    "chamadas perdidas",
];

/// "… de Marta" / "… from Marta" after a phrase: who.
const FROM: &[&str] = &[" de ", " from ", " von ", " da "];

/// Phrases that come after who ("Marta te está llamando").
const AFTER_WHO: &[&str] = &[
    "te esta llamando",
    "esta llamando",
    "te esta videollamando",
    "te esta llamando por video",
    "is calling you",
    "is calling",
    "is video calling you",
    "t esta trucant",
    "esta trucant",
];

/// The apps that ring: their calls keep Windows' banner (its Answer button)
/// whatever else ASTRA does with their notifications. Matched within the
/// app's id, case aside.
const CALLING_APPS: &[&str] = &[
    "whatsapp",
    "yourphone",
    "phonelink",
    "teams",
    "discord",
    "telegram",
    "skype",
    "zoom",
    "signal",
    "messenger",
    "slack",
    "webex",
    "viber",
    "facetime",
];

/// Whether the app (its AppUserModelID) is one that rings.
pub fn is_calling_app(app_id: &str) -> bool {
    let id = app_id.to_ascii_lowercase();
    !id.is_empty() && CALLING_APPS.iter().any(|a| id.contains(a))
}

/// What the notification says about a call, if anything: the phrase is the
/// whole title or the whole text (a count before it allowed: "2 llamadas
/// perdidas"), or the phrase and who ("Llamada entrante de Marta", "Marta te
/// está llamando"). Who is the other line when the phrase stands alone.
pub fn call_signal(title: &str, body: &str) -> Option<CallSignal> {
    let (t, b) = (normalize(title), normalize(body));
    let other = |own: &str| -> Option<String> {
        let line = if own == "title" { body } else { title };
        let line = line.trim();
        (!line.is_empty()).then(|| line.to_string())
    };
    for (line, own) in [(&b, "body"), (&t, "title")] {
        if let Some(s) = read(line) {
            return Some(match s {
                Read::Ringing { video, who } => CallSignal::Ringing {
                    who: who
                        .map(|w| original_who(if own == "title" { title } else { body }, &w))
                        .or_else(|| other(own)),
                    video,
                },
                Read::Missed { who } => CallSignal::Missed {
                    who: who
                        .map(|w| original_who(if own == "title" { title } else { body }, &w))
                        .or_else(|| other(own)),
                },
            });
        }
    }
    None
}

enum Read {
    Ringing { video: bool, who: Option<String> },
    Missed { who: Option<String> },
}

/// One normalised line, read for a call phrase.
fn read(line: &str) -> Option<Read> {
    let line = line.trim_start_matches(|c: char| c.is_ascii_digit()).trim();
    if line.is_empty() {
        return None;
    }
    if let Some((_, video)) = RINGING.iter().find(|(p, _)| *p == line) {
        // "está llamando" alone says nothing of who: the other line does.
        return Some(Read::Ringing {
            video: *video,
            who: None,
        });
    }
    if MISSED.contains(&line) {
        return Some(Read::Missed { who: None });
    }
    // "<phrase> de <who>"
    for sep in FROM {
        if let Some((head, who)) = line.split_once(sep) {
            let who = who.trim();
            if who.is_empty() {
                continue;
            }
            if let Some((_, video)) = RINGING.iter().find(|(p, _)| *p == head) {
                return Some(Read::Ringing {
                    video: *video,
                    who: Some(who.into()),
                });
            }
            if MISSED.contains(&head) {
                return Some(Read::Missed { who: Some(who.into()) });
            }
        }
    }
    // "<who> te está llamando"
    for phrase in AFTER_WHO {
        if let Some(who) = line.strip_suffix(phrase).map(str::trim) {
            if !who.is_empty() && who.split(' ').count() <= 4 {
                let video = RINGING.iter().any(|(p, v)| p == phrase && *v);
                return Some(Read::Ringing {
                    video,
                    who: Some(who.into()),
                });
            }
        }
    }
    None
}

/// Who as written in the notification (its capitals and accents), when the
/// normalised name can be found in it word for word; else as normalised.
fn original_who(line: &str, who: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let n = who.split(' ').count();
    for start in 0..words.len() {
        for len in n..=words.len().saturating_sub(start).min(n + 2) {
            let piece = words[start..start + len].join(" ");
            if normalize(&piece) == who {
                return piece.trim_matches(|c: char| c.is_ascii_punctuation() && c != '+').to_string();
            }
        }
    }
    who.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ringing(who: Option<&str>, video: bool) -> Option<CallSignal> {
        Some(CallSignal::Ringing {
            who: who.map(Into::into),
            video,
        })
    }

    fn missed(who: Option<&str>) -> Option<CallSignal> {
        Some(CallSignal::Missed {
            who: who.map(Into::into),
        })
    }

    #[test]
    fn whatsapp_and_phone_link_calls_ring() {
        assert_eq!(call_signal("Marta", "Llamada de voz entrante"), ringing(Some("Marta"), false));
        assert_eq!(call_signal("Marta", "Videollamada entrante"), ringing(Some("Marta"), true));
        assert_eq!(
            call_signal("+34 600 11 22 33", "Llamada entrante"),
            ringing(Some("+34 600 11 22 33"), false)
        );
        assert_eq!(call_signal("Mum", "Incoming video call"), ringing(Some("Mum"), true));
        assert_eq!(call_signal("Pare", "Trucada de veu entrant…"), ringing(Some("Pare"), false));
    }

    #[test]
    fn who_can_be_in_the_same_line() {
        assert_eq!(
            call_signal("Llamada entrante de Lucía Martín", ""),
            ringing(Some("Lucía Martín"), false)
        );
        assert_eq!(
            call_signal("Incoming call from Alex", "Microsoft Teams"),
            ringing(Some("Alex"), false)
        );
        assert_eq!(
            call_signal("Microsoft Teams", "Lucía te está llamando"),
            ringing(Some("Lucía"), false)
        );
        assert_eq!(call_signal("Discord", "Alex is calling you"), ringing(Some("Alex"), false));
    }

    #[test]
    fn missed_calls_are_told_apart() {
        assert_eq!(call_signal("Marta", "Llamada de voz perdida"), missed(Some("Marta")));
        assert_eq!(call_signal("2 llamadas perdidas", "Marta"), missed(Some("Marta")));
        assert_eq!(call_signal("Missed call from Mum", ""), missed(Some("Mum")));
        assert_eq!(call_signal("Pare", "Trucada perduda"), missed(Some("Pare")));
    }

    #[test]
    fn a_message_about_calling_is_a_message() {
        assert_eq!(call_signal("Marta", "Te estoy llamando, cógelo"), None);
        assert_eq!(call_signal("Marta", "¿Te llamo luego?"), None);
        assert_eq!(
            call_signal("Equipo", "Mañana hay llamada entrante con el cliente a las 10"),
            None
        );
        assert_eq!(call_signal("Marta", "Mira esto: missed call from mum lol"), None);
        assert_eq!(call_signal("Factura", "Tu factura ya está disponible"), None);
        // A long sentence ending in the phrase is not who + phrase.
        assert_eq!(
            call_signal("Nota", "dice que el jefe de la otra oficina de ventas te esta llamando"),
            None
        );
    }

    #[test]
    fn the_apps_that_ring_are_known() {
        assert!(is_calling_app("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"));
        assert!(is_calling_app("Microsoft.YourPhone_8wekyb3d8bbwe!App"));
        assert!(is_calling_app("MSTeams_8wekyb3d8bbwe!MSTeams"));
        assert!(is_calling_app("com.squirrel.Discord.Discord"));
        assert!(!is_calling_app("Microsoft.Office.OUTLOOK.EXE.15"));
        assert!(!is_calling_app(""));
    }
}
