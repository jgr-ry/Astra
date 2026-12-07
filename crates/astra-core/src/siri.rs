//! «Oye Siri» and the Apple Watch control the PC: `POST /do` from an iPhone
//! Shortcut (one per phrase: a Shortcut called «Bloquea el PC» is run by
//! saying «Oye Siri, bloquea el PC»; the Shortcuts app on watchOS runs the
//! same Shortcuts from the Watch). Pure; the app does them
//! (crates/astra-app/src/siri.rs), on the Shortcuts listener with its token,
//! limits and home-network rule (`crate::shortcuts`).
//!
//! A fixed list of actions, never a command line: lock the PC, the screen
//! off, the music (play, pause, next, previous), the volume (up, down, a
//! level, mute), Do not disturb, ASTRA's modes, recording the screen, a
//! screenshot, the palette. Each can be switched off in Settings; one that
//! is off answers 403 with a word that says so, one ASTRA does not have 400.
//!
//! The body: `{"action": "<id>"}`, and for a volume level
//! `{"action": "volumeSet", "value": 40}`. The id is the one Settings shows
//! (`SiriAction::id`); a few names in Spanish, Catalan and English are taken
//! too, as someone may type them in the Shortcut («pausa», «bloquear»).

use serde::{Deserialize, Serialize};

use crate::iphone::fold;
use crate::personality::Mode;
use crate::shortcuts::{clean, Reject};

pub const PATH_DO: &str = "/do";
/// How many points «Sube el volumen» and «Baja el volumen» move it (as «Oye
/// ASTRA» does, crates/astra-app/src/voice.rs).
pub const VOLUME_STEP: i32 = 10;

/// What Siri may ask the PC for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SiriAction {
    Lock,
    ScreenOff,
    PlayPause,
    Play,
    Pause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    /// A level, 0–100 (`value`).
    VolumeSet,
    Mute,
    Unmute,
    DndOn,
    DndOff,
    ModeWork,
    ModeGame,
    ModeNight,
    /// Back to Normal (whatever mode is on goes off).
    ModeOff,
    RecordStart,
    RecordStop,
    Screenshot,
    Palette,
}

/// Where an action is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doer {
    /// By ASTRA itself (Rust): the lock, the screen, the music, the volume,
    /// Do not disturb, the modes.
    Pc,
    /// By the island (the page): recording, the screenshot, the palette —
    /// what «Oye ASTRA» also has the island do.
    Island,
}

impl SiriAction {
    pub const ALL: [SiriAction; 22] = [
        SiriAction::Lock,
        SiriAction::ScreenOff,
        SiriAction::PlayPause,
        SiriAction::Play,
        SiriAction::Pause,
        SiriAction::Next,
        SiriAction::Previous,
        SiriAction::VolumeUp,
        SiriAction::VolumeDown,
        SiriAction::VolumeSet,
        SiriAction::Mute,
        SiriAction::Unmute,
        SiriAction::DndOn,
        SiriAction::DndOff,
        SiriAction::ModeWork,
        SiriAction::ModeGame,
        SiriAction::ModeNight,
        SiriAction::ModeOff,
        SiriAction::RecordStart,
        SiriAction::RecordStop,
        SiriAction::Screenshot,
        SiriAction::Palette,
    ];

    /// As Settings, the island and the Shortcut's body name it.
    pub fn id(self) -> &'static str {
        match self {
            SiriAction::Lock => "lock",
            SiriAction::ScreenOff => "screenOff",
            SiriAction::PlayPause => "playPause",
            SiriAction::Play => "play",
            SiriAction::Pause => "pause",
            SiriAction::Next => "next",
            SiriAction::Previous => "previous",
            SiriAction::VolumeUp => "volumeUp",
            SiriAction::VolumeDown => "volumeDown",
            SiriAction::VolumeSet => "volumeSet",
            SiriAction::Mute => "mute",
            SiriAction::Unmute => "unmute",
            SiriAction::DndOn => "dndOn",
            SiriAction::DndOff => "dndOff",
            SiriAction::ModeWork => "modeWork",
            SiriAction::ModeGame => "modeGame",
            SiriAction::ModeNight => "modeNight",
            SiriAction::ModeOff => "modeOff",
            SiriAction::RecordStart => "recordStart",
            SiriAction::RecordStop => "recordStop",
            SiriAction::Screenshot => "screenshot",
            SiriAction::Palette => "palette",
        }
    }

    pub fn doer(self) -> Doer {
        match self {
            SiriAction::RecordStart | SiriAction::RecordStop | SiriAction::Screenshot | SiriAction::Palette => Doer::Island,
            _ => Doer::Pc,
        }
    }

    /// ASTRA's mode it switches to, if it is one of the modes.
    pub fn mode(self) -> Option<Mode> {
        match self {
            SiriAction::ModeWork => Some(Mode::Work),
            SiriAction::ModeGame => Some(Mode::Game),
            SiriAction::ModeNight => Some(Mode::Night),
            SiriAction::ModeOff => Some(Mode::Normal),
            _ => None,
        }
    }

    /// Not with the PC locked: what shows something on its screen (the
    /// palette, the capture's chooser) or starts recording it. The rest
    /// (the music, the volume, the lock itself) is fine from the lock screen.
    pub fn needs_unlocked(self) -> bool {
        matches!(self, SiriAction::RecordStart | SiriAction::Screenshot | SiriAction::Palette)
    }

    /// On when the feature is first switched on: the music, the volume, Do
    /// not disturb, the modes, the lock, the screen off, the screenshot and
    /// the palette. Recording the screen waits until the user asks for it.
    pub fn on_by_default(self) -> bool {
        !matches!(self, SiriAction::RecordStart | SiriAction::RecordStop)
    }
}

