//! The island's call page (a call going on: Discord, Teams, Zoom, WhatsApp…):
//! which calling app it is, from the program Windows' camera and microphone
//! record names, and what ASTRA may do for it — the pure part of
//! `astra_platform::call`.
//!
//! - **Mute** works for every app: its own capture session is muted (only
//!   that app stops hearing the microphone), else the default microphone.
//! - **Hang up** only where the app has a documented keyboard shortcut for
//!   it, sent to that app's own window: Microsoft Teams (Ctrl+Shift+H, "Leave
//!   the call") and Zoom (Alt+Q, "End meeting": Zoom then asks to confirm).
//!   Discord, Google Meet in a browser and the rest have none: no button.
//! - **Open** brings the app's window forward, for every app.
//!
//! Keystrokes are only ever sent to a window whose own program this module
//! names Teams or Zoom ([`CallApp::of_program`]): never from the name the UI
//! passed, never to any other app.

use serde::{Deserialize, Serialize};

/// The calling apps ASTRA tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CallApp {
    Teams,
    Zoom,
    Discord,
    WhatsApp,
    Skype,
    Slack,
    Telegram,
    Signal,
    Webex,
    /// A web browser (Google Meet, a call in a tab): the tab cannot be told.
    Browser,
    Other,
}

/// A key with its modifiers, as `SendInput` presses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// An upper-case letter (its virtual-key code is its ASCII code).
    pub key: char,
}

/// How hanging up goes in that app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HangUp {
    /// The shortcut leaves the call at once (Teams).
    Direct,
    /// The shortcut asks first, in the app (Zoom's "End meeting").
    Confirm,
}

/// The call's program as the camera and microphone record gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    /// A desktop program's file.
    #[serde(default)]
    pub exe: Option<String>,
    /// A Store app's package family name (`MSTeams_8wekyb3d8bbwe`).
    #[serde(default)]
    pub package: Option<String>,
    /// Its name as shown (only to tell the app where nothing else does).
    #[serde(default)]
    pub name: String,
}

/// The file name without its folder or extension, lower case.
fn stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.to_ascii_lowercase()
}

/// A Store app's package family name from where its program lives:
/// `…\WindowsApps\MSTeams_24335.206.3123.4870_x64__8wekyb3d8bbwe\ms-teams.exe`
/// → `MSTeams_8wekyb3d8bbwe` (a package's folder is
/// `Name_Version_Arch_ResourceId_PublisherId`; its family, `Name_PublisherId`).
pub fn package_family_of_path(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(['\\', '/']).collect();
    let at = parts.iter().position(|p| p.eq_ignore_ascii_case("WindowsApps"))?;
    let folder = parts.get(at + 1)?;
    let fields: Vec<&str> = folder.split('_').collect();
    if fields.len() < 5 {
        return None;
    }
    let (name, publisher) = (fields[0], fields[fields.len() - 1]);
    (!name.is_empty() && !publisher.is_empty()).then(|| format!("{name}_{publisher}"))
}

impl CallApp {
    /// By a program's file, or a Store app's package family (the name only
    /// where neither is known: Linux).
    pub fn of(target: &Target) -> CallApp {
        let by_package = target
            .package
            .as_deref()
            .map(Self::of_package)
            .filter(|a| *a != CallApp::Other);
        if let Some(app) = by_package {
            return app;
        }
        if let Some(exe) = target.exe.as_deref() {
            return Self::of_program(exe);
        }
        Self::of_stem(&target.name.to_ascii_lowercase().replace(' ', ""))
    }

    /// By the program's file alone: what decides where keystrokes may go.
    pub fn of_program(exe: &str) -> CallApp {
        if let Some(family) = package_family_of_path(exe) {
            let app = Self::of_package(&family);
            if app != CallApp::Other {
                return app;
            }
        }
        Self::of_stem(&stem(exe))
    }

    fn of_package(family: &str) -> CallApp {
        let f = family.to_ascii_lowercase();
        let name = f.split('_').next().unwrap_or("");
        match name {
            "msteams" | "microsoftteams" => CallApp::Teams,
            "5319275a.whatsappdesktop" => CallApp::WhatsApp,
            "microsoft.skypeapp" => CallApp::Skype,
            "telegrammessengerllp.telegramdesktop" => CallApp::Telegram,
            _ => CallApp::Other,
        }
    }

