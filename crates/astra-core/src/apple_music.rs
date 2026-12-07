//! «Favorito en Apple Music» (Settings › iPhone › iCloud, off unless switched
//! on): a ♥ in the island's Music view while Apple Music for Windows plays,
//! pressing the app's own Favorite button.
//!
//! **What Windows allows.** The media session ASTRA reads (SMTC,
//! `GlobalSystemMediaTransportControlsSession`) has play, pause, skip, seek,
//! shuffle and repeat, and nothing for "like" or "favorite" (Microsoft
//! Learn, `GlobalSystemMediaTransportControlsSession` methods:
//! <https://learn.microsoft.com/uwp/api/windows.media.control.globalsystemmediatransportcontrolssession>).
//! Apple Music for Windows has no keyboard shortcut and no access key for
//! Favorite (Apple, "Keyboard shortcuts in Apple Music on Windows",
//! <https://support.apple.com/guide/music-windows/mus1019>: Ctrl+Space,
//! Ctrl+arrows, Alt then L·S/B/P/N/R/V/A/L/Q — none for it), no COM or
//! other API (iTunes's COM interface is not in it). What it has is "the
//! Favorite button in the playback controls at the top of the Music window"
//! (Apple, "Mark items as favorites in Apple Music on Windows",
//! <https://support.apple.com/guide/music-windows/musa407e11b8/windows>).
//!
//! **So ASTRA presses that button through UI Automation**, as screen readers
//! do: the app's windows (process `AppleMusic.exe`), the playback bar whose
//! AutomationId is `TransportBar` (with `LCD`, `TransportControl_PlayPauseStop`
//! inside: AMWin-RP reads the song from the same tree, GPL-3.0,
//! <https://github.com/PKBeam/AMWin-RP>, `AppleMusicClientScraper.cs`), and
//! in it the button this module picks ([`pick`]): by AutomationId, else by
//! its name in the app's language. It is pressed with its Toggle or Invoke
//! pattern, which needs neither the focus nor the window in front. The
//! button's AutomationId and names are not documented by Apple: if a version
//! names it otherwise, or the window is closed (only the tray icon), nothing
//! is found and the ♥ does not show (the UI falls back to nothing, never a
//! guess). The state (filled or not) comes from its Toggle state, else from
//! its name ("Unfavorite"…); unknown, the heart shows empty and only pops.
//!
//! Pure: which session is Apple Music's, and which element is the button.

use crate::actions::normalize;

/// Apple Music for Windows' package family (lower case), as the start of
/// its AppUserModelID (`AppleInc.AppleMusicWin_nzyj5cx40ttqa!App`).
const PACKAGE: &str = "appleinc.applemusicwin_";
/// Its executable, whose windows are searched.
pub const EXE: &str = "AppleMusic.exe";
/// The playback bar's AutomationId.
pub const TRANSPORT_BAR: &str = "TransportBar";

/// Whether a media session is Apple Music for Windows' (not iTunes, not the
/// web player in a browser).
pub fn is_apple_music(app_id: &str) -> bool {
    let id = app_id.trim().to_ascii_lowercase();
    id.starts_with(PACKAGE) || id == "applemusic.exe" || id.ends_with("\\applemusic.exe")
}

/// An element of the app's window, as UI Automation gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub automation_id: String,
    pub name: String,
    /// Its Toggle state, when it has the Toggle pattern (`On` → true).
    pub toggle: Option<bool>,
    /// It has the Invoke pattern.
    pub invoke: bool,
}

impl Element {
    /// It can be pressed.
    pub fn pressable(&self) -> bool {
        self.toggle.is_some() || self.invoke
    }
}

/// How the button is named, in the languages ASTRA speaks and a few more
/// (normalised): "Favorite", "Favorito", "Preferit", "Love"…
const STEMS: &[&str] = &["favorit", "favourit", "preferit", "me encanta", "love"];
/// A name that says the song is a favourite already (the button then takes
/// it away): "Unfavorite", "Remove from Favorites", «Quitar de favoritos»…
const ON_WORDS: &[&str] = &[
    "unfavorit",
    "unfavourit",
    "remove",
    "quitar",
    "eliminar",
    "treu",
    "elimina",
    "suprimir",
    "favorited",
    "favourited",
    "marcado como favorito",
    "es favorito",
    "unlove",
];
/// What carries a favourite's word but is not the button: the playlist, a
/// menu of the sidebar.
const NOT_IT: &[&str] = &[
    "songs",
    "canciones",
    "cancons",
    "playlist",
    "lista",
    "llista",
    "albums",
    "artists",
];