/// The list Settings starts with (`on_by_default`).
pub fn default_enabled() -> Vec<SiriAction> {
    SiriAction::ALL.into_iter().filter(|a| a.on_by_default()).collect()
}

/// The list as kept: each action once, in the order of `SiriAction::ALL`.
pub fn sanitize_enabled(list: Vec<SiriAction>) -> Vec<SiriAction> {
    SiriAction::ALL.into_iter().filter(|a| list.contains(a)).collect()
}

/// Other names an action may be asked by (folded: `iphone::fold`).
const ALIASES: &[(SiriAction, &[&str])] = &[
    (
        SiriAction::Lock,
        &["bloquear", "bloquea", "bloquea el pc", "bloqueja", "lock pc", "lock the pc"],
    ),
    (
        SiriAction::ScreenOff,
        &[
            "screen off",
            "apagar pantalla",
            "apaga la pantalla",
            "pantalla apagada",
            "apaga la pantalla del pc",
        ],
    ),
    (
        SiriAction::PlayPause,
        &["play pause", "playpause", "toggle", "reproducir pausar"],
    ),
    (SiriAction::Play, &["reproducir", "reproduce", "continuar", "sigue", "resume"]),
    (SiriAction::Pause, &["pausa", "pausar", "para", "stop music"]),
    (SiriAction::Next, &["siguiente", "seguent", "skip", "next track"]),
    (SiriAction::Previous, &["anterior", "previous track", "back"]),
    (
        SiriAction::VolumeUp,
        &["sube", "subir volumen", "sube el volumen", "volume up", "puja el volum"],
    ),
    (
        SiriAction::VolumeDown,
        &["baja", "bajar volumen", "baja el volumen", "volume down", "abaixa el volum"],
    ),
    (
        SiriAction::VolumeSet,
        &["volume", "volumen", "volum", "volumen al", "set volume"],
    ),
    (SiriAction::Mute, &["silencio", "silenciar", "silencia", "silenci"]),
    (SiriAction::Unmute, &["quitar silencio", "activar sonido", "treu el silenci"]),
    (
        SiriAction::DndOn,
        &["dnd", "dnd on", "no molestar", "no molestis", "do not disturb"],
    ),
    (
        SiriAction::DndOff,
        &["dnd off", "quitar no molestar", "no molestar off", "do not disturb off"],
    ),
    (
        SiriAction::ModeWork,
        &["work", "trabajo", "feina", "modo trabajo", "mode feina"],
    ),
    (SiriAction::ModeGame, &["game", "juego", "joc", "modo juego", "mode joc"]),
    (SiriAction::ModeNight, &["night", "noche", "nit", "modo noche", "mode nit"]),
    (
        SiriAction::ModeOff,
        &["normal", "mode off", "modo normal", "sin modo", "modes off"],
    ),
    (
        SiriAction::RecordStart,
        &["record", "grabar", "graba la pantalla", "grabar pantalla", "gravar"],
    ),
    (
        SiriAction::RecordStop,
        &["stop recording", "parar grabacion", "deja de grabar", "para de grabar"],
    ),
    (
        SiriAction::Screenshot,
        &["captura", "captura de pantalla", "haz una captura", "snip"],
    ),
    (
        SiriAction::Palette,
        &["paleta", "abre la paleta", "abrir paleta", "spotlight"],
    ),
];

/// The action named `name` (its id in any case, or one of its other names).
pub fn action_named(name: &str) -> Option<SiriAction> {
    let f = fold(name).replace(['_', '-'], " ");
    let compact: String = f.chars().filter(|c| !c.is_whitespace()).collect();
    SiriAction::ALL
        .into_iter()
        .find(|a| a.id().eq_ignore_ascii_case(&compact))
        .or_else(|| ALIASES.iter().find(|(_, names)| names.contains(&f.as_str())).map(|(a, _)| *a))
}

