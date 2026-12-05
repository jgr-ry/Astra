//! Presentation mode (Settings › Features): while the user presents or shares
//! the screen, ASTRA hides itself and turns Do not disturb on; when it ends,
//! everything goes back to how it was.
//!
//! The platform layer lists the windows on screen (their class, their title
//! and the program they belong to, on the PC, never what is in them) and asks
//! here whether one of them says "presenting":
//!
//! - **PowerPoint's slide show**: its window of class `screenClass`.
//! - **Teams**: the "Sharing control bar" it shows while you share.
//! - **Zoom**: the floating toolbar it shows while you share.
//! - **A browser** (Google Meet, Teams on the web…): Chrome's and Edge's own
//!   bar, "meet.google.com is sharing your screen."
//!
//! Windows' own presentation mode is read by the platform layer itself.
//! [`Tracker`] turns those readings into a start and an end, and remembers
//! whether Do not disturb was ASTRA's doing, so it is put back only then.

use serde::Serialize;

/// What says the user is presenting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Windows' own presentation mode (`QUNS_PRESENTATION_MODE`).
    Windows,
    /// A PowerPoint slide show.
    Slideshow,
    /// Sharing the screen in Teams.
    Teams,
    /// Sharing the screen in Zoom.
    Zoom,
    /// A web page sharing the screen (Google Meet, Teams on the web…).
    Browser,
}

impl Why {
    /// For the log (never a window's title).
    pub fn id(self) -> &'static str {
        match self {
            Why::Windows => "windows",
            Why::Slideshow => "slideshow",
            Why::Teams => "teams",
            Why::Zoom => "zoom",
            Why::Browser => "browser",
        }
    }
}

/// PowerPoint's slide show window.
const SLIDESHOW_CLASS: &str = "screenClass";
/// Zoom's floating toolbar while you share (the meeting window itself,
/// `ZPContentViewWndClass`, is there for every call: not a sign).
const ZOOM_CLASSES: &[&str] = &["ZPFloatToolbarClass", "ZPToolBarParentWndClass"];
/// How the title of Teams' bar starts while you share (lower case).
const TEAMS_TITLES: &[&str] = &[
    "sharing control bar",
    "you're sharing",
    "you are sharing",
    "barra de control de uso compartido",
    "barra de control para compartir",
    "compartiendo",
    "estás compartiendo",
    "barra de control de l'ús compartit",
    "barra de control per compartir",
    "compartint",
    "estàs compartint",
];
/// What Chrome's and Edge's bar says while a page shares the screen or a
/// window (lower case; the page's address comes first).
const BROWSER_TITLES: &[&str] = &[
    "is sharing your screen",
    "is sharing your entire screen",
    "is sharing a window",
    "is sharing a screen",
    "está compartiendo tu pantalla",
    "está compartiendo la pantalla",
    "está compartiendo una pantalla",
    "está compartiendo una ventana",
    "està compartint la pantalla",
    "està compartint la teva pantalla",
    "està compartint una pantalla",
    "està compartint una finestra",
];
/// A browser's own window ends its title with the browser's name: a page
/// whose title happens to say "is sharing your screen" is not the bar.
const BROWSER_WINDOW_ENDS: &[&str] = &[
    " - google chrome",
    "microsoft edge",
    "microsoft\u{200b} edge",
    " - brave",
    " - opera",
    " - vivaldi",
    " - chromium",
];
const TEAMS_EXES: &[&str] = &["teams.exe", "ms-teams.exe", "msteams.exe"];
const ZOOM_EXES: &[&str] = &["zoom.exe"];
const POWERPOINT_EXES: &[&str] = &["powerpnt.exe"];
const BROWSER_EXES: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "chromium.exe",
];

/// The program's file name in lower case ("C:\\…\\POWERPNT.EXE" → "powerpnt.exe").
fn exe_name(exe: &str) -> String {
    exe.rsplit(['\\', '/']).next().unwrap_or("").trim().to_lowercase()
}

/// The program is one of `names`, or is not known (another user's or an
/// elevated process ASTRA may not ask about): the class and the title decide.
fn from(exe: &str, names: &[&str]) -> bool {
    let name = exe_name(exe);
    name.is_empty() || names.contains(&name.as_str())
}