fn names_it(name: &str) -> bool {
    let n = normalize(name);
    STEMS.iter().any(|s| n.contains(s)) && !NOT_IT.iter().any(|w| n.contains(w))
}

/// The Favorite button among `elements` (the playback bar's, in tree
/// order), and whether the song is a favourite (`None`: it does not say).
/// An AutomationId that names it wins over a name; only pressable ones count.
pub fn pick(elements: &[Element]) -> Option<(usize, Option<bool>)> {
    let by_id = elements
        .iter()
        .position(|e| e.pressable() && names_it(&e.automation_id.replace(['_', '-'], " ")));
    let by_name = || elements.iter().position(|e| e.pressable() && names_it(&e.name));
    let i = by_id.or_else(by_name)?;
    Some((i, state_of(&elements[i])))
}

/// Whether the song is a favourite, as the button shows it.
pub fn state_of(e: &Element) -> Option<bool> {
    e.toggle.or_else(|| {
        // A name for the way back ("Unfavorite") says it is one; a name for
        // the action alone ("Favorite") says nothing: some apps keep it
        // whatever the state.
        let n = normalize(&e.name);
        ON_WORDS.iter().any(|w| n.contains(w)).then_some(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &str, name: &str, toggle: Option<bool>, invoke: bool) -> Element {
        Element {
            automation_id: id.into(),
            name: name.into(),
            toggle,
            invoke,
        }
    }

    #[test]
    fn apple_music_s_session_is_told_apart() {
        assert!(is_apple_music("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"));
        assert!(is_apple_music("appleinc.applemusicwin_nzyj5cx40ttqa!App"));
        assert!(is_apple_music(
            r"C:\Program Files\WindowsApps\AppleInc.AppleMusicWin_1.0\AppleMusic.exe"
        ));
        assert!(!is_apple_music("iTunes.exe"));
        assert!(!is_apple_music("Spotify.exe"));
        assert!(
            !is_apple_music("MSEdge"),
            "music.apple.com in a browser is the browser's session"
        );
        assert!(!is_apple_music(""));
    }

    /// The playback bar as UI Automation would list it (names in the app's
    /// language; ids as AMWin-RP reads them, the Favorite one a guess).
    fn bar(favorite: Element) -> Vec<Element> {
        vec![
            el("TransportControl_Shuffle", "Shuffle", Some(false), false),
            el("TransportControl_PlayPauseStop", "Pause", None, true),
            el("LCD", "", None, false),
            el("LCDScrubber", "", None, false),
            favorite,
            el("TransportControl_Repeat", "Repeat", Some(false), false),
        ]
    }

    #[test]
    fn the_favorite_button_is_found_by_its_id_or_its_name() {
        // A toggle button: its state is the toggle's.
        let b = bar(el("LCD_FavoriteButton", "Favorite", Some(true), false));
        assert_eq!(pick(&b), Some((4, Some(true))));
        // No telling id, the name in Spanish or Catalan.
        let b = bar(el("", "Favorito", Some(false), false));
        assert_eq!(pick(&b), Some((4, Some(false))));
        let b = bar(el("Button7", "Preferit", None, true));
        assert_eq!(pick(&b), Some((4, None)), "a plain button that only says what it does");
        // The name says it is one already.
        let b = bar(el("", "Unfavorite", None, true));
        assert_eq!(pick(&b), Some((4, Some(true))));
        let b = bar(el("", "Quitar de favoritos", None, true));
        assert_eq!(pick(&b), Some((4, Some(true))));
        // The id wins over an earlier element named so.
        let mut b = bar(el("FavoriteToggle", "", Some(false), false));
        b.insert(0, el("", "Favorite Songs", None, true));
        assert_eq!(pick(&b), Some((5, Some(false))), "the playlist is not the button");
    }

    #[test]
    fn nothing_found_is_none() {
        assert_eq!(pick(&bar(el("", "AirPlay", None, true))), None);
        // Named so but not pressable (a label).
        assert_eq!(pick(&bar(el("", "Favorite", None, false))), None);
        assert_eq!(pick(&[]), None);
    }
}