/// What the Shortcut asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub action: SiriAction,
    /// The level, for `VolumeSet` (0–100).
    pub value: Option<u8>,
}

/// A level as a Shortcut may send it: a number (45, 45.0, 0.45 as a
/// fraction of one), or text from an «Ask» or «Número» field ("45", "45 %",
/// "45,5").
fn level(v: &serde_json::Value) -> Option<u8> {
    let f = match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok(),
        _ => None,
    }
    .filter(|f| f.is_finite())?;
    let f = if f > 0.0 && f < 1.0 { f * 100.0 } else { f };
    (0.0..=100.0).contains(&f).then(|| f.round() as u8)
}

/// The body of `/do`: `{"action": "pause"}`, `{"action": "volumeSet",
/// "value": 40}`. Bad JSON, no action or a level that is not one: 400; an
/// action ASTRA does not have: `UnknownAction`.
pub fn parse_do(bytes: &[u8]) -> Result<Command, Reject> {
    if bytes.len() > crate::iphone::MAX_SMALL_BODY {
        return Err(Reject::TooLarge);
    }
    let map = match serde_json::from_slice(bytes).map_err(|_| Reject::BadRequest)? {
        serde_json::Value::Object(map) => map,
        _ => return Err(Reject::BadRequest),
    };
    let name = match ["action", "do", "accion", "command"].iter().find_map(|k| map.get(*k)) {
        Some(serde_json::Value::String(s)) => clean(s),
        _ => return Err(Reject::BadRequest),
    };
    if name.is_empty() {
        return Err(Reject::BadRequest);
    }
    let action = action_named(&name).ok_or(Reject::UnknownAction)?;
    let value = match ["value", "level", "volume", "valor"].iter().find_map(|k| map.get(*k)) {
        Some(v) => Some(level(v).ok_or(Reject::BadRequest)?),
        None => None,
    };
    if action == SiriAction::VolumeSet && value.is_none() {
        return Err(Reject::BadRequest);
    }
    Ok(Command {
        action,
        value: (action == SiriAction::VolumeSet).then_some(value).flatten(),
    })
}

/// Whether ASTRA may do it: switched on in Settings (`ActionOff`: 403) and,
/// for what shows on the screen, the PC not locked (`Locked`: 423).
pub fn allowed(command: &Command, enabled: &[SiriAction], locked: bool) -> Result<(), Reject> {
    if !enabled.contains(&command.action) {
        return Err(Reject::ActionOff);
    }
    if locked && command.action.needs_unlocked() {
        return Err(Reject::Locked);
    }
    Ok(())
}