fn teams_title(title: &str) -> bool {
    TEAMS_TITLES.iter().any(|t| title.starts_with(t))
}

fn browser_title(title: &str) -> bool {
    BROWSER_TITLES.iter().any(|t| title.contains(t)) && !BROWSER_WINDOW_ENDS.iter().any(|e| title.ends_with(e))
}

/// Cheap first look, before the program is asked for: could this window be
/// one of the signs? Most windows are ruled out here by class and title alone.
pub fn candidate(class: &str, title: &str) -> bool {
    if class == SLIDESHOW_CLASS || ZOOM_CLASSES.contains(&class) {
        return true;
    }
    let title = title.trim().to_lowercase();
    !title.is_empty() && (teams_title(&title) || browser_title(&title))
}

/// Whether a visible window (its class, its title and its program's file,
/// empty when not known) says the user is presenting or sharing the screen.
pub fn sharing_signal(class: &str, title: &str, exe: &str) -> Option<Why> {
    if class == SLIDESHOW_CLASS && from(exe, POWERPOINT_EXES) {
        return Some(Why::Slideshow);
    }
    if ZOOM_CLASSES.contains(&class) && from(exe, ZOOM_EXES) {
        return Some(Why::Zoom);
    }
    let title = title.trim().to_lowercase();
    if title.is_empty() {
        return None;
    }
    // Teams' bar is told by its title, so the program must be Teams itself.
    if !exe_name(exe).is_empty() && from(exe, TEAMS_EXES) && teams_title(&title) {
        return Some(Why::Teams);
    }
    if class.starts_with("Chrome_WidgetWin") && from(exe, BROWSER_EXES) && browser_title(&title) {
        return Some(Why::Browser);
    }
    None
}

/// Readings in a row without a sign before the presentation counts as over:
/// a slide show between two windows, a bar redrawn, is not an end.
pub const END_AFTER: u8 = 2;

/// What to do after a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// The user started presenting: hide, and turn Do not disturb on if
    /// `dnd_on` (it was off).
    Start {
        why: Why,
        dnd_on: bool,
    },
    /// It ended: show again, and turn Do not disturb off if `dnd_off` (ASTRA
    /// turned it on and the user left it so).
    End {
        dnd_off: bool,
    },
}

/// The presentation as ASTRA follows it, reading after reading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracker {
    presenting: Option<Why>,
    misses: u8,
    /// Do not disturb is on because ASTRA turned it on.
    ours: bool,
}

impl Tracker {
    /// Not presenting (as `default`, for a `static`).
    pub const fn new() -> Tracker {
        Tracker {
            presenting: None,
            misses: 0,
            ours: false,
        }
    }

    pub fn presenting(&self) -> bool {
        self.presenting.is_some()
    }

    /// Whether Do not disturb is ASTRA's to turn off when this ends.
    pub fn owns_dnd(&self) -> bool {
        self.ours
    }

    /// A new reading: `seen` is the sign found (if any), `dnd` whether Do not
    /// disturb is on now.
    pub fn update(&mut self, seen: Option<Why>, dnd: bool) -> Step {
        // The user turned it off meanwhile: it is theirs again.
        if self.ours && !dnd {
            self.ours = false;
        }
        match (seen, self.presenting) {
            (Some(why), None) => {
                self.presenting = Some(why);
                self.misses = 0;
                self.ours = !dnd;
                Step::Start { why, dnd_on: !dnd }
            }
            (Some(_), Some(_)) => {
                self.misses = 0;
                Step::Nothing
            }
            (None, Some(_)) => {
                self.misses = self.misses.saturating_add(1);
                if self.misses >= END_AFTER {
                    self.end(dnd)
                } else {
                    Step::Nothing
                }
            }
            (None, None) => Step::Nothing,
        }
    }

    /// The feature was switched off (or ASTRA quits): over now.
    pub fn stop(&mut self, dnd: bool) -> Step {
        if self.presenting.is_none() {
            return Step::Nothing;
        }
        self.end(dnd)
    }