    fn of_stem(stem: &str) -> CallApp {
        match stem {
            "teams" | "ms-teams" | "msteams" | "microsoftteams" => CallApp::Teams,
            "zoom" | "zoomworkplace" | "zoommeetings" => CallApp::Zoom,
            "discord" | "discordptb" | "discordcanary" => CallApp::Discord,
            "whatsapp" | "whatsapp.root" => CallApp::WhatsApp,
            "skype" => CallApp::Skype,
            "slack" => CallApp::Slack,
            "telegram" => CallApp::Telegram,
            "signal" => CallApp::Signal,
            "webex" | "webexhost" | "ciscocollabhost" | "ciscowebexstart" => CallApp::Webex,
            "chrome" | "googlechrome" | "msedge" | "microsoftedge" | "firefox" | "brave" | "opera" | "vivaldi" | "arc"
            | "zen" | "chromium" | "librewolf" | "waterfox" => CallApp::Browser,
            _ => CallApp::Other,
        }
    }

    /// The app's own shortcut to hang up, and how it goes; `None` where it has
    /// none that is documented (no button then).
    pub fn hang_up(self) -> Option<(Chord, HangUp)> {
        match self {
            // "Leave a call or meeting" (Microsoft's list of Teams shortcuts).
            CallApp::Teams => Some((
                Chord {
                    ctrl: true,
                    shift: true,
                    alt: false,
                    key: 'H',
                },
                HangUp::Direct,
            )),
            // "End meeting" (Zoom's hot keys): Zoom asks to confirm.
            CallApp::Zoom => Some((
                Chord {
                    ctrl: false,
                    shift: false,
                    alt: true,
                    key: 'Q',
                },
                HangUp::Confirm,
            )),
            _ => None,
        }
    }

    /// The window class of the app's call window, when it has one of its own
    /// (Zoom's meeting window): the shortcut goes there and nowhere else.
    pub fn call_window_class(self) -> Option<&'static str> {
        match self {
            CallApp::Zoom => Some("ZPContentViewWndClass"),
            _ => None,
        }
    }
}

impl Target {
    /// Whether a running program (its file) is the call's: the same file, or
    /// the same Store package.
    pub fn matches(&self, exe: &str) -> bool {
        if let Some(own) = self.exe.as_deref() {
            if !own.is_empty() && own.eq_ignore_ascii_case(exe) {
                return true;
            }
        }
        match (self.package.as_deref(), package_family_of_path(exe)) {
            (Some(p), Some(f)) => !p.is_empty() && p.eq_ignore_ascii_case(&f),
            _ => false,
        }
    }

    /// Something to look for: a file or a package (a name alone is not).
    pub fn is_known(&self) -> bool {
        self.exe.as_deref().is_some_and(|e| !e.is_empty()) || self.package.as_deref().is_some_and(|p| !p.is_empty())
    }
}

/// Where the microphone was muted for the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MuteScope {
    /// Only the calling app's own capture (the others still hear it).
    App,
    /// The whole default microphone (the app's capture could not be found).
    Mic,
}