/// The body to paste in a Shortcut for `action` (Settings shows it).
pub fn body_for(action: SiriAction) -> String {
    match action {
        SiriAction::VolumeSet => format!(r#"{{"action":"{}","value":40}}"#, action.id()),
        a => format!(r#"{{"action":"{}"}}"#, a.id()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(action: SiriAction) -> Command {
        Command { action, value: None }
    }

    #[test]
    fn ids_are_unique_and_read_back() {
        for a in SiriAction::ALL {
            assert_eq!(action_named(a.id()), Some(a), "{}", a.id());
            assert_eq!(action_named(&a.id().to_uppercase()), Some(a));
            // Serialized as its id (Settings keeps the list this way).
            assert_eq!(serde_json::to_value(a).unwrap(), serde_json::json!(a.id()));
        }
        let mut ids: Vec<_> = SiriAction::ALL.iter().map(|a| a.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SiriAction::ALL.len());
    }

    #[test]
    fn bodies_as_a_shortcut_sends_them() {
        assert_eq!(parse_do(br#"{"action":"pause"}"#), Ok(cmd(SiriAction::Pause)));
        assert_eq!(parse_do(br#"{"action":" Lock "}"#), Ok(cmd(SiriAction::Lock)));
        assert_eq!(parse_do(br#"{"action":"screen_off"}"#), Ok(cmd(SiriAction::ScreenOff)));
        assert_eq!(parse_do(r#"{"action":"Pausa"}"#.as_bytes()), Ok(cmd(SiriAction::Pause)));
        assert_eq!(
            parse_do(r#"{"action":"Bloquea el PC"}"#.as_bytes()),
            Ok(cmd(SiriAction::Lock))
        );
        assert_eq!(
            parse_do(r#"{"action":"Modo Trabajo"}"#.as_bytes()),
            Ok(cmd(SiriAction::ModeWork))
        );
        // A level: a Number field, a Text field, a fraction, with "%".
        let set = |v: u8| Command {
            action: SiriAction::VolumeSet,
            value: Some(v),
        };
        assert_eq!(parse_do(br#"{"action":"volumeSet","value":40}"#), Ok(set(40)));
        assert_eq!(parse_do(br#"{"action":"volumen","value":"25 %"}"#), Ok(set(25)));
        assert_eq!(parse_do(br#"{"action":"volumeSet","value":0.3}"#), Ok(set(30)));
        assert_eq!(parse_do(br#"{"action":"volumeSet","value":"55,6"}"#), Ok(set(56)));
        assert_eq!(parse_do(br#"{"action":"volumeSet","value":0}"#), Ok(set(0)));
        // A value on another action is ignored (not an error).
        assert_eq!(parse_do(br#"{"action":"next","value":3}"#), Ok(cmd(SiriAction::Next)));
    }

    #[test]
    fn bad_bodies_and_unknown_actions() {
        for bad in [
            &b""[..],
            b"pause",
            br#"["pause"]"#,
            br#"{"action":""}"#,
            br#"{"action":3}"#,
            br#"{"value":40}"#,
            br#"{"action":"volumeSet"}"#,
            br#"{"action":"volumeSet","value":140}"#,
            br#"{"action":"volumeSet","value":"loud"}"#,
            br#"{"action":"pause""#,
        ] {
            assert_eq!(parse_do(bad), Err(Reject::BadRequest), "{}", String::from_utf8_lossy(bad));
        }
        // Never a command line: anything not in the list is unknown.
        for unknown in ["shutdown", "cmd /c del", "rm -rf /", "powershell", "open calc.exe", "reboot"] {
            let body = serde_json::json!({ "action": unknown }).to_string();
            assert_eq!(parse_do(body.as_bytes()), Err(Reject::UnknownAction), "{unknown}");
        }
        assert_eq!(Reject::UnknownAction.status(), 400);
        let huge = format!(r#"{{"action":"pause","x":"{}"}}"#, "a".repeat(2000));
        assert_eq!(parse_do(huge.as_bytes()), Err(Reject::TooLarge));
    }

    #[test]
    fn switched_off_is_403_and_locked_holds_the_screen_ones() {
        let on = default_enabled();
        assert!(on.contains(&SiriAction::Pause) && on.contains(&SiriAction::Lock) && on.contains(&SiriAction::ModeWork));
        assert!(!on.contains(&SiriAction::RecordStart) && !on.contains(&SiriAction::RecordStop));
        let r = allowed(&cmd(SiriAction::RecordStart), &on, false);
        assert_eq!(r, Err(Reject::ActionOff));
        assert_eq!(Reject::ActionOff.status(), 403);
        assert!(Reject::ActionOff.word().contains("off"));
        assert_eq!(allowed(&cmd(SiriAction::Pause), &on, false), Ok(()));
        // Locked: the music and the lock still go; the palette does not.
        assert_eq!(allowed(&cmd(SiriAction::Pause), &on, true), Ok(()));
        assert_eq!(allowed(&cmd(SiriAction::Lock), &on, true), Ok(()));
        assert_eq!(allowed(&cmd(SiriAction::Palette), &on, true), Err(Reject::Locked));
        assert_eq!(Reject::Locked.status(), 423);
        assert_eq!(allowed(&cmd(SiriAction::Pause), &[], false), Err(Reject::ActionOff));
    }

    #[test]
    fn the_list_is_kept_in_order_once() {
        let kept = sanitize_enabled(vec![SiriAction::Palette, SiriAction::Lock, SiriAction::Lock]);
        assert_eq!(kept, vec![SiriAction::Lock, SiriAction::Palette]);
        assert_eq!(sanitize_enabled(default_enabled()), default_enabled());
    }

    #[test]
    fn what_each_does_and_where() {
        assert_eq!(SiriAction::ModeOff.mode(), Some(Mode::Normal));
        assert_eq!(SiriAction::ModeNight.mode(), Some(Mode::Night));
        assert_eq!(SiriAction::Pause.mode(), None);
        assert_eq!(SiriAction::Screenshot.doer(), Doer::Island);
        assert_eq!(SiriAction::Lock.doer(), Doer::Pc);
        assert_eq!(body_for(SiriAction::Pause), r#"{"action":"pause"}"#);
        assert_eq!(
            parse_do(body_for(SiriAction::VolumeSet).as_bytes()).map(|c| c.value),
            Ok(Some(40))
        );
        for a in SiriAction::ALL {
            assert_eq!(parse_do(body_for(a).as_bytes()).map(|c| c.action), Ok(a));
        }
    }
}