    fn end(&mut self, dnd: bool) -> Step {
        let dnd_off = self.ours && dnd;
        *self = Tracker::default();
        Step::End { dnd_off }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    const TEAMS: &str = r"C:\Program Files\WindowsApps\MSTeams_8wekyb3d8bbwe\ms-teams.exe";
    const CLASSIC_TEAMS: &str = r"C:\Users\ana\AppData\Local\Microsoft\Teams\current\Teams.exe";
    const ZOOM: &str = r"C:\Users\ana\AppData\Roaming\Zoom\bin\Zoom.exe";
    const POWERPOINT: &str = r"C:\Program Files\Microsoft Office\root\Office16\POWERPNT.EXE";

    fn sign(class: &str, title: &str, exe: &str) -> Option<Why> {
        // Every sign passes the first look too.
        let s = sharing_signal(class, title, exe);
        if s.is_some() {
            assert!(candidate(class, title), "{class} / {title}");
        }
        s
    }

    #[test]
    fn a_powerpoint_slide_show_is_presenting() {
        assert_eq!(
            sign("screenClass", "Presentación de PowerPoint - [Ventas.pptx]", POWERPOINT),
            Some(Why::Slideshow)
        );
        assert_eq!(sign("screenClass", "", ""), Some(Why::Slideshow));
        // PowerPoint's editing window is not.
        assert_eq!(sign("PPTFrameClass", "Ventas.pptx - PowerPoint", POWERPOINT), None);
        // Another program's window of the same class is not PowerPoint's.
        assert_eq!(sign("screenClass", "", r"C:\Tools\other.exe"), None);
    }

    #[test]
    fn teams_sharing_bar_in_spanish_english_and_catalan() {
        for title in [
            "Sharing control bar | Microsoft Teams",
            "Barra de control de uso compartido | Microsoft Teams",
            "Compartiendo pantalla | Microsoft Teams",
            "Estás compartiendo | Microsoft Teams",
            "Barra de control de l'ús compartit | Microsoft Teams",
            "Compartint la pantalla | Microsoft Teams",
        ] {
            assert_eq!(sign("TeamsWebView", title, TEAMS), Some(Why::Teams), "{title}");
            assert_eq!(sign("Chrome_WidgetWin_1", title, CLASSIC_TEAMS), Some(Why::Teams), "{title}");
        }
        // A call, a chat or a channel about sharing is not sharing.
        for title in [
            "Reunión semanal | Microsoft Teams",
            "Chat | Compartiendo ideas | Microsoft Teams",
            "Knowledge sharing | Microsoft Teams",
        ] {
            assert_eq!(sign("TeamsWebView", title, TEAMS), None, "{title}");
        }
        // The same words in another program, or one ASTRA cannot name, are not Teams.
        assert_eq!(
            sign(
                "Notepad",
                "Compartiendo pantalla.txt - Bloc de notas",
                r"C:\Windows\notepad.exe"
            ),
            None
        );
        assert_eq!(sign("Notepad", "Compartiendo pantalla.txt - Bloc de notas", ""), None);
    }

    #[test]
    fn zoom_sharing_toolbar() {
        assert_eq!(sign("ZPFloatToolbarClass", "", ZOOM), Some(Why::Zoom));
        assert_eq!(sign("ZPToolBarParentWndClass", "", ZOOM), Some(Why::Zoom));
        // The meeting window is there for every call.
        assert_eq!(sign("ZPContentViewWndClass", "Zoom Meeting", ZOOM), None);
        assert_eq!(sign("ZPContentViewWndClass", "Reunión Zoom", ZOOM), None);
    }

    #[test]
    fn a_browser_sharing_the_screen_in_spanish_english_and_catalan() {
        for title in [
            "meet.google.com is sharing your screen.",
            "meet.google.com is sharing a window.",
            "meet.google.com está compartiendo tu pantalla.",
            "meet.google.com está compartiendo una ventana.",
            "teams.microsoft.com està compartint la pantalla.",
            "meet.google.com està compartint una finestra.",
        ] {
            assert_eq!(sign("Chrome_WidgetWin_1", title, CHROME), Some(Why::Browser), "{title}");
            assert_eq!(sign("Chrome_WidgetWin_1", title, EDGE), Some(Why::Browser), "{title}");
            assert_eq!(sign("Chrome_WidgetWin_1", title, ""), Some(Why::Browser), "{title}");
        }
        // The browser's own window, on a page that talks about it, is not the bar.
        assert_eq!(
            sign(
                "Chrome_WidgetWin_1",
                "How to tell who is sharing your screen - Google Chrome",
                CHROME
            ),
            None
        );
        assert_eq!(
            sign(
                "Chrome_WidgetWin_1",
                "Quién está compartiendo tu pantalla - Personal: Microsoft\u{200b} Edge",
                EDGE
            ),
            None
        );
        // A Meet call without sharing.
        assert_eq!(
            sign("Chrome_WidgetWin_1", "Meet - abc-defg-hij - Google Chrome", CHROME),
            None
        );
        // An Electron app that is not a browser (Discord, Slack…).
        assert_eq!(
            sign("Chrome_WidgetWin_1", "x is sharing your screen.", r"C:\Apps\Discord.exe"),
            None
        );
    }

    #[test]
    fn ordinary_windows_are_not_looked_at_closely() {
        assert!(!candidate("CabinetWClass", "Documentos"));
        assert!(!candidate("Chrome_WidgetWin_1", "YouTube - Google Chrome"));
        assert!(!candidate("Chrome_WidgetWin_1", ""));
        assert!(candidate("screenClass", ""));
        assert_eq!(sharing_signal("Shell_TrayWnd", "", ""), None);
    }

    #[test]
    fn exe_names_are_read_from_any_path() {
        assert_eq!(exe_name(POWERPOINT), "powerpnt.exe");
        assert_eq!(exe_name("/usr/bin/zoom"), "zoom");
        assert_eq!(exe_name(""), "");
    }

    #[test]
    fn presenting_starts_at_once_and_ends_after_a_pause() {
        let mut t = Tracker::default();
        assert_eq!(t.update(None, false), Step::Nothing);
        assert_eq!(
            t.update(Some(Why::Teams), false),
            Step::Start {
                why: Why::Teams,
                dnd_on: true
            }
        );
        assert!(t.presenting() && t.owns_dnd());
        // Still sharing; then a single reading without the bar is not the end.
        assert_eq!(t.update(Some(Why::Teams), true), Step::Nothing);
        assert_eq!(t.update(None, true), Step::Nothing);
        assert_eq!(t.update(Some(Why::Teams), true), Step::Nothing);
        assert_eq!(t.update(None, true), Step::Nothing);
        assert_eq!(t.update(None, true), Step::End { dnd_off: true });
        assert!(!t.presenting() && !t.owns_dnd());
        assert_eq!(t.update(None, false), Step::Nothing);
    }

    #[test]
    fn do_not_disturb_already_on_stays_on() {
        let mut t = Tracker::default();
        assert_eq!(
            t.update(Some(Why::Slideshow), true),
            Step::Start {
                why: Why::Slideshow,
                dnd_on: false
            }
        );
        assert!(!t.owns_dnd());
        t.update(None, true);
        assert_eq!(t.update(None, true), Step::End { dnd_off: false });
    }

    #[test]
    fn do_not_disturb_turned_off_by_the_user_is_theirs() {
        let mut t = Tracker::default();
        t.update(Some(Why::Zoom), false);
        // The user turned it off while sharing, then on again: not ASTRA's to undo.
        assert_eq!(t.update(Some(Why::Zoom), false), Step::Nothing);
        assert!(!t.owns_dnd());
        t.update(Some(Why::Zoom), true);
        t.update(None, true);
        assert_eq!(t.update(None, true), Step::End { dnd_off: false });
    }

    #[test]
    fn switched_off_mid_presentation_puts_things_back() {
        let mut t = Tracker::default();
        assert_eq!(t.stop(false), Step::Nothing);
        t.update(Some(Why::Browser), false);
        assert_eq!(t.stop(true), Step::End { dnd_off: true });
        assert_eq!(t.stop(true), Step::Nothing);
    }
}