/// Which of a program's windows takes the hang-up shortcut: among them (in
/// Z-order, the top one first; each with its window class), the app's call
/// window when it has one of its own, else the top one. `None`: none fit
/// (Zoom with no meeting window: nothing is sent).
pub fn hang_up_window<W: Copy>(app: CallApp, windows: &[(W, String)]) -> Option<W> {
    match app.call_window_class() {
        Some(class) => windows.iter().find(|(_, c)| c == class).map(|(w, _)| *w),
        None => windows.first().map(|(w, _)| *w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(path: &str) -> Target {
        Target {
            exe: Some(path.into()),
            package: None,
            name: String::new(),
        }
    }

    #[test]
    fn apps_are_told_by_their_program() {
        assert_eq!(
            CallApp::of(&exe(r"C:\Users\j\AppData\Local\Discord\app-1.0.9172\Discord.exe")),
            CallApp::Discord
        );
        assert_eq!(
            CallApp::of(&exe(r"C:\Users\j\AppData\Local\DiscordPTB\app-1.0\DiscordPTB.exe")),
            CallApp::Discord
        );
        assert_eq!(
            CallApp::of(&exe(r"C:\Users\j\AppData\Local\Microsoft\Teams\current\Teams.exe")),
            CallApp::Teams
        );
        assert_eq!(
            CallApp::of(&exe(r"C:\Users\j\AppData\Roaming\Zoom\bin\Zoom.exe")),
            CallApp::Zoom
        );
        assert_eq!(
            CallApp::of(&exe(r"C:\Program Files\Google\Chrome\Application\chrome.exe")),
            CallApp::Browser
        );
        assert_eq!(CallApp::of(&exe(r"C:\Program Files\Zen Browser\zen.exe")), CallApp::Browser);
        assert_eq!(CallApp::of(&exe(r"C:\Games\Something\game.exe")), CallApp::Other);
    }

    #[test]
    fn store_apps_are_told_by_their_package() {
        let teams = Target {
            exe: None,
            package: Some("MSTeams_8wekyb3d8bbwe".into()),
            name: "Microsoft Teams".into(),
        };
        assert_eq!(CallApp::of(&teams), CallApp::Teams);
        let whatsapp = Target {
            exe: None,
            package: Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm".into()),
            name: "WhatsApp".into(),
        };
        assert_eq!(CallApp::of(&whatsapp), CallApp::WhatsApp);
        // The new Teams' program, inside its package's folder.
        let path = r"C:\Program Files\WindowsApps\MSTeams_24335.206.3123.4870_x64__8wekyb3d8bbwe\ms-teams.exe";
        assert_eq!(package_family_of_path(path).as_deref(), Some("MSTeams_8wekyb3d8bbwe"));
        assert_eq!(CallApp::of_program(path), CallApp::Teams);
        assert!(teams.matches(path));
        assert!(!teams.matches(r"C:\Program Files\WindowsApps\Other.App_1.0.0.0_x64__abc\other.exe"));
        assert_eq!(package_family_of_path(r"C:\Program Files\Zoom\Zoom.exe"), None);
    }

    #[test]
    fn a_name_alone_tells_the_app_only_where_nothing_else_does() {
        let named = |n: &str| Target {
            exe: None,
            package: None,
            name: n.into(),
        };
        assert_eq!(CallApp::of(&named("Discord")), CallApp::Discord);
        assert_eq!(CallApp::of(&named("Microsoft Teams")), CallApp::Teams);
        assert!(!named("Microsoft Teams").is_known());
        // A program file wins over a name that says otherwise.
        let mut t = exe(r"C:\x\evil.exe");
        t.name = "Microsoft Teams".into();
        assert_eq!(CallApp::of(&t), CallApp::Other);
    }

    #[test]
    fn only_teams_and_zoom_hang_up() {
        let (chord, how) = CallApp::Teams.hang_up().unwrap();
        assert_eq!((chord.ctrl, chord.shift, chord.alt, chord.key), (true, true, false, 'H'));
        assert_eq!(how, HangUp::Direct);
        let (chord, how) = CallApp::Zoom.hang_up().unwrap();
        assert_eq!((chord.ctrl, chord.shift, chord.alt, chord.key), (false, false, true, 'Q'));
        assert_eq!(how, HangUp::Confirm);
        for app in [
            CallApp::Discord,
            CallApp::Browser,
            CallApp::WhatsApp,
            CallApp::Slack,
            CallApp::Other,
        ] {
            assert!(app.hang_up().is_none(), "{app:?}");
        }
    }

    #[test]
    fn programs_match_by_file_or_package_never_by_name() {
        let t = exe(r"C:\Users\j\AppData\Local\Discord\app-1.0.9172\Discord.exe");
        assert!(t.matches(r"c:\users\j\appdata\local\discord\app-1.0.9172\discord.exe"));
        assert!(!t.matches(r"C:\Users\j\AppData\Local\Discord\app-1.0.9100\Discord.exe"));
        assert!(!Target::default().matches(r"C:\x\Discord.exe"));
        assert!(!Target::default().is_known());
    }

    #[test]
    fn zoom_hangs_up_only_in_its_meeting_window() {
        let windows = [
            (1, "ZPFloatToolbarClass".to_string()),
            (2, "ZPContentViewWndClass".to_string()),
        ];
        assert_eq!(hang_up_window(CallApp::Zoom, &windows), Some(2));
        assert_eq!(hang_up_window(CallApp::Zoom, &windows[..1]), None);
        assert_eq!(hang_up_window(CallApp::Teams, &windows), Some(1));
        assert_eq!(hang_up_window::<i32>(CallApp::Teams, &[]), None);
    }
}
