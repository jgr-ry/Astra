//! The configuration domains ASTRA has today. Each one is its own file.

use serde::{Deserialize, Serialize};

use super::store::ConfigDomain;

/// `"auto"` follows Windows; anything else is a BCP 47 tag chosen by the user,
/// which then wins even if Windows changes language later.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "mode", content = "tag")]
pub enum LanguagePref {
    #[default]
    Auto,
    Manual(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayMode {
    #[default]
    Bubble,
    Notch,
    /// A pill floating just below the top edge, like a phone's island.
    Island,
}

impl DisplayMode {
    /// Rests in one place on its screen (the notch, the island) rather than
    /// following the pointer along the edge (the drop).
    pub fn is_fixed(self) -> bool {
        self != DisplayMode::Bubble
    }
}

/// Which screen the notch lives on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotchScreen {
    /// The main monitor, always (like a laptop's notch).
    #[default]
    Primary,
    /// Whichever monitor the pointer is on.
    Cursor,
    /// On each monitor chosen (`notch_monitors`): the drop where the pointer
    /// is, the resting notch drawn on the others.
    Chosen,
}

/// The Today page: the city for the weather and the calendars (ADR 0015).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TodayConfig {
    /// The city for the weather (none: no weather, nothing is asked).
    pub place: Option<crate::weather::Place>,
    pub fahrenheit: bool,
    /// The calendars added; each link is a secret (`calendar-<slot>`), never here.
    pub calendars: Vec<CalendarEntry>,
    /// A notice this many minutes before each event (0: none).
    pub remind_minutes: u32,
    /// Days left until something (holidays, a birthday, a launch).
    #[serde(default)]
    pub countdowns: Vec<Countdown>,
    /// The iCloud calendar (Settings › iPhone, and Today), over CalDAV.
    #[serde(default)]
    pub icloud: IcloudCalendars,
}

/// The iCloud calendar (`crate::icloud`): who it is connected as, where its
/// calendars are and which ones show. The app-specific password is a secret
/// (`icloud-password`, the system's credential store), never here, so never
/// in a backup either.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IcloudCalendars {
    /// Its events on Today. Off until the user connects it.
    pub on: bool,
    /// The Apple ID it is connected as (an e-mail); empty: not connected.
    pub account: String,
    /// The calendar home (`https://pNN-caldav.icloud.com/<id>/calendars/`).
    pub home: String,
    /// The calendars of events found there, each shown or not.
    pub calendars: Vec<IcloudCalendar>,
}

/// One iCloud calendar.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IcloudCalendar {
    pub url: String,
    pub name: String,
    /// `#rrggbb`, or empty.
    pub color: String,
    /// Shown on Today.
    pub on: bool,
}

impl IcloudCalendars {
    /// Connected, on, and with something to read.
    pub fn active(&self) -> bool {
        self.on && !self.account.is_empty() && self.calendars.iter().any(|c| c.on)
    }

    /// Only iCloud's own https URLs (the password goes nowhere else), a real
    /// Apple ID, names and colours in shape. A home that is not iCloud's
    /// disconnects it (connect again).
    pub fn sanitized(mut self) -> Self {
        match crate::icloud::apple_id(&self.account) {
            Some(a) if crate::icloud::allowed(&self.home) => self.account = a,
            _ => return Self::default(),
        }
        let mut seen = std::collections::HashSet::new();
        self.calendars
            .retain(|c| crate::icloud::allowed(&c.url) && c.url.starts_with(&self.home) && seen.insert(c.url.clone()));
        self.calendars.truncate(crate::icloud::MAX_CALENDARS);
        for c in &mut self.calendars {
            c.name = c.name.chars().filter(|ch| !ch.is_control()).take(60).collect();
            c.color = crate::icloud::color(&c.color).unwrap_or_default();
        }
        self
    }
}

/// Something to count the days to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Countdown {
    pub name: String,
    /// The day, "YYYY-MM-DD" (local).
    pub date: String,
    /// Every year on that day (a birthday), else once.
    #[serde(default)]
    pub yearly: bool,
}

impl Countdown {
    /// The day as (year, month, day), when it is a real one.
    pub fn ymd(&self) -> Option<(i32, u32, u32)> {
        let mut it = self.date.split('-');
        let y: i32 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        let d: u32 = it.next()?.parse().ok()?;
        if it.next().is_some() || !(1970..=2200).contains(&y) || !(1..=12).contains(&m) {
            return None;
        }
        let days = match m {
            2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        (1..=days).contains(&d).then_some((y, m, d))
    }

    /// Days from `today` to its day (0: today); a yearly one counts to its
    /// next time (29 February: the 28th in other years). None: already past.
    pub fn days_left(&self, today: chrono::NaiveDate) -> Option<i64> {
        use chrono::Datelike;
        let (y, m, d) = self.ymd()?;
        let on =
            |year: i32| chrono::NaiveDate::from_ymd_opt(year, m, d).or_else(|| chrono::NaiveDate::from_ymd_opt(year, m, d - 1));
        let day = if self.yearly {
            let this = on(today.year())?;
            if this >= today {
                this
            } else {
                on(today.year() + 1)?
            }
        } else {
            chrono::NaiveDate::from_ymd_opt(y, m, d)?
        };
        let left = (day - today).num_days();
        (left >= 0).then_some(left)
    }
}

impl TodayConfig {
    /// At most this many calendars.
    pub const MAX_CALENDARS: u8 = 3;
    pub const REMIND_MINUTES: [u32; 5] = [0, 5, 10, 15, 30];
    pub const MAX_COUNTDOWNS: usize = 8;

    pub fn sanitized(mut self) -> Self {
        self.calendars.retain(|c| (1..=Self::MAX_CALENDARS).contains(&c.slot));
        self.calendars.sort_by_key(|c| c.slot);
        self.calendars.dedup_by_key(|c| c.slot);
        for c in &mut self.calendars {
            c.name = c.name.chars().take(60).collect();
        }
        self.remind_minutes = self.remind_minutes.min(120);
        self.countdowns.retain(|c| c.ymd().is_some() && !c.name.trim().is_empty());
        self.countdowns.truncate(Self::MAX_COUNTDOWNS);
        for c in &mut self.countdowns {
            c.name = c.name.trim().chars().take(40).collect();
        }
        self.icloud = self.icloud.sanitized();
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEntry {
    /// 1–3: which secret holds its link.
    pub slot: u8,
    /// Its name (the feed's own, or "Calendario 2").
    pub name: String,
}

/// What a click on the closed drop or notch opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TapOpens {
    /// The music while something plays, else the first page.
    #[default]
    Media,
    /// The first page of the user's order, always.
    First,
}

/// When ASTRA saves battery (laptops only; ignored on a desktop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatterySaver {
    /// With Windows' energy saver on, or on battery below 20 %.
    #[default]
    Auto,
    /// Whenever the laptop runs on battery.
    OnBattery,
    /// Never.
    Off,
}

/// A page of the open panel the user can show, hide and put in order.
/// Permission requests, Claude's questions and notes from automations are not
/// here: they always come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelPage {
    Notifications,
    Agent,
    Media,
    Integrations,
    /// The smart home's tiles (Home Assistant).
    SmartHome,
    Clock,
    Timer,
    /// The quick note.
    Note,
    Sound,
    Files,
    System,
    Chat,
}

impl PanelPage {
    /// Every page, in the order they come by default.
    pub const ALL: [PanelPage; 12] = [
        PanelPage::Notifications,
        PanelPage::Agent,
        PanelPage::Media,
        PanelPage::Integrations,
        PanelPage::SmartHome,
        PanelPage::Clock,
        PanelPage::Timer,
        PanelPage::Note,
        PanelPage::Sound,
        PanelPage::Files,
        PanelPage::System,
        PanelPage::Chat,
    ];
}

/// What the closed notch can show (the most important one that has something
/// to show wins). An agent waiting for an answer always shows first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotchItem {
    /// Notes from automations and unread notifications.
    Notices,
    /// Coding agents working, done or failed.
    Agents,
    /// What is playing.
    Media,
    /// The time.
    Clock,
    /// The timer counting down.
    Timer,
    /// The next event, a few minutes before it starts.
    Event,
    /// The weather now (Today's place): a glyph and the temperature.
    Weather,
    /// The battery while it is being used or charged (laptops).
    Battery,
    /// A call: an app using the microphone or the camera, and for how long.
    Call,
    /// The next event from 15 minutes before it, then the time left in it.
    Meeting,
    /// The stopwatch while it runs.
    Stopwatch,
    /// A browser download going on (a partial file growing in Downloads).
    Download,
    /// The phone sending or receiving (LocalSend), with its progress.
    Phone,
    /// A Bluetooth device under 20 % battery (only those that report it).
    DeviceBattery,
    /// Steam downloading or updating a game, with its progress and speed.
    Steam,
    /// The days left until the nearest countdown.
    Countdown,
    /// The screen being recorded: a red dot and how long (a tap stops it).
    Recording,
    /// Live integrations: a workflow running, a deploy building, and their
    /// results; payments and bookings as they come.
    Integrations,
    /// A parcel arriving today, out for delivery, delivered or waiting to be
    /// picked up (from shops' and couriers' notifications).
    Packages,
    /// Something printing (the document and its pages), "Impreso" when it is
    /// through, or a printer that needs a hand (no paper, a jam, offline…).
    Printer,
    /// A build or test run going on («Compilando · cargo (astra) · 0:42»),
    /// and how it ended («✓ Listo en 1:12», «✗ 3 errores»).
    Builds,
    /// A local development server up (a green dot and «:5173»), or one that
    /// stopped by itself (red).
    Servers,
}

impl NotchItem {
    pub const ALL: [NotchItem; 22] = [
        NotchItem::Notices,
        NotchItem::Recording,
        NotchItem::Agents,
        NotchItem::Call,
        NotchItem::Timer,
        NotchItem::Stopwatch,
        NotchItem::Meeting,
        NotchItem::Event,
        NotchItem::Phone,
        NotchItem::Download,
        NotchItem::Packages,
        NotchItem::Steam,
        NotchItem::Printer,
        NotchItem::Builds,
        NotchItem::Servers,
        NotchItem::Integrations,
        NotchItem::Media,
        NotchItem::DeviceBattery,
        NotchItem::Weather,
        NotchItem::Battery,
        NotchItem::Countdown,
        NotchItem::Clock,
    ];

    /// Shown unless the user hides it. The items that always have something
    /// to show (the clock, the weather, the battery) would keep the resting
    /// notch busy: off until asked for.
    pub fn shown_by_default(self) -> bool {
        !matches!(
            self,
            NotchItem::Clock | NotchItem::Weather | NotchItem::Battery | NotchItem::Countdown
        )
    }
}

/// One entry of an ordered list the user can switch on and off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown<T> {
    pub id: T,
    pub visible: bool,
}

/// Each known id exactly once, in the stored order; ids added by a newer
/// version (or lost by hand) come back with their default visibility, right
/// after the one that comes before them by default (the end if none is there).
fn complete<T: Copy + PartialEq>(list: &mut Vec<Shown<T>>, all: &[T], default: impl Fn(T) -> bool) {
    let mut seen: Vec<T> = Vec::new();
    list.retain(|s| {
        let fresh = !seen.contains(&s.id);
        seen.push(s.id);
        fresh
    });
    for (k, &id) in all.iter().enumerate() {
        if list.iter().any(|s| s.id == id) {
            continue;
        }
        let after = all[..k].iter().rev().find_map(|p| list.iter().position(|s| s.id == *p));
        list.insert(
            after.map_or(list.len(), |i| i + 1),
            Shown {
                id,
                visible: default(id),
            },
        );
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralConfig {
    pub language: LanguagePref,
    pub display_mode: DisplayMode,
    /// Hide the Bubble while a full-screen app (game, video, presentation) is in front.
    pub hide_in_fullscreen: bool,
    /// Nothing opens by itself and agents ask in their own terminal.
    pub do_not_disturb: bool,
    /// Open the panel when a coding agent finishes or stops on an error.
    pub announce_agent_finished: bool,
    /// While a game or video plays full screen: nothing opens by itself and
    /// agents ask in their terminal (do not disturb, automatically).
    pub game_mode: bool,
    /// Short sounds for alerts (permission, finished, notifications).
    pub sounds: bool,
    /// 0–100.
    pub sound_volume: u8,
    /// An open panel with the pointer away closes after this many seconds.
    pub auto_close_secs: u32,
    pub notch_screen: NotchScreen,
    pub battery_saver: BatterySaver,
    /// Windows' Do not disturb / Focus also quiets ASTRA.
    pub follow_windows_quiet: bool,
    /// The panel's pages, in the user's order, each shown or hidden.
    #[serde(deserialize_with = "lenient::shown")]
    pub pages: Vec<Shown<PanelPage>>,
    /// What the closed notch may show, most important first.
    #[serde(deserialize_with = "lenient::shown")]
    pub notch_items: Vec<Shown<NotchItem>>,
    /// How many things the island shows at once (M-4): the first in the pill,
    /// the others in bubbles beside it.
    pub notch_max: u8,
    /// The most recently started thing goes in the middle (the rest beside
    /// it in the user's order) instead of the first in the user's order.
    /// What cannot wait (an agent asking, a call ringing) still goes first.
    pub notch_recent_first: bool,
    /// Space between the top of the screen and the drop, in px (drop mode only).
    pub drop_gap: u8,
    /// How far below the top edge a click still opens the closed drop, in px
    /// (drop mode). Lower down, clicks reach the window underneath — a
    /// maximised window's tabs and title bar (ADR 0008, ADR 0012).
    pub grab_depth: u8,
    /// Look for a newer ASTRA a little after start (only with a release server).
    pub check_updates: bool,
    /// And install it by itself: downloaded in the background, installed
    /// when the PC is quiet (nobody using it, nothing full screen, no call,
    /// no recording). Off: the island only says there is one.
    pub auto_update: bool,
    /// What makes no sound (`agentNeeds`, `chatReply`…); the rest sounds.
    pub muted_sounds: Vec<String>,
    /// What a click on the closed drop or notch opens.
    pub tap_opens: TapOpens,
    /// The Today page's city and calendars.
    pub today: TodayConfig,
    /// This PC's name for phones (LocalSend); empty: the PC's own name.
    pub phone_name: String,
    /// The island on the phone over HTTPS: an authority of ASTRA's that the
    /// phone trusts once, then `https://` only (plain HTTP serves just the
    /// page that explains it and the authority's certificate).
    pub remote_https: bool,
    /// «Bloquear al alejarte» (Settings › iPhone): ASTRA locks the PC when
    /// `lock_phone` goes out of range (`crate::proximity`). Off by default.
    pub lock_away: bool,
    /// The paired phone it follows: its Bluetooth address, 12 hexadecimal
    /// digits (`D0D2B0123456`); empty: none chosen yet.
    pub lock_phone: String,
    /// «Encender la pantalla al volver»: after ASTRA locked the PC for the
    /// phone, the screen comes on when it is back near (`crate::welcome`;
    /// never unlocks). Off by default.
    pub wake_back: bool,
    /// «Hola de nuevo»: after unlocking, a greeting in the island with how
    /// long the PC was locked and what arrived meanwhile. Off by default.
    pub welcome_back: bool,
    /// At least this many minutes locked for the greeting.
    pub welcome_min_minutes: u16,
    /// «Solo si se bloqueó al alejarte»: not after a lock of the user's own
    /// (Win+L, the lid). On by default.
    pub welcome_only_away: bool,
    /// The name it greets; empty: the Windows account's first name.
    pub welcome_name: String,
    /// AirPods ear detection (Settings › iPhone): taking the user's AirPods
    /// out of an ear pauses what plays; put back within a few minutes it
    /// plays on, if ASTRA paused it (`crate::airpods_ear`). Off by default.
    pub airpods_ear: bool,
    /// When taking them out pauses: one out (as the iPhone) or both.
    #[serde(deserialize_with = "lenient::pause_when")]
    pub airpods_ear_when: crate::airpods_ear::PauseWhen,
    /// «AirPods conectados»: a pill in the island with each bud's and the
    /// case's battery when the user's AirPods connect. Off by default.
    pub airpods_pill: bool,
    /// The AirPods' listening mode (noise cancellation, transparency…) from
    /// the Sound page and the palette, where a link to them can be opened
    /// (`crate::aap`; experimental). Off by default.
    pub airpods_noise: bool,
    /// «Cambiar solos al PC»: the user's AirPods put in an ear while
    /// connected here but the sound goes elsewhere, the sound moves to them
    /// (`crate::airpods_switch`). Off by default.
    pub airpods_switch: bool,
    /// Both out for `airpods_switch_minutes`, back to the previous output.
    pub airpods_switch_back: bool,
    /// How long out before going back (one of `airpods_switch::BACK_MINUTES`).
    #[serde(deserialize_with = "lenient::back_minutes")]
    pub airpods_switch_minutes: u8,
    /// «Aviso de volumen alto»: the week's estimated exposure through the
    /// AirPods against the WHO's limit (`crate::hearing`). Off by default.
    pub airpods_loud: bool,
    /// Warned, the volume is lowered to a safe level by itself.
    pub airpods_loud_lower: bool,
    /// «Olvidaste los AirPods»: the PC locked and the AirPods still heard
    /// next to it, said when the user is back (`crate::airpods_left`). Off
    /// by default.
    pub airpods_left: bool,
    /// The monitors the notch is on (`NotchScreen::Chosen`), by `monitor_key`.
    pub notch_monitors: Vec<String>,
    /// Quick alerts in the closed notch or island (M-6), each on its own switch.
    #[serde(deserialize_with = "lenient::quick")]
    pub quick: QuickAlerts,
    /// What a new screenshot does (Settings › Top): its thumbnail with
    /// actions, or only into Files (the quick alert or the panel, as before).
    #[serde(deserialize_with = "lenient::shot_after")]
    pub shot_after: ShotAfter,
    /// The user's own sounds (Settings › Sounds): event (`timerDone`…) → the
    /// file copied into ASTRA's `sounds` folder (`timerDone.mp3`).
    #[serde(deserialize_with = "lenient::custom_sounds")]
    pub custom_sounds: std::collections::BTreeMap<String, String>,
    /// Play the user's own sounds (off: ASTRA's own, the files kept).
    pub custom_sounds_on: bool,
    /// «Oye ASTRA» (on and off is in Features): how it listens and answers.
    #[serde(deserialize_with = "lenient::voice")]
    pub voice: VoiceSettings,
    /// The call page's buttons (Settings › Top): mute the app's microphone,
    /// hang up where the app has a shortcut for it, open the app.
    pub call_controls: bool,
    /// Screen recordings take the microphone too, mixed with the PC's sound
    /// (only while recording; Windows shows the microphone in use then).
    pub record_mic: bool,
    /// The microphone they take: Windows' endpoint id, or empty for the
    /// default one (which follows Windows' choice).
    pub record_mic_id: String,
    /// «Fotos del iPhone» (Settings › iPhone): new photos in iCloud for
    /// Windows' folder appear in Files, «Del iPhone». Off by default.
    pub iphone_photos: bool,
    /// The folder watched; empty: found by itself (`icloud::photo_folders`).
    pub iphone_photos_folder: String,
    /// A new one also opens the drop on it («Nueva foto del iPhone»). Off by default.
    pub iphone_photos_alert: bool,
    /// iPhone → PC through Shortcuts (Settings › iPhone): its Focus, «Abrir
    /// en el PC» and its battery, each off until switched on.
    #[serde(deserialize_with = "lenient::iphone")]
    pub iphone: IphoneSettings,
    /// «Fotos de los contactos» (Settings › iPhone › iCloud): the iCloud
    /// contacts (CardDAV, the iCloud account's credentials) kept on this PC
    /// as names, numbers and small photos, so calls and iPhone messages show
    /// who it is (`crate::contacts`). Off by default.
    pub contact_photos: bool,
    /// «Favorito en Apple Music»: a ♥ in Music while Apple Music for Windows
    /// plays, pressing the app's own Favorite button (`crate::apple_music`).
    /// Off by default.
    pub apple_music_favorite: bool,
    /// «Te quedaste en…» (`FeaturesConfig::watching`) also keeps YouTube
    /// videos (not series: their own switch, Settings › Panel). Off by default.
    pub watching_youtube: bool,
    /// «Avisos del PC en el iPhone» and «Buscar mi iPhone» (Settings ›
    /// iPhone): Web Push to the island on the phone (`crate::webpush`),
    /// each off until switched on.
    #[serde(deserialize_with = "lenient::phone_push")]
    pub phone_push: PhonePush,
    /// «Actividad en directo» on the island on the phone: while its page is
    /// open, what goes on on the PC (the timer, a download, an agent at
    /// work, a screen recording) at its top. Off by default.
    pub remote_live: bool,
    /// «Programación» (Settings › Agentes de código): the user's local
    /// development servers and builds on the island (`crate::dev`), each
    /// off until switched on.
    #[serde(deserialize_with = "lenient::dev")]
    pub dev: DevSettings,
    /// The Files page (Settings › Archivos): the tray and the user's folders.
    #[serde(deserialize_with = "lenient::files")]
    pub files: FilesSettings,
}

/// The Files page (ADR 0026). What lands in Downloads and among the
/// screenshots has its own switches in Features.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FilesSettings {
    /// «Bandeja»: files dropped on the island are kept at hand. On by
    /// default: it only holds what the user puts there.
    pub tray: bool,
    /// Dragged out to another app, they leave the tray.
    pub tray_empties: bool,
    /// A finished download opens the island on it (off: only listed).
    pub open_on_download: bool,
    /// More folders whose files are listed as recent, chosen by the user.
    pub folders: Vec<String>,
}

impl Default for FilesSettings {
    fn default() -> Self {
        Self {
            tray: true,
            tray_empties: false,
            open_on_download: true,
            folders: Vec::new(),
        }
    }
}

impl FilesSettings {
    pub const MAX_FOLDERS: usize = 12;

    /// Whole paths only, each once, not too many.
    pub fn sanitized(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.folders.retain(|f| {
            f.len() <= 1024
                && !f.chars().any(char::is_control)
                && std::path::Path::new(f).is_absolute()
                && seen.insert(crate::library::key(f))
        });
        self.folders.truncate(Self::MAX_FOLDERS);
        self
    }
}

/// «Para programar»: «Tus servidores» and «Compilaciones y tests».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DevSettings {
    /// Local development servers (vite, next, cargo «astra»…): a dot in the
    /// island, «Tu web está en localhost:5173», a crash said in red.
    pub servers: bool,
    /// Builds and tests seen starting, and `astra run`'s errors.
    pub builds: bool,
    /// Builds seen starting show once they have run this long (s): one of
    /// `dev::builds::MIN_SECS_CHOICES`.
    pub build_min_secs: u8,
}

impl Default for DevSettings {
    fn default() -> Self {
        Self {
            servers: false,
            builds: false,
            build_min_secs: crate::dev::builds::DEFAULT_MIN_SECS,
        }
    }
}

impl DevSettings {
    pub fn sanitized(mut self) -> Self {
        if !crate::dev::builds::MIN_SECS_CHOICES.contains(&self.build_min_secs) {
            self.build_min_secs = crate::dev::builds::DEFAULT_MIN_SECS;
        }
        self
    }
}

/// What the PC tells the iPhone by Web Push (`crate::webpush`): `on` sends
/// the ones ticked; `find` is «Buscar mi iPhone», on its own switch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PhonePush {
    pub on: bool,
    /// A code agent waits for a permission.
    pub agent: bool,
    /// The timer ended or a reminder's time came.
    pub timer: bool,
    /// A download finished.
    pub download: bool,
    /// A call missed on the PC.
    pub call: bool,
    /// The PC's battery is low.
    pub battery: bool,
    /// «Buscar mi iPhone» in the palette.
    pub find: bool,
}

impl Default for PhonePush {
    /// Off; once on, every kind is ticked until the user unticks it.
    fn default() -> Self {
        Self {
            on: false,
            agent: true,
            timer: true,
            download: true,
            call: true,
            battery: true,
            find: false,
        }
    }
}

impl PhonePush {
    /// Whether a kind may be sent now.
    pub fn wants(&self, kind: crate::webpush::Kind) -> bool {
        use crate::webpush::Kind;
        match kind {
            Kind::Find => self.find,
            Kind::Test => self.on || self.find,
            Kind::Agent => self.on && self.agent,
            Kind::Timer | Kind::Reminder => self.on && self.timer,
            Kind::Download => self.on && self.download,
            Kind::Call => self.on && self.call,
            Kind::Battery => self.on && self.battery,
        }
    }

    /// Any of it on (the page offers to subscribe).
    pub fn any(&self) -> bool {
        self.on || self.find
    }
}

/// iPhone → PC through Shortcuts (`crate::iphone`), on the Shortcuts
/// listener with its token. Each switch opens its own endpoint; off, it
/// answers as if it did not exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IphoneSettings {
    /// The iPhone's Focus → Do not disturb or one of ASTRA's modes.
    pub focus: bool,
    /// What each Focus does (by its name).
    pub focus_rules: Vec<crate::iphone::FocusRule>,
    /// «Abrir en el PC»: a link or text from the share sheet, in the island.
    pub open_on_pc: bool,
    /// The iPhone's battery, beside the PC's, and an alert when low.
    pub battery: bool,
    /// The low-battery alert under this percent (`iphone::LOW_RANGE`).
    pub low_battery: u8,
    /// «Oye Siri» and the Apple Watch control the PC (`/do`, `crate::siri`).
    pub siri: bool,
    /// Which of its actions may be asked for (the rest answer 403).
    pub siri_actions: Vec<crate::siri::SiriAction>,
    /// The clipboard both ways (`/clipboard`, `/clipboard/get`).
    pub clipboard: bool,
    /// The iPhone's Reminders in Today and the palette (`/reminders`).
    pub reminders: bool,
    /// Notes from the palette to the iPhone's Notes (`/notes/…`).
    pub notes: bool,
    /// «Mandar al PC»: photos, videos and files from the share sheet
    /// (`crate::upload`), into `upload_folder`.
    pub send_to_pc: bool,
    /// Where they land; empty: Downloads\ASTRA del iPhone.
    pub upload_folder: String,
    /// The largest file taken, in MB (`upload::MAX_MB_RANGE`).
    pub upload_max_mb: u32,
}

impl Default for IphoneSettings {
    fn default() -> Self {
        Self {
            focus: false,
            focus_rules: crate::iphone::default_rules(),
            open_on_pc: false,
            battery: false,
            low_battery: crate::iphone::LOW_DEFAULT,
            siri: false,
            siri_actions: crate::siri::default_enabled(),
            clipboard: false,
            reminders: false,
            notes: false,
            send_to_pc: false,
            upload_folder: String::new(),
            upload_max_mb: crate::upload::MAX_MB_DEFAULT,
        }
    }
}

impl IphoneSettings {
    /// Any of them on (the listener and its token are needed).
    pub fn any(&self) -> bool {
        self.focus
            || self.open_on_pc
            || self.battery
            || self.siri
            || self.clipboard
            || self.reminders
            || self.notes
            || self.send_to_pc
    }

    pub fn sanitized(mut self) -> Self {
        self.focus_rules = crate::iphone::sanitize_rules(self.focus_rules);
        self.low_battery = crate::iphone::sanitize_low(self.low_battery);
        self.siri_actions = crate::siri::sanitize_enabled(self.siri_actions);
        self.upload_max_mb = crate::upload::sanitize_max_mb(self.upload_max_mb);
        if self.upload_folder.len() > 1024 || self.upload_folder.chars().any(char::is_control) {
            self.upload_folder.clear();
        }
        self
    }
}

/// A custom sound's file as kept in ASTRA's `sounds` folder:
/// `<event>-<stamp>.<wav|mp3|ogg>` (a new pick, a new name: pages that
/// decoded the old one play the new one).
pub fn custom_sound_file_ok(event: &str, file: &str) -> bool {
    let Some(rest) = file.strip_prefix(event) else { return false };
    let rest = rest
        .strip_prefix('-')
        .map_or(rest, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
    SOUND_EVENTS.contains(&event) && rest.strip_prefix('.').is_some_and(|ext| ["wav", "mp3", "ogg"].contains(&ext))
}

/// «Oye ASTRA»'s options (Settings › Dictado y voz). The switch itself is
/// `FeaturesConfig::wake_word`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VoiceSettings {
    /// How readily what is heard is taken for "Oye ASTRA" (and how often the
    /// model may listen for it).
    pub sensitivity: crate::voice::Sensitivity,
    /// The AI's answer to a spoken question is read aloud (only then: never
    /// for one typed).
    pub speak: bool,
    /// The system voice to read with (its id); empty: a voice in ASTRA's
    /// language, chosen by the system.
    pub tts_voice: String,
    /// Not listening while the battery saver is on.
    pub pause_on_battery_saver: bool,
    /// Not listening while a full-screen app (a game, a video) is in front.
    pub pause_in_fullscreen: bool,
    /// What the offline commands do not cover goes to the AI (when the chat
    /// is on); off, it is "No te he entendido".
    pub ask_ai: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            sensitivity: crate::voice::Sensitivity::Normal,
            speak: true,
            tts_voice: String::new(),
            pause_on_battery_saver: true,
            pause_in_fullscreen: true,
            ask_ai: true,
        }
    }
}

/// What a new screenshot does (Win+Shift+S, Print Screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShotAfter {
    /// Its thumbnail for a few seconds, with Copy, Edit, Send to phone, Ask
    /// the AI and (only on the clipboard) Save.
    #[default]
    Actions,
    /// Only into Files: the quick alert's thumbnail flying there, or the
    /// panel opening on it (as before the actions existed).
    Files,
}

/// Quick alerts (M-6, Settings › Drop › "Avisos al momento"): a moment of a
/// second or two in the closed notch or island — the volume or the
/// microphone changed, a Bluetooth audio device came or went, the sound
/// moved to another output, Caps Lock or Num Lock was switched, Do not
/// disturb came on or went off, a screenshot went to Files, text was copied.
/// Each one has its own switch; all on (settings saved before a switch
/// existed get it on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickAlerts {
    /// The output volume or mute, and the microphone muted or unmuted.
    pub sound: bool,
    /// A Bluetooth audio device connected or disconnected.
    pub bluetooth: bool,
    /// A new screenshot: its thumbnail flies to Files (instead of the panel opening).
    pub screenshot: bool,
    /// "Copied" (only with the clipboard history on; never what was copied).
    pub copied: bool,
    /// Windows: ASTRA's volume alert *instead of* Windows' own pop-up — the
    /// three volume keys are taken before Windows sees them and ASTRA sets
    /// the volume itself (platform `volume_keys`). Off unless chosen; only
    /// with `sound` on (`takes_volume_keys`).
    pub replace_windows_osd: bool,
    /// Caps Lock or Num Lock switched on or off.
    pub lock_keys: bool,
    /// Do not disturb came on or went off (ASTRA's own, or Windows' when
    /// ASTRA follows it).
    pub dnd: bool,
    /// The sound moved to another output ("Now playing through: AirPods").
    pub output_device: bool,
    /// The internet went (for a few seconds at least) or came back.
    pub network: bool,
    /// A VPN came up or went down.
    pub vpn: bool,
    // The rest of the island's alerts, each also behind its own feature
    // (Settings › Arriba › «Más avisos de la isla»): both must be on.
    /// The iPhone's Focus changed (Settings › iPhone › Atajos).
    pub iphone_focus: bool,
    /// The iPhone's battery low or charged.
    pub iphone_battery: bool,
    /// «Oye Siri» / the Apple Watch asked ASTRA for something: what was done.
    pub siri: bool,
    /// «Copiado del iPhone».
    pub iphone_clipboard: bool,
    /// A note or a reminder sent from the iPhone.
    pub iphone_note: bool,
    /// The AirPods' pill when they connect (model and batteries).
    pub airpods: bool,
    /// «Sonido en tus AirPods» (with «Deshacer»).
    pub airpods_route: bool,
    /// The AirPods' volume loud for a while.
    pub airpods_loud: bool,
    /// «Olvidaste los AirPods».
    pub airpods_left: bool,
    /// «Hola de nuevo» on coming back.
    pub welcome: bool,
    /// «Te quedaste en T2E5 · 31:20».
    pub watching: bool,
    /// «Tu web está en localhost:5173».
    pub dev_server: bool,
    /// A dev server stopped by itself.
    pub dev_server_down: bool,
    /// A build or test run ended (✓ / ✗).
    pub build: bool,
    /// A mode switched (Juego, Trabajo, Noche…): shown by the page.
    pub mode: bool,
    /// An achievement earned: shown by the page.
    pub achievement: bool,
}

impl Default for QuickAlerts {
    fn default() -> Self {
        Self {
            sound: true,
            bluetooth: true,
            screenshot: true,
            copied: true,
            replace_windows_osd: false,
            lock_keys: true,
            dnd: true,
            output_device: true,
            network: true,
            vpn: true,
            iphone_focus: true,
            iphone_battery: true,
            siri: true,
            iphone_clipboard: true,
            iphone_note: true,
            airpods: true,
            airpods_route: true,
            airpods_loud: true,
            airpods_left: true,
            welcome: true,
            watching: true,
            dev_server: true,
            dev_server_down: true,
            build: true,
            mode: true,
            achievement: true,
        }
    }
}

impl QuickAlerts {
    /// Something needs listening to the sound devices.
    pub fn wants_audio(self) -> bool {
        self.sound || self.bluetooth || self.output_device
    }

    /// The volume keys are ASTRA's (no Windows pop-up): chosen, and the
    /// volume alert that replaces the pop-up is on. The display mode (notch
    /// or island only) is the app's to add.
    pub fn takes_volume_keys(self) -> bool {
        self.sound && self.replace_windows_osd
    }
}

/// What can make a sound (Settings › Alerts and quiet), each muted on its own.
pub const SOUND_EVENTS: &[&str] = &[
    "agentNeeds",
    "agentFinished",
    "agentError",
    "notification",
    "notice",
    "integration",
    "chatReply",
    "chatAsk",
    "chatAction",
    "chatFiles",
    "timerDone",
    "fileArrived",
    "eventSoon",
    "reminder",
    "phoneOffer",
];

impl GeneralConfig {
    pub const AUTO_CLOSE_RANGE: std::ops::RangeInclusive<u32> = 3..=60;
    pub const MAX_DROP_GAP: u8 = 8;
    /// Fine, normal and wide (Settings › Drop); a hand-edited value is kept in this range.
    pub const GRAB_DEPTHS: [u8; 3] = [6, 14, 22];
    pub const GRAB_RANGE: std::ops::RangeInclusive<u8> = 4..=24;
    pub const MAX_NOTCH_MONITORS: usize = 8;
    /// How many things the island may show at once.
    pub const NOTCH_MAX_RANGE: std::ops::RangeInclusive<u8> = 1..=3;

    /// Out-of-range values (a hand-edited file) brought back in range, and the
    /// page lists completed (every page and notch item exactly once).
    pub fn sanitized(mut self) -> Self {
        self.sound_volume = self.sound_volume.min(100);
        self.auto_close_secs = self
            .auto_close_secs
            .clamp(*Self::AUTO_CLOSE_RANGE.start(), *Self::AUTO_CLOSE_RANGE.end());
        self.drop_gap = self.drop_gap.min(Self::MAX_DROP_GAP);
        self.grab_depth = self.grab_depth.clamp(*Self::GRAB_RANGE.start(), *Self::GRAB_RANGE.end());
        self.notch_max = self
            .notch_max
            .clamp(*Self::NOTCH_MAX_RANGE.start(), *Self::NOTCH_MAX_RANGE.end());
        self.muted_sounds.retain(|m| SOUND_EVENTS.contains(&m.as_str()));
        self.muted_sounds.sort();
        self.muted_sounds.dedup();
        self.custom_sounds.retain(|e, f| custom_sound_file_ok(e, f));
        complete(&mut self.pages, &PanelPage::ALL, |_| true);
        complete(&mut self.notch_items, &NotchItem::ALL, NotchItem::shown_by_default);
        self.today = self.today.sanitized();
        let mut screens = std::collections::HashSet::new();
        self.notch_monitors
            .retain(|m| !m.is_empty() && m.len() <= 512 && screens.insert(m.clone()));
        self.notch_monitors.truncate(Self::MAX_NOTCH_MONITORS);
        self.phone_name = self
            .phone_name
            .chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect::<String>()
            .trim()
            .to_string();
        self.lock_phone = crate::proximity::parse_address(&self.lock_phone)
            .map(crate::proximity::format_address)
            .unwrap_or_default();
        let minutes = &crate::welcome::MIN_MINUTES_RANGE;
        self.welcome_min_minutes = self.welcome_min_minutes.clamp(*minutes.start(), *minutes.end());
        self.welcome_name = self
            .welcome_name
            .chars()
            .filter(|c| !c.is_control())
            .take(crate::welcome::MAX_NAME)
            .collect::<String>()
            .trim()
            .to_string();
        // An endpoint id is a few dozen characters, all printable.
        if self.record_mic_id.len() > 512 || self.record_mic_id.chars().any(char::is_control) {
            self.record_mic_id.clear();
        }
        if self.iphone_photos_folder.len() > 1024 || self.iphone_photos_folder.chars().any(char::is_control) {
            self.iphone_photos_folder.clear();
        }
        self.iphone = self.iphone.sanitized();
        self.dev = self.dev.sanitized();
        self.files = self.files.sanitized();
        self
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: LanguagePref::Auto,
            display_mode: DisplayMode::Bubble,
            hide_in_fullscreen: true,
            do_not_disturb: false,
            announce_agent_finished: true,
            game_mode: true,
            sounds: true,
            sound_volume: 40,
            auto_close_secs: 5,
            notch_screen: NotchScreen::Primary,
            battery_saver: BatterySaver::Auto,
            follow_windows_quiet: true,
            pages: PanelPage::ALL.iter().map(|&id| Shown { id, visible: true }).collect(),
            notch_items: NotchItem::ALL
                .iter()
                .map(|&id| Shown {
                    id,
                    visible: id.shown_by_default(),
                })
                .collect(),
            notch_max: 2,
            notch_recent_first: true,
            drop_gap: 3,
            grab_depth: 14,
            check_updates: true,
            auto_update: true,
            muted_sounds: Vec::new(),
            tap_opens: TapOpens::Media,
            today: TodayConfig {
                remind_minutes: 10,
                ..TodayConfig::default()
            },
            phone_name: String::new(),
            remote_https: false,
            lock_away: false,
            lock_phone: String::new(),
            wake_back: false,
            welcome_back: false,
            welcome_min_minutes: crate::welcome::DEFAULT_MIN_MINUTES,
            welcome_only_away: true,
            welcome_name: String::new(),
            airpods_ear: false,
            airpods_ear_when: crate::airpods_ear::PauseWhen::OneOut,
            airpods_pill: false,
            airpods_noise: false,
            airpods_switch: false,
            airpods_switch_back: false,
            airpods_switch_minutes: crate::airpods_switch::BACK_DEFAULT_MINUTES,
            airpods_loud: false,
            airpods_loud_lower: false,
            airpods_left: false,
            notch_monitors: Vec::new(),
            quick: QuickAlerts::default(),
            shot_after: ShotAfter::Actions,
            custom_sounds: std::collections::BTreeMap::new(),
            custom_sounds_on: true,
            voice: VoiceSettings::default(),
            call_controls: true,
            record_mic: true,
            record_mic_id: String::new(),
            iphone_photos: false,
            iphone_photos_folder: String::new(),
            iphone_photos_alert: false,
            iphone: IphoneSettings::default(),
            phone_push: PhonePush::default(),
            remote_live: false,
            contact_photos: false,
            apple_music_favorite: false,
            dev: DevSettings::default(),
            files: FilesSettings::default(),
            watching_youtube: false,
        }
    }
}

impl ConfigDomain for GeneralConfig {
    const FILE: &'static str = "general.json";
    const VERSION: u32 = 1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Follow Windows (light or dark apps).
    #[default]
    System,
    Dark,
    Light,
}

/// The drop's (and the island's) own colour: black, or white for light wallpapers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DropTone {
    #[default]
    Dark,
    Light,
    /// Follows ASTRA's theme (light theme → light drop).
    System,
}

/// Where the accent colour comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccentSource {
    /// Windows' accent colour (Settings → Personalisation → Colours).
    #[default]
    Windows,
    /// ASTRA's own blue.
    Astra,
    /// The wallpaper's own colour, tamed (astra-core `wallpaper`): read again
    /// whenever the wallpaper changes. Windows' accent while there is none
    /// (a grey wallpaper, Linux).
    Wallpaper,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceConfig {
    pub theme: Theme,
    pub drop_tone: DropTone,
    pub accent: AccentSource,
    /// «Liquid Glass»: the island, the drop, the panel and Settings as tinted
    /// glass with a lit rim instead of solid. Off: the classic solid look.
    /// Accessibility › Reduce transparency turns it back to solid.
    pub glass: bool,
}

/// How big the text is, in ASTRA's windows and the open panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextSize {
    /// Windows' own text size (Settings → Accessibility → Text size).
    #[default]
    System,
    Normal,
    Large,
    Larger,
    Largest,
}

impl TextSize {
    /// The scale this size means (`System`: the system's, within bounds).
    pub fn scale(self, system: f64) -> f64 {
        match self {
            TextSize::System => system.clamp(1.0, 1.5),
            TextSize::Normal => 1.0,
            TextSize::Large => 1.15,
            TextSize::Larger => 1.3,
            TextSize::Largest => 1.5,
        }
    }
}

/// Accessibility (Settings › Accessibility). Each of contrast and
/// transparency has an own switch and a "follow Windows" one: the system's
/// setting counts whenever the own one is off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccessibilityConfig {
    pub text_size: TextSize,
    /// Stronger text and borders, less see-through.
    pub increase_contrast: bool,
    /// Windows' high-contrast theme turns `increase_contrast` on.
    pub follow_system_contrast: bool,
    /// Opaque surfaces: no Mica, no glass.
    pub reduce_transparency: bool,
    /// Windows' "Transparency effects" off turns `reduce_transparency` on.
    pub follow_system_transparency: bool,
}

impl Default for AccessibilityConfig {
    fn default() -> Self {
        Self {
            text_size: TextSize::System,
            increase_contrast: false,
            follow_system_contrast: true,
            reduce_transparency: false,
            follow_system_transparency: true,
        }
    }
}

impl AccessibilityConfig {
    /// What applies now, given what the system says.
    pub fn effective(&self, system_high_contrast: bool, system_transparency: bool) -> (bool, bool) {
        let contrast = self.increase_contrast || (self.follow_system_contrast && system_high_contrast);
        let opaque = self.reduce_transparency || (self.follow_system_transparency && !system_transparency);
        (contrast, opaque)
    }
}

impl ConfigDomain for AccessibilityConfig {
    const FILE: &'static str = "accessibility.json";
    const VERSION: u32 = 1;
}

impl ConfigDomain for AppearanceConfig {
    const FILE: &'static str = "appearance.json";
    const VERSION: u32 = 1;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionPreset {
    #[default]
    Full,
    Balanced,
    Minimal,
    Reduced,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MotionConfig {
    pub preset: MotionPreset,
    /// Use reduced motion whenever Windows' "Animation effects" is off.
    pub follow_system: bool,
}

impl Default for MotionConfig {
    fn default() -> Self {
        Self {
            preset: MotionPreset::Full,
            follow_system: true,
        }
    }
}

impl ConfigDomain for MotionConfig {
    const FILE: &'static str = "motion.json";
    const VERSION: u32 = 1;
}

/// One AI the chat can use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiProviderSetting {
    pub id: crate::ai_providers::AiProvider,
    pub enabled: bool,
    /// The model to ask (Claude's is `AiConfig::model`).
    pub model: String,
    /// Local servers only: where it listens.
    pub url: String,
}

impl Default for AiProviderSetting {
    fn default() -> Self {
        Self::new(crate::ai_providers::AiProvider::Anthropic)
    }
}

impl AiProviderSetting {
    pub fn new(id: crate::ai_providers::AiProvider) -> Self {
        Self {
            id,
            enabled: id == crate::ai_providers::AiProvider::Anthropic,
            model: String::new(),
            url: id.default_url().to_string(),
        }
    }
}

/// The AI assistant in the drop. API keys are not here: they live in Windows
/// Credential Manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiConfig {
    /// Claude's model.
    pub model: String,
    /// Let Claude search the web when it needs to.
    pub web_search: bool,
    /// The AI the chat asks first.
    #[serde(deserialize_with = "lenient::provider")]
    pub active: crate::ai_providers::AiProvider,
    /// Every AI, in the order the chat falls back through them.
    #[serde(deserialize_with = "lenient::providers")]
    pub providers: Vec<AiProviderSetting>,
    /// Out of tokens, credit or reach: ask the next one that is set up.
    pub fallback: bool,
    /// Minutes without a question or an answer after which the conversation
    /// is forgotten; 0 keeps it until the user ends it.
    pub keep_chat_minutes: u32,
    /// What the AI may do on the computer, and whether it asks first (ADR 0014).
    pub actions: crate::actions::ActionsConfig,
}

/// The longest a chat may be kept without use (a week).
pub const MAX_KEEP_CHAT_MINUTES: u32 = 7 * 24 * 60;

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            model: crate::ai::MODELS[0].0.to_string(),
            web_search: true,
            active: crate::ai_providers::AiProvider::Anthropic,
            providers: crate::ai_providers::AiProvider::ALL
                .into_iter()
                .map(AiProviderSetting::new)
                .collect(),
            fallback: true,
            keep_chat_minutes: 30,
            actions: crate::actions::ActionsConfig::default(),
        }
    }
}

/// AIs this version does not know (written by a newer ASTRA, or edited by
/// hand) are skipped instead of making the whole file unreadable.
mod lenient {
    use serde::{Deserialize, Deserializer};
    use serde_json::Value;

    use super::AiProviderSetting;
    use crate::ai_providers::AiProvider;

    pub fn provider<'de, D: Deserializer<'de>>(d: D) -> Result<AiProvider, D::Error> {
        Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or(AiProvider::Anthropic))
    }

    pub fn providers<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<AiProviderSetting>, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Array(items) => items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
            _ => Vec::new(),
        })
    }

    /// The custom sounds: what is not an object of names (a hand-edited
    /// file) is none; `sanitized` then keeps only well-formed entries.
    pub fn custom_sounds<'de, D: Deserializer<'de>>(d: D) -> Result<std::collections::BTreeMap<String, String>, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Object(map) => map
                .into_iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
                .collect(),
            _ => std::collections::BTreeMap::new(),
        })
    }

    /// iPhone → PC: what is not an object is the defaults; a field that is
    /// not readable keeps its default; a Focus rule that is not readable (an
    /// action a newer version added) is left out.
    /// Web Push to the iPhone: what is not an object is the defaults; a
    /// field that is not a boolean keeps its default.
    pub fn phone_push<'de, D: Deserializer<'de>>(d: D) -> Result<super::PhonePush, D::Error> {
        let mut v = super::PhonePush::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            let flag = |k: &str, dflt: bool| map.get(k).and_then(Value::as_bool).unwrap_or(dflt);
            v.on = flag("on", v.on);
            v.agent = flag("agent", v.agent);
            v.timer = flag("timer", v.timer);
            v.download = flag("download", v.download);
            v.call = flag("call", v.call);
            v.battery = flag("battery", v.battery);
            v.find = flag("find", v.find);
        }
        Ok(v)
    }

    /// Files: what is not an object is the defaults; a field that is not
    /// readable keeps its default; a folder that is not text is left out.
    pub fn files<'de, D: Deserializer<'de>>(d: D) -> Result<super::FilesSettings, D::Error> {
        let mut v = super::FilesSettings::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            let flag = |k: &str, dflt: bool| map.get(k).and_then(Value::as_bool).unwrap_or(dflt);
            v.tray = flag("tray", v.tray);
            v.tray_empties = flag("trayEmpties", v.tray_empties);
            v.open_on_download = flag("openOnDownload", v.open_on_download);
            if let Some(Value::Array(list)) = map.get("folders") {
                v.folders = list.iter().filter_map(|f| f.as_str().map(str::to_string)).collect();
            }
        }
        Ok(v.sanitized())
    }

    pub fn dev<'de, D: Deserializer<'de>>(d: D) -> Result<super::DevSettings, D::Error> {
        let mut v = super::DevSettings::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            v.servers = map.get("servers").and_then(Value::as_bool).unwrap_or(v.servers);
            v.builds = map.get("builds").and_then(Value::as_bool).unwrap_or(v.builds);
            if let Some(n) = map.get("buildMinSecs").and_then(Value::as_u64) {
                v.build_min_secs = n.min(255) as u8;
            }
        }
        Ok(v.sanitized())
    }

    pub fn iphone<'de, D: Deserializer<'de>>(d: D) -> Result<super::IphoneSettings, D::Error> {
        let mut v = super::IphoneSettings::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            let flag = |k: &str, dflt: bool| map.get(k).and_then(Value::as_bool).unwrap_or(dflt);
            v.focus = flag("focus", v.focus);
            v.open_on_pc = flag("openOnPc", v.open_on_pc);
            v.battery = flag("battery", v.battery);
            v.siri = flag("siri", v.siri);
            v.clipboard = flag("clipboard", v.clipboard);
            v.reminders = flag("reminders", v.reminders);
            v.notes = flag("notes", v.notes);
            // An action a newer version added is left out (not the whole list).
            if let Some(Value::Array(items)) = map.get("siriActions") {
                v.siri_actions = items.iter().filter_map(|i| serde_json::from_value(i.clone()).ok()).collect();
            }
            v.send_to_pc = flag("sendToPc", v.send_to_pc);
            if let Some(n) = map.get("lowBattery").and_then(Value::as_u64) {
                v.low_battery = n.min(100) as u8;
            }
            if let Some(f) = map.get("uploadFolder").and_then(Value::as_str) {
                v.upload_folder = f.to_string();
            }
            if let Some(n) = map.get("uploadMaxMb").and_then(Value::as_u64) {
                v.upload_max_mb = n.min(u32::MAX as u64) as u32;
            }
            if let Some(Value::Array(items)) = map.get("focusRules") {
                v.focus_rules = items.iter().filter_map(|i| serde_json::from_value(i.clone()).ok()).collect();
            }
        }
        Ok(v)
    }

    /// Minutes before the sound goes back off the AirPods: one of the
    /// choices, anything else the default.
    pub fn back_minutes<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
        let n = Value::deserialize(d)?.as_u64().map_or(0, |n| n.min(255) as u8);
        Ok(crate::airpods_switch::back_minutes(n))
    }

    /// When AirPods out of the ears pause: anything unknown is the default.
    pub fn pause_when<'de, D: Deserializer<'de>>(d: D) -> Result<crate::airpods_ear::PauseWhen, D::Error> {
        Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
    }

    /// What a screenshot does: anything unknown (a newer version's choice, a
    /// hand-edited file) is the default.
    pub fn shot_after<'de, D: Deserializer<'de>>(d: D) -> Result<super::ShotAfter, D::Error> {
        Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
    }

    /// The voice's options: what is not an object is the defaults; a field
    /// that is not readable keeps its default.
    pub fn voice<'de, D: Deserializer<'de>>(d: D) -> Result<super::VoiceSettings, D::Error> {
        let mut v = super::VoiceSettings::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            let get = |k: &str| map.get(k).cloned();
            if let Some(s) = get("sensitivity").and_then(|x| serde_json::from_value(x).ok()) {
                v.sensitivity = s;
            }
            v.speak = get("speak").and_then(|x| x.as_bool()).unwrap_or(v.speak);
            if let Some(s) = get("ttsVoice").and_then(|x| x.as_str().map(|s| s.chars().take(200).collect())) {
                v.tts_voice = s;
            }
            v.pause_on_battery_saver = get("pauseOnBatterySaver")
                .and_then(|x| x.as_bool())
                .unwrap_or(v.pause_on_battery_saver);
            v.pause_in_fullscreen = get("pauseInFullscreen")
                .and_then(|x| x.as_bool())
                .unwrap_or(v.pause_in_fullscreen);
            v.ask_ai = get("askAi").and_then(|x| x.as_bool()).unwrap_or(v.ask_ai);
        }
        Ok(v)
    }

    /// The quick alerts: what is not an object (a hand-edited file) is all on;
    /// a field that is not a switch keeps its default.
    pub fn quick<'de, D: Deserializer<'de>>(d: D) -> Result<super::QuickAlerts, D::Error> {
        let mut q = super::QuickAlerts::default();
        if let Value::Object(map) = Value::deserialize(d)? {
            let get = |k: &str, def: bool| map.get(k).and_then(Value::as_bool).unwrap_or(def);
            q.sound = get("sound", q.sound);
            q.bluetooth = get("bluetooth", q.bluetooth);
            q.screenshot = get("screenshot", q.screenshot);
            q.copied = get("copied", q.copied);
            q.replace_windows_osd = get("replaceWindowsOsd", q.replace_windows_osd);
            q.lock_keys = get("lockKeys", q.lock_keys);
            q.dnd = get("dnd", q.dnd);
            q.output_device = get("outputDevice", q.output_device);
            q.network = get("network", q.network);
            q.vpn = get("vpn", q.vpn);
            q.iphone_focus = get("iphoneFocus", q.iphone_focus);
            q.iphone_battery = get("iphoneBattery", q.iphone_battery);
            q.siri = get("siri", q.siri);
            q.iphone_clipboard = get("iphoneClipboard", q.iphone_clipboard);
            q.iphone_note = get("iphoneNote", q.iphone_note);
            q.airpods = get("airpods", q.airpods);
            q.airpods_route = get("airpodsRoute", q.airpods_route);
            q.airpods_loud = get("airpodsLoud", q.airpods_loud);
            q.airpods_left = get("airpodsLeft", q.airpods_left);
            q.welcome = get("welcome", q.welcome);
            q.watching = get("watching", q.watching);
            q.dev_server = get("devServer", q.dev_server);
            q.dev_server_down = get("devServerDown", q.dev_server_down);
            q.build = get("build", q.build);
            q.mode = get("mode", q.mode);
            q.achievement = get("achievement", q.achievement);
        }
        Ok(q)
    }

    /// A shown/hidden list: entries this version does not know are skipped.
    pub fn shown<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Vec<super::Shown<T>>, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Array(items) => items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
            _ => Vec::new(),
        })
    }
}

impl AiConfig {
    /// Every provider exactly once (new ones appended), addresses checked,
    /// models trimmed, and the active one switched on.
    pub fn sanitized(mut self) -> Self {
        use crate::ai_providers::{valid_url, AiProvider};
        let mut seen = Vec::new();
        self.providers.retain(|p| {
            let fresh = !seen.contains(&p.id);
            seen.push(p.id);
            fresh
        });
        for id in AiProvider::ALL {
            if !self.providers.iter().any(|p| p.id == id) {
                self.providers.push(AiProviderSetting::new(id));
            }
        }
        for p in &mut self.providers {
            p.model = p.model.trim().chars().take(120).collect();
            if !p.id.local() {
                p.url.clear();
            } else if !valid_url(p.url.trim()) {
                p.url = p.id.default_url().to_string();
            } else {
                // People paste the address with its "/v1" (LM Studio shows it
                // that way); the Chat Completions base adds it.
                let url = p.url.trim().trim_end_matches('/');
                p.url = url.strip_suffix("/v1").unwrap_or(url).trim_end_matches('/').to_string();
            }
        }
        if let Some(a) = self.providers.iter_mut().find(|p| p.id == self.active) {
            a.enabled = true;
        }
        // Claude's model must be one ASTRA lists (a retired one, a hand edit):
        // otherwise every later change to the AI settings is refused.
        if !crate::ai::MODELS.iter().any(|(m, _)| *m == self.model) {
            self.model = crate::ai::MODELS[0].0.to_string();
        }
        self.keep_chat_minutes = self.keep_chat_minutes.min(MAX_KEEP_CHAT_MINUTES);
        self
    }

    /// Who to ask, in order: the active AI, then (with fallback on) every
    /// other one switched on, in the user's order.
    pub fn order(&self) -> Vec<AiProviderSetting> {
        let mut out: Vec<AiProviderSetting> = self.providers.iter().filter(|p| p.id == self.active).cloned().collect();
        if self.fallback || out.is_empty() {
            out.extend(self.providers.iter().filter(|p| p.enabled && p.id != self.active).cloned());
        }
        out
    }

    /// The order the chat asks in: the chosen AI first (even without its key,
    /// so the answer says what is missing), then — with fallback on — the
    /// others switched on that can answer at all: local ones, and cloud ones
    /// with a key. One without its key would only replace a useful error
    /// ("choose a model") with "no key".
    pub fn fallback_order(&self, has_key: impl Fn(crate::ai_providers::AiProvider) -> bool) -> Vec<AiProviderSetting> {
        self.order()
            .into_iter()
            .enumerate()
            .filter(|(i, p)| *i == 0 || p.id.key_name().is_none() || has_key(p.id))
            .map(|(_, p)| p)
            .collect()
    }

    /// The model a provider is asked with.
    pub fn model_for(&self, p: &AiProviderSetting) -> String {
        if p.id == crate::ai_providers::AiProvider::Anthropic {
            self.model.clone()
        } else {
            p.model.clone()
        }
    }
}

impl ConfigDomain for AiConfig {
    const FILE: &'static str = "ai.json";
    const VERSION: u32 = 1;
}

/// Which integrations are switched on. Their keys live in Credential Manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IntegrationsConfig {
    /// Provider ids (`stripe`, `github`…).
    pub enabled: Vec<String>,
    /// Open the panel when something happens (a payment, a deploy…).
    pub announce: bool,
    /// Live on the island (GitHub Actions, Vercel, Stripe, Cal.com).
    pub live: LiveConfig,
    /// The smart home (Home Assistant): the address and what the island shows.
    pub home: HomeConfig,
}

/// Settings › Casa: a Home Assistant instance. Its access token lives in the
/// system's credential store (`smart_home::TOKEN_SECRET`), never here.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HomeConfig {
    /// The address as checked (`HomeUrl::base`), or empty: not set up.
    pub url: String,
    /// The tiles on the island's Casa page, in order (at most 8).
    pub entities: Vec<String>,
    /// The sensors that alert on the island (a door opened, the doorbell).
    pub alerts: Vec<String>,
}

impl HomeConfig {
    /// A hand-edited file brought back in line: a valid address or none,
    /// valid entity ids, once each, within the limits.
    pub fn sanitized(mut self) -> Self {
        use crate::smart_home::{clean_ids, HomeUrl, MAX_ALERTS, MAX_ENTITIES};
        self.url = HomeUrl::parse(&self.url).map(|u| u.base()).unwrap_or_default();
        self.entities = clean_ids(&self.entities, MAX_ENTITIES);
        self.alerts = clean_ids(&self.alerts, MAX_ALERTS);
        self
    }
}

impl Default for IntegrationsConfig {
    fn default() -> Self {
        Self {
            enabled: Vec::new(),
            announce: true,
            live: LiveConfig::default(),
            home: HomeConfig::default(),
        }
    }
}

/// "Integraciones en vivo": what the island shows of each signed-in
/// platform, each with its own switch (all off until the user signs in and
/// turns one on). Tokens live in the system's credential store, not here.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveConfig {
    /// GitHub Actions runs of the followed repositories and workflows.
    pub ci: bool,
    /// Vercel deploys building, ready or failed.
    pub deploy: bool,
    /// Stripe payments, refunds, disputes and subscriptions.
    pub stripe: bool,
    /// Cal.com bookings, cancellations and reschedules.
    pub cal: bool,
    /// What GitHub Actions follows: "owner/repo" (every workflow) or
    /// "owner/repo:Workflow name".
    pub follow: Vec<String>,
    /// Client IDs typed in Settings › Avanzado (provider id → ID); they win
    /// over the built-in ones (`live::oauth::*_CLIENT_ID`).
    pub client_ids: std::collections::BTreeMap<String, String>,
    /// Who is signed in, to show it (provider id → login or name).
    pub accounts: std::collections::BTreeMap<String, String>,
}

impl LiveConfig {
    pub const MAX_FOLLOW: usize = 30;
}

impl ConfigDomain for IntegrationsConfig {
    const FILE: &'static str = "integrations.json";
    const VERSION: u32 = 1;
}

/// Global shortcuts. `None` = off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShortcutsConfig {
    /// Opens the drop with the command palette (and the keyboard).
    pub palette: Option<String>,
    /// Play / pause what is playing.
    pub media: Option<String>,
    /// Opens the drop on the quick note.
    pub note: Option<String>,
    /// «¿Qué hay en pantalla?»: a picture of the screen under the pointer,
    /// into the chat with a question (sent only when the user sends it).
    pub screen: Option<String>,
}

impl Default for ShortcutsConfig {
    fn default() -> Self {
        Self {
            palette: Some("Ctrl+Alt+Space".into()),
            media: None,
            note: None,
            screen: Some(SCREEN_SHORTCUT.into()),
        }
    }
}

/// The default «¿Qué hay en pantalla?» shortcut: with Shift too it types
/// nothing on any common layout (Ctrl+Alt alone is AltGr), and neither
/// Windows nor the usual editors take it (Ctrl+Alt+S is JetBrains' Settings,
/// Ctrl+Alt+P one of the media key's choices).
pub const SCREEN_SHORTCUT: &str = "Ctrl+Alt+Shift+S";

impl ConfigDomain for ShortcutsConfig {
    const FILE: &'static str = "shortcuts.json";
    const VERSION: u32 = 1;
}

/// Developer Mode switches (spec §75). Off by default; edited by hand or, later,
/// from Settings → Developer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeveloperConfig {
    /// Outline the surface window and show the body's state, to debug placement.
    pub outline: bool,
    /// Debug-level logs (cursor zone, presses, releases…).
    pub verbose: bool,
}

impl ConfigDomain for DeveloperConfig {
    const FILE: &'static str = "developer.json";
    const VERSION: u32 = 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdowns_count_days_and_yearly_ones_come_back() {
        let day = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let c = |date: &str, yearly: bool| Countdown {
            name: "x".into(),
            date: date.into(),
            yearly,
        };
        assert_eq!(c("2026-12-24", false).days_left(day("2026-12-04")), Some(20));
        assert_eq!(c("2026-12-04", false).days_left(day("2026-12-04")), Some(0));
        assert_eq!(c("2026-12-01", false).days_left(day("2026-12-04")), None);
        // A birthday: this year's has gone, next year's counts.
        assert_eq!(c("1999-03-10", true).days_left(day("2026-12-04")), Some(96));
        assert_eq!(c("2000-02-29", true).days_left(day("2027-02-01")), Some(27));
        assert!(c("2026-02-30", false).ymd().is_none() && c("26-1-1", false).ymd().is_none());
        let t = TodayConfig {
            countdowns: vec![
                c("2026-13-01", false),
                Countdown {
                    name: "  Vacaciones  ".into(),
                    ..c("2027-07-01", false)
                },
            ],
            ..TodayConfig::default()
        }
        .sanitized();
        assert_eq!(t.countdowns.len(), 1);
        assert_eq!(t.countdowns[0].name, "Vacaciones");
    }

    #[test]
    fn lock_away_is_off_and_keeps_only_an_address() {
        let g = GeneralConfig::default();
        assert!(!g.lock_away && g.lock_phone.is_empty());
        let phone = |p: &str| {
            GeneralConfig {
                lock_phone: p.into(),
                ..GeneralConfig::default()
            }
            .sanitized()
            .lock_phone
        };
        assert_eq!(phone("d0d2b0123456"), "D0D2B0123456");
        assert_eq!(phone("iPhone de Jose"), "");
        // Older settings without the fields read as off.
        let old: GeneralConfig = serde_json::from_str(r#"{"phoneName":"PC"}"#).unwrap();
        assert!(!old.lock_away && old.lock_phone.is_empty());
    }

    #[test]
    fn programming_features_are_off_and_read_leniently() {
        let g = GeneralConfig::default();
        assert!(!g.dev.servers && !g.dev.builds);
        assert_eq!(g.dev.build_min_secs, 5);
        // An older file has no `dev`; an odd one keeps what it can.
        let old: GeneralConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.dev, DevSettings::default());
        let odd: GeneralConfig = serde_json::from_str(r#"{"dev":{"servers":true,"builds":"yes","buildMinSecs":7}}"#).unwrap();
        assert!(odd.dev.servers && !odd.dev.builds);
        assert_eq!(odd.dev.build_min_secs, 5);
        let v = serde_json::to_value(GeneralConfig::default()).unwrap();
        assert_eq!(
            v["dev"],
            serde_json::json!({"servers": false, "builds": false, "buildMinSecs": 5})
        );
        // Both items come on by themselves (they show only while something goes on).
        assert!(NotchItem::Builds.shown_by_default() && NotchItem::Servers.shown_by_default());
    }

    #[test]
    fn welcome_back_is_off_and_greets_only_after_a_lock_for_the_phone() {
        let g = GeneralConfig::default();
        assert!(!g.wake_back && !g.welcome_back && g.welcome_only_away);
        assert_eq!(g.welcome_min_minutes, 5);
        assert!(g.welcome_name.is_empty());
        let fixed = GeneralConfig {
            welcome_min_minutes: 0,
            welcome_name: format!("  Jose\u{7}{}", "x".repeat(60)),
            ..GeneralConfig::default()
        }
        .sanitized();
        assert_eq!(fixed.welcome_min_minutes, 1);
        assert!(fixed.welcome_name.starts_with("Jose") && fixed.welcome_name.chars().count() <= 40);
        let long = GeneralConfig {
            welcome_min_minutes: 9_999,
            ..GeneralConfig::default()
        }
        .sanitized();
        assert_eq!(long.welcome_min_minutes, 240);
        // Older settings without the fields: off, five minutes, only for the phone.
        let old: GeneralConfig = serde_json::from_str(r#"{"lockAway":true}"#).unwrap();
        assert!(old.lock_away && !old.wake_back && !old.welcome_back && old.welcome_only_away);
        assert_eq!(old.welcome_min_minutes, 5);
    }

    #[test]
    fn watching_and_its_youtube_switch_start_off() {
        assert!(!FeaturesConfig::default().watching);
        assert!(!GeneralConfig::default().watching_youtube);
        let old: FeaturesConfig = serde_json::from_str(r#"{"media":true}"#).unwrap();
        assert!(!old.watching && old.media);
        let old: GeneralConfig = serde_json::from_str("{}").unwrap();
        assert!(!old.watching_youtube);
    }

    #[test]
    fn contact_photos_and_the_apple_music_favorite_start_off() {
        let g = GeneralConfig::default();
        assert!(!g.contact_photos && !g.apple_music_favorite);
        // Older settings without the fields read as off.
        let old: GeneralConfig = serde_json::from_str(r#"{"phoneName":"PC"}"#).unwrap();
        assert!(!old.contact_photos && !old.apple_music_favorite);
        let on: GeneralConfig = serde_json::from_str(r#"{"contactPhotos":true,"appleMusicFavorite":true}"#).unwrap();
        assert!(on.contact_photos && on.apple_music_favorite);
    }

    #[test]
    fn icloud_and_iphone_photos_start_off_and_keep_only_icloud_urls() {
        let g = GeneralConfig::default();
        assert!(!g.iphone_photos && !g.iphone_photos_alert && g.iphone_photos_folder.is_empty());
        assert_eq!(g.today.icloud, IcloudCalendars::default());
        assert!(!g.today.icloud.active());
        // Older settings without the fields read as off.
        let old: GeneralConfig = serde_json::from_str(r#"{"today":{"calendars":[]}}"#).unwrap();
        assert!(!old.iphone_photos && !old.today.icloud.on);

        let home = "https://p42-caldav.icloud.com/1234567890/calendars/";
        let cal = |url: &str| IcloudCalendar {
            url: url.into(),
            name: "Casa".into(),
            color: "#34AADCFF".into(),
            on: true,
        };
        let cloud = IcloudCalendars {
            on: true,
            account: " jose@icloud.com ".into(),
            home: home.into(),
            calendars: vec![
                cal(&format!("{home}home/")),
                cal(&format!("{home}home/")),
                cal("https://attacker.example/1234567890/calendars/x/"),
                cal("https://p42-caldav.icloud.com/999/calendars/other/"),
            ],
        }
        .sanitized();
        assert_eq!(cloud.account, "jose@icloud.com");
        assert_eq!(cloud.calendars.len(), 1, "one copy, on iCloud, inside the home");
        assert_eq!(cloud.calendars[0].color, "#34aadc");
        assert!(cloud.active());
        // A home that is not iCloud's: disconnected.
        let moved = IcloudCalendars {
            home: "https://example.com/calendars/".into(),
            ..cloud.clone()
        };
        assert_eq!(moved.sanitized(), IcloudCalendars::default());
        // The password is never a field: the JSON has none.
        let json = serde_json::to_string(&GeneralConfig {
            today: TodayConfig {
                icloud: cloud,
                ..TodayConfig::default()
            },
            ..GeneralConfig::default()
        })
        .unwrap();
        assert!(!json.to_lowercase().contains("password"));
    }

    #[test]
    fn airpods_switches_are_off_and_read_leniently() {
        let g = GeneralConfig::default();
        assert!(!g.airpods_ear && !g.airpods_pill && !g.airpods_noise);
        assert_eq!(g.airpods_ear_when, crate::airpods_ear::PauseWhen::OneOut);
        // Older settings without them: off; an unknown choice: the default.
        let old: GeneralConfig = serde_json::from_str(r#"{"phoneName":"PC","airpodsEarWhen":"never"}"#).unwrap();
        assert!(!old.airpods_ear && !old.airpods_pill && !old.airpods_noise);
        assert_eq!(old.airpods_ear_when, crate::airpods_ear::PauseWhen::OneOut);
        let on: GeneralConfig =
            serde_json::from_str(r#"{"airpodsEar":true,"airpodsEarWhen":"bothOut","airpodsPill":true}"#).unwrap();
        assert!(on.airpods_ear && on.airpods_pill && !on.airpods_noise);
        assert_eq!(on.airpods_ear_when, crate::airpods_ear::PauseWhen::BothOut);
    }

    #[test]
    fn smarter_airpods_are_off_and_read_leniently() {
        let g = GeneralConfig::default();
        assert!(!g.airpods_switch && !g.airpods_switch_back && !g.airpods_loud && !g.airpods_loud_lower && !g.airpods_left);
        assert_eq!(g.airpods_switch_minutes, 5);
        let old: GeneralConfig = serde_json::from_str(r#"{"phoneName":"PC"}"#).unwrap();
        assert!(!old.airpods_switch && !old.airpods_loud && !old.airpods_left);
        assert_eq!(old.airpods_switch_minutes, 5);
        let odd: GeneralConfig = serde_json::from_str(r#"{"airpodsSwitch":true,"airpodsSwitchMinutes":7}"#).unwrap();
        assert!(odd.airpods_switch);
        assert_eq!(odd.airpods_switch_minutes, 5);
        let bad: GeneralConfig = serde_json::from_str(r#"{"airpodsSwitchMinutes":"diez"}"#).unwrap();
        assert_eq!(bad.airpods_switch_minutes, 5);
        let on: GeneralConfig = serde_json::from_str(
            r#"{"airpodsSwitch":true,"airpodsSwitchBack":true,"airpodsSwitchMinutes":10,"airpodsLoud":true,"airpodsLoudLower":true,"airpodsLeft":true}"#,
        )
        .unwrap();
        assert!(on.airpods_switch && on.airpods_switch_back && on.airpods_loud && on.airpods_loud_lower && on.airpods_left);
        assert_eq!(on.airpods_switch_minutes, 10);
    }

    #[test]
    fn accessibility_follows_windows_unless_told_otherwise() {
        let a = AccessibilityConfig::default();
        assert_eq!(a.effective(false, true), (false, false));
        // A contrast theme on, transparency effects off: both follow.
        assert_eq!(a.effective(true, false), (true, true));
        let own = AccessibilityConfig {
            follow_system_contrast: false,
            follow_system_transparency: false,
            ..a.clone()
        };
        assert_eq!(
            own.effective(true, false),
            (false, false),
            "not following: the system does not count"
        );
        let forced = AccessibilityConfig {
            increase_contrast: true,
            reduce_transparency: true,
            ..own
        };
        assert_eq!(
            forced.effective(false, true),
            (true, true),
            "the own switch wins over a plain system"
        );
    }

    #[test]
    fn text_size_scales_and_the_system_one_stays_within_bounds() {
        assert_eq!(TextSize::Normal.scale(2.0), 1.0);
        assert_eq!(TextSize::Largest.scale(1.0), 1.5);
        assert_eq!(TextSize::System.scale(1.25), 1.25);
        assert_eq!(TextSize::System.scale(2.25), 1.5, "Windows' 225 % is too much for the panel");
        assert_eq!(TextSize::System.scale(0.5), 1.0);
        // Older files (and the setup) have an appearance without the new fields.
        let old: AppearanceConfig = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(old.drop_tone, DropTone::Dark);
        assert_eq!(old.accent, AccentSource::Windows);
        assert!(!old.glass, "the classic look stays the default");
        let glass: AppearanceConfig = serde_json::from_str(r#"{"accent":"wallpaper","glass":true}"#).unwrap();
        assert_eq!(glass.accent, AccentSource::Wallpaper);
        assert!(glass.glass);
        let a: AccessibilityConfig = serde_json::from_str(r#"{"textSize":"large"}"#).unwrap();
        assert_eq!(a.text_size, TextSize::Large);
        assert!(a.follow_system_contrast && a.follow_system_transparency);
    }

    #[test]
    fn unknown_ais_are_skipped_and_v1_is_not_doubled() {
        let json = r#"{"active":"mistral","fallback":true,"providers":[
            {"id":"mistral","enabled":true},
            {"id":"ollama","enabled":true,"url":"http://localhost:11434/v1/"},
            {"id":"lmstudio","enabled":false,"url":"http://127.0.0.1:1234/v1"}
        ]}"#;
        let ai: AiConfig = serde_json::from_str::<AiConfig>(json).unwrap().sanitized();
        assert_eq!(ai.active, crate::ai_providers::AiProvider::Anthropic);
        assert_eq!(ai.providers.len(), crate::ai_providers::AiProvider::ALL.len());
        let url = |id| ai.providers.iter().find(|p| p.id == id).unwrap().url.clone();
        use crate::ai_providers::AiProvider::{Lmstudio, Ollama};
        assert_eq!(url(Ollama), "http://localhost:11434");
        assert_eq!(url(Lmstudio), "http://127.0.0.1:1234");
        assert_eq!(Ollama.base_url(&url(Ollama)), "http://localhost:11434/v1");
    }

    #[test]
    fn ai_providers_are_complete_ordered_and_fall_back() {
        use crate::ai_providers::AiProvider;
        let old: AiConfig = serde_json::from_str(r#"{"model":"claude-haiku-4-5-20251001","webSearch":false}"#).unwrap();
        let ai = old.sanitized();
        assert_eq!(ai.providers.len(), AiProvider::ALL.len());
        assert_eq!(ai.active, AiProvider::Anthropic);
        assert_eq!(ai.order().len(), 1, "only Claude is on by default");

        let mut ai = ai;
        ai.active = AiProvider::Openai;
        for p in &mut ai.providers {
            if p.id == AiProvider::Ollama {
                p.enabled = true;
                p.url = "not a url".into();
            }
        }
        let ai = ai.sanitized();
        let order: Vec<AiProvider> = ai.order().iter().map(|p| p.id).collect();
        assert_eq!(order, vec![AiProvider::Openai, AiProvider::Anthropic, AiProvider::Ollama]);
        assert_eq!(
            ai.providers.iter().find(|p| p.id == AiProvider::Ollama).unwrap().url,
            "http://localhost:11434"
        );
        let mut solo = ai.clone();
        solo.fallback = false;
        assert_eq!(solo.order().len(), 1);

        // Asking: the chosen one first even without its key; after it, a
        // cloud AI without a key is skipped, a local one always stays.
        let asked =
            |has: &[AiProvider]| -> Vec<AiProvider> { ai.fallback_order(|p| has.contains(&p)).iter().map(|p| p.id).collect() };
        assert_eq!(asked(&[]), vec![AiProvider::Openai, AiProvider::Ollama]);
        assert_eq!(
            asked(&[AiProvider::Anthropic]),
            vec![AiProvider::Openai, AiProvider::Anthropic, AiProvider::Ollama]
        );
        let mut local = ai.clone();
        local.active = AiProvider::Lmstudio;
        assert_eq!(local.fallback_order(|_| false)[0].id, AiProvider::Lmstudio);
    }

    #[test]
    fn page_lists_keep_the_users_order_and_gain_new_entries() {
        // An older file: no lists at all → the defaults, clock off in the notch.
        let g: GeneralConfig = serde_json::from_str(r#"{"displayMode":"notch"}"#).unwrap();
        let g = g.sanitized();
        assert_eq!(g.pages.len(), PanelPage::ALL.len());
        assert!(g.pages.iter().all(|p| p.visible));
        let clock = g.notch_items.iter().find(|n| n.id == NotchItem::Clock).unwrap();
        assert!(!clock.visible);
        assert_eq!(g.drop_gap, 3);
        assert_eq!(g.grab_depth, 14);
        assert_eq!(g.notch_max, 2);

        // The user's order and choices stay; duplicates, unknown entries (a
        // newer version's) and an out-of-range gap are cleaned; missing
        // pages come back at the end.
        let g: GeneralConfig = serde_json::from_str(
            r#"{"pages":[{"id":"chat","visible":true},{"id":"media","visible":false},{"id":"chat","visible":false},
                        {"id":"weather","visible":true}],
               "notchItems":[{"id":"clock","visible":true},{"id":"media","visible":true}],
               "dropGap":200, "grabDepth":90}"#,
        )
        .unwrap();
        let g = g.sanitized();
        assert_eq!(
            g.pages[0],
            Shown {
                id: PanelPage::Chat,
                visible: true
            }
        );
        assert_eq!(
            g.pages[1],
            Shown {
                id: PanelPage::Media,
                visible: false
            }
        );
        assert_eq!(g.pages.len(), PanelPage::ALL.len());
        assert_eq!(
            g.notch_items[0],
            Shown {
                id: NotchItem::Clock,
                visible: true
            }
        );
        assert_eq!(g.notch_items.len(), NotchItem::ALL.len());
        assert_eq!(g.drop_gap, GeneralConfig::MAX_DROP_GAP);
        assert_eq!(g.grab_depth, *GeneralConfig::GRAB_RANGE.end());
        // Written back the way the UI reads it.
        let v = serde_json::to_value(&g).unwrap();
        assert_eq!(v["pages"][0], serde_json::json!({ "id": "chat", "visible": true }));
        assert_eq!(v["notchItems"][0]["id"], "clock");
    }

    #[test]
    fn custom_sounds_keep_only_their_own_files() {
        let old: GeneralConfig = serde_json::from_str(r#"{"displayMode":"island"}"#).unwrap();
        assert!(old.custom_sounds.is_empty() && old.custom_sounds_on);
        let bad: GeneralConfig = serde_json::from_str(r#"{"customSounds":"x"}"#).unwrap();
        assert!(bad.custom_sounds.is_empty());
        let g: GeneralConfig = serde_json::from_str(
            r#"{"customSounds":{"timerDone":"timerDone.mp3","reminder":"../evil.wav","nope":"nope.wav","notice":"notice.exe","chatReply":7}}"#,
        )
        .unwrap();
        let g = g.sanitized();
        assert_eq!(g.custom_sounds.len(), 1);
        assert_eq!(g.custom_sounds["timerDone"], "timerDone.mp3");
        assert!(custom_sound_file_ok("reminder", "reminder.ogg"));
        assert!(custom_sound_file_ok("reminder", "reminder-1765000000.ogg"));
        assert!(!custom_sound_file_ok("reminder", "reminder-x.ogg"));
        assert!(!custom_sound_file_ok("reminder", "reminder-1/../a.ogg"));
        assert!(!custom_sound_file_ok("reminder", "timerDone.ogg"));
    }

    #[test]
    fn quick_alerts_are_all_on_and_survive_a_bad_file() {
        let g = GeneralConfig::default();
        assert_eq!(g.quick, QuickAlerts::default());
        assert!(g.quick.sound && g.quick.bluetooth && g.quick.screenshot && g.quick.copied);
        // Settings saved before the quick alerts: all on.
        let old: GeneralConfig = serde_json::from_str(r#"{"displayMode":"island"}"#).unwrap();
        assert_eq!(old.sanitized().quick, QuickAlerts::default());
        // One switched off, one not a switch (kept on), an unknown one ignored.
        let some: GeneralConfig = serde_json::from_str(r#"{"quick":{"sound":false,"copied":"no","later":true}}"#).unwrap();
        let q = some.clone().sanitized().quick;
        assert!(!q.sound && q.copied && q.bluetooth && q.screenshot);
        assert!(q.wants_audio());
        // Not an object at all: all on, and the rest of the file still read.
        let bad: GeneralConfig = serde_json::from_str(r#"{"quick":7,"notchMax":3}"#).unwrap();
        assert_eq!(bad.quick, QuickAlerts::default());
        assert_eq!(bad.notch_max, 3);
        // Written the way the UI reads it.
        let v = serde_json::to_value(some.sanitized()).unwrap();
        assert_eq!(
            v["quick"],
            serde_json::json!({
                "sound": false,
                "bluetooth": true,
                "screenshot": true,
                "copied": true,
                "replaceWindowsOsd": false,
                "lockKeys": true,
                "dnd": true,
                "outputDevice": true,
                "network": true,
                "vpn": true,
                "iphoneFocus": true,
                "iphoneBattery": true,
                "siri": true,
                "iphoneClipboard": true,
                "iphoneNote": true,
                "airpods": true,
                "airpodsRoute": true,
                "airpodsLoud": true,
                "airpodsLeft": true,
                "welcome": true,
                "watching": true,
                "devServer": true,
                "devServerDown": true,
                "build": true,
                "mode": true,
                "achievement": true
            })
        );
        // Every switch is read back (none forgotten in the lenient reader).
        let mut all_off = serde_json::to_value(QuickAlerts::default()).unwrap();
        for (_, v) in all_off.as_object_mut().unwrap().iter_mut() {
            *v = serde_json::json!(false);
        }
        let back: GeneralConfig = serde_json::from_value(serde_json::json!({ "quick": all_off.clone() })).unwrap();
        assert_eq!(serde_json::to_value(back.quick).unwrap(), all_off);
        let quiet = QuickAlerts {
            sound: false,
            bluetooth: false,
            output_device: false,
            ..QuickAlerts::default()
        };
        assert!(!quiet.wants_audio());
        // The output alert alone still needs the sound devices listened to.
        assert!(QuickAlerts {
            output_device: true,
            ..quiet
        }
        .wants_audio());
    }

    #[test]
    fn lock_keys_do_not_disturb_and_output_alerts_come_on_for_old_files() {
        // Saved before these three existed (only the first five switches).
        let old: GeneralConfig = serde_json::from_str(
            r#"{"quick":{"sound":true,"bluetooth":false,"screenshot":true,"copied":true,"replaceWindowsOsd":false}}"#,
        )
        .unwrap();
        let q = old.sanitized().quick;
        assert!(q.lock_keys && q.dnd && q.output_device);
        assert!(!q.bluetooth, "what was saved stays as it was");
        // Each one switched off on its own; not a switch: kept on.
        let some: GeneralConfig =
            serde_json::from_str(r#"{"quick":{"lockKeys":false,"dnd":"off","outputDevice":false}}"#).unwrap();
        let q = some.sanitized().quick;
        assert!(!q.lock_keys && q.dnd && !q.output_device);
        let v = serde_json::to_value(q).unwrap();
        assert_eq!(v["lockKeys"], false);
        assert_eq!(v["dnd"], true);
        assert_eq!(v["outputDevice"], false);
    }

    #[test]
    fn windows_volume_popup_is_kept_unless_chosen() {
        let g = GeneralConfig::default();
        assert!(!g.quick.replace_windows_osd && !g.quick.takes_volume_keys());
        // Settings saved before the switch: Windows keeps its pop-up.
        let old: GeneralConfig = serde_json::from_str(r#"{"quick":{"sound":true}}"#).unwrap();
        assert!(!old.sanitized().quick.takes_volume_keys());
        let chosen: GeneralConfig = serde_json::from_str(r#"{"quick":{"replaceWindowsOsd":true}}"#).unwrap();
        let q = chosen.sanitized().quick;
        assert!(q.replace_windows_osd && q.takes_volume_keys());
        // Without ASTRA's volume alert the keys stay Windows': no alert at all otherwise.
        assert!(!QuickAlerts { sound: false, ..q }.takes_volume_keys());
        // Not a switch: off.
        let bad: GeneralConfig = serde_json::from_str(r#"{"quick":{"replaceWindowsOsd":"yes"}}"#).unwrap();
        assert!(!bad.quick.replace_windows_osd);
        assert_eq!(serde_json::to_value(q).unwrap()["replaceWindowsOsd"], true);
    }

    #[test]
    fn a_new_page_or_notch_item_comes_next_to_its_neighbour() {
        // Settings saved before the timer existed, in the user's own order.
        let g: GeneralConfig = serde_json::from_str(
            r#"{"pages":[{"id":"chat","visible":true},{"id":"clock","visible":false},{"id":"media","visible":true},
                         {"id":"notifications","visible":true},{"id":"agent","visible":true},
                         {"id":"integrations","visible":true},{"id":"system","visible":true}],
               "notchItems":[{"id":"media","visible":true},{"id":"agents","visible":true},
                             {"id":"notices","visible":true},{"id":"clock","visible":false}]}"#,
        )
        .unwrap();
        let g = g.sanitized();
        let pages: Vec<PanelPage> = g.pages.iter().map(|p| p.id).collect();
        assert_eq!(&pages[..3], &[PanelPage::Chat, PanelPage::Clock, PanelPage::Timer]);
        assert!(g.pages[2].visible);
        let items: Vec<NotchItem> = g.notch_items.iter().map(|p| p.id).collect();
        // Each newcomer right after its default neighbour: the timer after the
        // agents, the weather and the battery after the media (first here), off.
        assert_eq!(
            &items[..13],
            &[
                NotchItem::Media,
                NotchItem::DeviceBattery,
                NotchItem::Weather,
                NotchItem::Battery,
                NotchItem::Countdown,
                NotchItem::Agents,
                NotchItem::Call,
                NotchItem::Timer,
                NotchItem::Stopwatch,
                NotchItem::Meeting,
                NotchItem::Event,
                NotchItem::Phone,
                NotchItem::Download,
            ]
        );
        // The call, the meeting, the stopwatch, a download, the phone and a
        // device low on battery come on (they show only while something is
        // going on).
        assert!(g
            .notch_items
            .iter()
            .filter(|n| matches!(
                n.id,
                NotchItem::Call
                    | NotchItem::Meeting
                    | NotchItem::Stopwatch
                    | NotchItem::Download
                    | NotchItem::Phone
                    | NotchItem::DeviceBattery
            ))
            .all(|n| n.visible));
        let v = serde_json::to_value(&g).unwrap();
        assert_eq!(v["notchItems"][1]["id"], "deviceBattery");
        assert!(g
            .notch_items
            .iter()
            .filter(|n| matches!(n.id, NotchItem::Weather | NotchItem::Battery))
            .all(|n| !n.visible));
    }

    #[test]
    fn the_island_shows_one_to_three_things_at_once() {
        let at = |json: &str| serde_json::from_str::<GeneralConfig>(json).unwrap().sanitized().notch_max;
        assert_eq!(at("{}"), 2);
        assert_eq!(at(r#"{"notchMax":3}"#), 3);
        assert_eq!(at(r#"{"notchMax":0}"#), 1);
        assert_eq!(at(r#"{"notchMax":9}"#), 3);
        let v = serde_json::to_value(GeneralConfig::default()).unwrap();
        assert_eq!(v["notchMax"], 2);
    }

    #[test]
    fn language_pref_json_shape() {
        assert_eq!(serde_json::to_string(&LanguagePref::Auto).unwrap(), r#"{"mode":"auto"}"#);
        assert_eq!(
            serde_json::to_string(&LanguagePref::Manual("es-ES".into())).unwrap(),
            r#"{"mode":"manual","tag":"es-ES"}"#
        );
    }

    #[test]
    fn missing_fields_take_defaults() {
        let g: GeneralConfig = serde_json::from_str(r#"{"schemaVersion":1}"#).unwrap();
        assert_eq!(g, GeneralConfig::default());
    }

    #[test]
    fn hand_edited_files_are_cleaned_when_read() {
        // A Claude model ASTRA does not list would make every later AI change fail.
        let ai: AiConfig = serde_json::from_str(r#"{"model":"claude-gone-1"}"#).unwrap();
        assert_eq!(ai.sanitized().model, crate::ai::MODELS[0].0);

        // Screens of the notch: once each, none empty, at most eight.
        let mut g = GeneralConfig {
            notch_monitors: vec!["A".into(), "A".into(), String::new(), "B".into()],
            ..GeneralConfig::default()
        };
        assert_eq!(g.clone().sanitized().notch_monitors, vec!["A", "B"]);
        g.notch_monitors = (0..20).map(|i| format!("screen {i}")).collect();
        assert_eq!(g.sanitized().notch_monitors.len(), GeneralConfig::MAX_NOTCH_MONITORS);

        // Muted apps: once each, at most MAX_MUTED.
        let mut n = NotificationsConfig {
            muted: vec!["Spotify".into(), "Spotify".into(), String::new()],
            ..NotificationsConfig::default()
        };
        assert_eq!(n.clone().sanitized().muted, vec!["Spotify"]);
        n.muted = (0..600).map(|i| format!("app {i}")).collect();
        assert_eq!(n.sanitized().muted.len(), NotificationsConfig::MAX_MUTED);

        // Apps keeping Windows' banner: the same rules.
        let mut n = NotificationsConfig {
            keep_windows_banner: vec!["WhatsApp".into(), String::new(), "WhatsApp".into(), "x".repeat(600)],
            ..NotificationsConfig::default()
        };
        assert_eq!(n.clone().sanitized().keep_windows_banner, vec!["WhatsApp"]);
        n.keep_windows_banner = (0..600).map(|i| format!("app {i}")).collect();
        assert_eq!(n.sanitized().keep_windows_banner.len(), NotificationsConfig::MAX_MUTED);
    }

    #[test]
    fn notifications_config_reads_files_without_the_banner_list() {
        // A notifications.json written before the list existed.
        let n: NotificationsConfig = serde_json::from_str(r#"{"hideWindowsBanners":true,"muted":["A"]}"#).unwrap();
        assert!(n.hide_windows_banners);
        assert!(n.keep_windows_banner.is_empty());
        let back = serde_json::to_value(NotificationsConfig {
            keep_windows_banner: vec!["WhatsApp".into()],
            ..n
        })
        .unwrap();
        assert_eq!(back["keepWindowsBanner"], serde_json::json!(["WhatsApp"]));
        // Saved before the one-time codes: they come on, and so does clearing them.
        assert!(n.otp && n.otp_clear);
        let off: NotificationsConfig = serde_json::from_str(r#"{"otp":false}"#).unwrap();
        assert!(!off.otp && off.otp_clear);
        assert_eq!(serde_json::to_value(&off).unwrap()["otpClear"], true);
        // Saved before the AI summary and parcels: on, but the summary by
        // itself when back (it sends without a click).
        assert!(n.ai_summary && n.parcels);
        assert!(!n.summary_on_back);
        assert_eq!(serde_json::to_value(&off).unwrap()["summaryOnBack"], false);
        // Saved before the iPhone's apps: off until asked for.
        assert!(!n.iphone_apps);
        assert_eq!(serde_json::to_value(&off).unwrap()["iphoneApps"], false);
    }

    #[test]
    fn the_smart_home_keeps_only_a_checked_address_and_valid_entities() {
        let old: IntegrationsConfig = serde_json::from_str(r#"{"enabled":[]}"#).unwrap();
        assert_eq!(old.home, HomeConfig::default());
        assert!(!FeaturesConfig::default().smart_home);
        let h = HomeConfig {
            url: "HTTP://HomeAssistant.local:8123/".into(),
            entities: (0..12)
                .map(|i| format!("light.l{i}"))
                .chain(["light.l0".into(), "bad".into()])
                .collect(),
            alerts: vec!["binary_sensor.puerta".into(), "../x".into()],
        }
        .sanitized();
        assert_eq!(h.url, "http://homeassistant.local:8123");
        assert_eq!(h.entities.len(), crate::smart_home::MAX_ENTITIES);
        assert_eq!(h.alerts, vec!["binary_sensor.puerta".to_string()]);
        assert_eq!(
            HomeConfig {
                url: "ftp://x".into(),
                ..HomeConfig::default()
            }
            .sanitized()
            .url,
            ""
        );
    }

    #[test]
    fn the_lyrics_start_off_once_for_everyone_then_the_choice_is_kept() {
        use crate::config::{load, save, LoadOutcome};
        assert!(!FeaturesConfig::default().lyrics, "a new install starts without them");
        let dir = tempfile::tempdir().unwrap();
        // A file from before (schema 1) with the lyrics on: off after the update.
        std::fs::write(
            dir.path().join("features.json"),
            r#"{"schemaVersion":1,"lyrics":true,"media":true,"record":false}"#,
        )
        .unwrap();
        let l = load::<FeaturesConfig>(dir.path());
        assert_eq!(l.outcome, LoadOutcome::Migrated { from: 1 });
        assert!(!l.value.lyrics && l.value.media && !l.value.record, "only the lyrics change");
        // Turned on again after the update: kept (no second migration).
        let on = FeaturesConfig { lyrics: true, ..l.value };
        save(dir.path(), &on).unwrap();
        let again = load::<FeaturesConfig>(dir.path());
        assert_eq!(again.outcome, LoadOutcome::Loaded);
        assert!(again.value.lyrics);
        // A mode on during the update no longer brings them back when it ends.
        std::fs::write(
            dir.path().join("personality.json"),
            r#"{"schemaVersion":1,"mode":"work","saved":{"lyrics":true,"announceAgentFinished":false}}"#,
        )
        .unwrap();
        let p = load::<PersonalityConfig>(dir.path());
        assert_eq!(p.outcome, LoadOutcome::Migrated { from: 1 });
        assert_eq!(p.value.saved.lyrics, None);
        assert_eq!(p.value.saved.announce_agent_finished, Some(false));
    }

    #[test]
    fn recordings_take_the_microphone_unless_turned_off() {
        let g = GeneralConfig::default();
        assert!(g.record_mic && g.record_mic_id.is_empty());
        let old: GeneralConfig = serde_json::from_str(r#"{"soundVolume":10}"#).unwrap();
        assert!(old.record_mic, "files from before: on");
        let off: GeneralConfig = serde_json::from_str(r#"{"recordMic":false,"recordMicId":"{0.0.1.00000000}.{abc}"}"#).unwrap();
        let off = off.sanitized();
        assert!(!off.record_mic);
        assert_eq!(off.record_mic_id, "{0.0.1.00000000}.{abc}");
        let odd: GeneralConfig = serde_json::from_str(r#"{"recordMicId":"a\nb"}"#).unwrap();
        assert!(odd.sanitized().record_mic_id.is_empty());
    }

    #[test]
    fn the_most_recent_goes_in_the_middle_unless_turned_off() {
        assert!(GeneralConfig::default().notch_recent_first);
        let old: GeneralConfig = serde_json::from_str(r#"{"notchMax":3}"#).unwrap();
        assert!(old.notch_recent_first);
        let off: GeneralConfig = serde_json::from_str(r#"{"notchRecentFirst":false}"#).unwrap();
        assert!(!off.sanitized().notch_recent_first);
    }

    #[test]
    fn voice_settings_read_old_and_odd_files() {
        let old: GeneralConfig = serde_json::from_str(r#"{"soundVolume":10}"#).unwrap();
        assert_eq!(old.voice, VoiceSettings::default());
        let odd: GeneralConfig = serde_json::from_str(r#"{"voice":{"sensitivity":"loud","speak":false,"ttsVoice":7}}"#).unwrap();
        assert_eq!(odd.voice.sensitivity, crate::voice::Sensitivity::Normal);
        assert!(!odd.voice.speak && odd.voice.tts_voice.is_empty() && odd.voice.pause_in_fullscreen);
        assert!(
            old.voice.ask_ai && odd.voice.ask_ai,
            "the AI answers what is not a command, until turned off"
        );
        let off: GeneralConfig = serde_json::from_str(r#"{"voice":{"askAi":false}}"#).unwrap();
        assert!(!off.voice.ask_ai);
        let f: FeaturesConfig = serde_json::from_str("{}").unwrap();
        assert!(!f.wake_word && f.screen_look, "the wake word stays off until asked for");
        assert!(f.presentation, "presentation mode is on for old files");
        assert!(f.output, "an old features file gets the sound output switch on");
        let s: ShortcutsConfig = serde_json::from_str(r#"{"palette":"Ctrl+Space"}"#).unwrap();
        assert_eq!(s.screen.as_deref(), Some(SCREEN_SHORTCUT));
    }

    #[test]
    fn phone_push_starts_off_and_reads_odd_files() {
        use crate::webpush::Kind;
        let g = GeneralConfig::default();
        assert!(!g.phone_push.any() && !g.remote_live);
        assert!(Kind::ALL.iter().all(|k| !g.phone_push.wants(*k)));
        let old: GeneralConfig = serde_json::from_str(r#"{"soundVolume":10}"#).unwrap();
        assert_eq!(old.phone_push, PhonePush::default());
        let odd: GeneralConfig =
            serde_json::from_str(r#"{"phonePush":{"on":true,"download":false,"call":"yes","find":1},"remoteLive":true}"#)
                .unwrap();
        let p = &odd.phone_push;
        assert!(p.on && !p.download && p.call && !p.find && odd.remote_live);
        assert!(p.wants(Kind::Agent) && p.wants(Kind::Reminder) && !p.wants(Kind::Download) && !p.wants(Kind::Find));
        let find_only = PhonePush {
            find: true,
            ..PhonePush::default()
        };
        assert!(find_only.wants(Kind::Find) && find_only.wants(Kind::Test) && !find_only.wants(Kind::Timer));
        let broken: GeneralConfig = serde_json::from_str(r#"{"phonePush":"on"}"#).unwrap();
        assert_eq!(broken.phone_push, PhonePush::default());
        let back: GeneralConfig = serde_json::from_value(serde_json::to_value(&odd).unwrap()).unwrap();
        assert_eq!(back.phone_push, odd.phone_push);
    }

    #[test]
    fn iphone_switches_start_off_and_read_odd_files() {
        let g = GeneralConfig::default();
        assert!(!g.iphone.any());
        assert_eq!(g.iphone.low_battery, 20);
        assert_eq!(g.iphone.focus_rules, crate::iphone::default_rules());
        let old: GeneralConfig = serde_json::from_str(r#"{"soundVolume":10}"#).unwrap();
        assert_eq!(old.iphone, IphoneSettings::default());
        let odd: GeneralConfig = serde_json::from_str(
            r#"{"iphone":{"focus":true,"battery":"yes","lowBattery":3,"focusRules":[{"name":"Trabajo","action":"dnd"},{"name":"X","action":"teleport"},7]}}"#,
        )
        .unwrap();
        let odd = odd.sanitized();
        assert!(odd.iphone.focus && !odd.iphone.battery && !odd.iphone.open_on_pc && !odd.iphone.send_to_pc);
        assert_eq!(odd.iphone.low_battery, 5);
        assert_eq!(odd.iphone.upload_max_mb, crate::upload::MAX_MB_DEFAULT);
        assert!(odd.iphone.upload_folder.is_empty());
        let send: GeneralConfig =
            serde_json::from_str(r#"{"iphone":{"sendToPc":true,"uploadMaxMb":5,"uploadFolder":"D:\\Fotos\nX"}}"#).unwrap();
        let send = send.sanitized();
        assert!(send.iphone.send_to_pc && send.iphone.any());
        assert_eq!(send.iphone.upload_max_mb, 10);
        assert!(send.iphone.upload_folder.is_empty(), "a folder with a line break is not one");
        assert_eq!(odd.iphone.focus_rules.len(), 1);
        assert_eq!(odd.iphone.focus_rules[0].action, crate::iphone::FocusAction::Dnd);
        let broken: GeneralConfig = serde_json::from_str(r#"{"iphone":"on"}"#).unwrap();
        assert_eq!(broken.iphone, IphoneSettings::default());
        // «Oye Siri», the clipboard, Reminders and notes: off, with the
        // default actions; an action from a newer version is left out.
        assert!(!g.iphone.siri && !g.iphone.clipboard && !g.iphone.reminders && !g.iphone.notes);
        assert_eq!(g.iphone.siri_actions, crate::siri::default_enabled());
        let siri: GeneralConfig =
            serde_json::from_str(r#"{"iphone":{"siri":true,"siriActions":["pause","teleport","lock",3],"notes":true}}"#).unwrap();
        assert!(siri.iphone.siri && siri.iphone.notes && siri.iphone.any());
        assert_eq!(
            siri.iphone.siri_actions,
            vec![crate::siri::SiriAction::Pause, crate::siri::SiriAction::Lock]
        );
        assert_eq!(
            siri.iphone.clone().sanitized().siri_actions,
            vec![crate::siri::SiriAction::Lock, crate::siri::SiriAction::Pause]
        );
        let round: GeneralConfig = serde_json::from_str(&serde_json::to_string(&odd).unwrap()).unwrap();
        assert_eq!(round.iphone, odd.iphone);
    }

    #[test]
    fn each_iphone_switch_alone_needs_the_listener() {
        // Every endpoint's switch (crates/astra-app iphone.rs `enabled`) must
        // open the listener and its token by itself.
        let off = IphoneSettings::default();
        let each: [fn(&mut IphoneSettings); 8] = [
            |s| s.focus = true,
            |s| s.open_on_pc = true,
            |s| s.battery = true,
            |s| s.siri = true,
            |s| s.clipboard = true,
            |s| s.reminders = true,
            |s| s.notes = true,
            |s| s.send_to_pc = true,
        ];
        for (i, on) in each.iter().enumerate() {
            let mut s = off.clone();
            on(&mut s);
            assert!(s.any(), "switch {i}");
            // Read back from the file as written.
            let back: GeneralConfig = serde_json::from_value(serde_json::json!({
                "iphone": serde_json::to_value(&s).unwrap()
            }))
            .unwrap();
            assert_eq!(back.iphone, s, "switch {i}");
        }
    }

    #[test]
    fn files_settings_start_with_the_tray_and_survive_a_bad_file() {
        let old: GeneralConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.files, FilesSettings::default());
        assert!(old.files.tray && old.files.open_on_download && old.files.folders.is_empty());
        let root = if cfg!(windows) { "C:\\\\Trabajo" } else { "/trabajo" };
        let odd: GeneralConfig = serde_json::from_str(&format!(
            r#"{{"files":{{"tray":"si","trayEmpties":true,"folders":["{root}","{root}",7,"relativa",""]}}}}"#
        ))
        .unwrap();
        assert!(odd.files.tray && odd.files.tray_empties);
        assert_eq!(odd.files.folders.len(), 1);
        let none: GeneralConfig = serde_json::from_str(r#"{"files":3}"#).unwrap();
        assert_eq!(none.files, FilesSettings::default());
        // Written and read back the same.
        let back: GeneralConfig = serde_json::from_value(serde_json::to_value(&odd).unwrap()).unwrap();
        assert_eq!(back.files, odd.files);
    }

    #[test]
    fn network_and_vpn_alerts_come_on_for_old_files() {
        let old: GeneralConfig = serde_json::from_str(r#"{"quick":{"sound":true,"lockKeys":false}}"#).unwrap();
        let q = old.sanitized().quick;
        assert!(q.network && q.vpn && !q.lock_keys);
        let some: GeneralConfig = serde_json::from_str(r#"{"quick":{"network":false,"vpn":"no"}}"#).unwrap();
        let q = some.sanitized().quick;
        assert!(!q.network && q.vpn);
    }
}

/// What ASTRA does at all. A feature that is off is fully off: its service is
/// not running (no polling, no network, no listeners) and its view is gone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FeaturesConfig {
    /// Now Playing (Windows media sessions).
    pub media: bool,
    /// The words of the song that plays, from LRCLIB (needs Media): the
    /// button in Music. Off until the user turns it on (schema 2 turned it
    /// off once for everyone: it used to start on).
    pub lyrics: bool,
    /// Claude Code (the relay and its permission cards).
    pub agents: bool,
    /// Ask Claude from the drop.
    pub chat: bool,
    /// Stripe, Vercel, GitHub… cards.
    pub integrations: bool,
    /// Clipboard history (memory only).
    pub clipboard: bool,
    /// The command palette and its shortcut.
    pub palette: bool,
    /// CPU, memory, disk and battery view.
    pub system: bool,
    pub automations: bool,
    /// Windows notifications shown in the drop (needs Windows' permission).
    pub notifications: bool,
    /// New screenshots in the drop (watches the screenshots folder).
    pub screenshots: bool,
    /// Finished downloads in the drop (watches Downloads).
    pub downloads: bool,
    /// Files to and from the phone (LocalSend on the home network). Off until asked for.
    pub phone: bool,
    /// The microphone in the chat and the palette: speech to text on the PC
    /// (the model is downloaded when first used).
    pub dictation: bool,
    /// A dot in the notch and the island while an app uses the camera
    /// (green) or the microphone (yellow), as Windows records it.
    pub in_use: bool,
    /// The palette's shortcut reads the text selected in the app in front, to
    /// summarise, translate, correct or explain it with the AI (with the chat).
    pub selection: bool,
    /// Steam: downloads and updates with their progress, a game ready to
    /// play, and for how long one was played (from Steam's own files).
    pub steam: bool,
    /// Back after ten minutes or more: what arrived meanwhile, in the drop.
    pub away: bool,
    /// The first time back each morning: the weather, today's events and
    /// reminders, and what arrived overnight.
    pub morning: bool,
    /// "Record the screen": the monitor the drop is on, to an MP4 in Videos
    /// (only while asked; Windows only).
    pub record: bool,
    /// AirPods and Beats as on the iPhone: a card with each bud's and the
    /// case's battery when the case opens nearby (listens to Bluetooth LE,
    /// passively; nothing is sent or kept).
    pub airpods: bool,
    /// iPhone Shortcuts → the island: a listener on the home network for a
    /// Shortcut to send a note, a link or the clipboard. Off until asked for.
    pub shortcuts: bool,
    /// Printing on the island: the document and its pages, "Impreso", and a
    /// printer that needs a hand (reads Windows' print queue; nothing sent).
    pub printer: bool,
    /// Screen time (Settings › Your PC): how long the PC was used, per app,
    /// today and this week; kept five weeks on this PC. Off until asked for.
    pub screen_time: bool,
    /// The smart home (Home Assistant): tiles on the island, alerts from
    /// sensors, palette actions. Off until asked for; with it on, nothing is
    /// asked of the network until an address and a token are saved.
    pub smart_home: bool,
    /// «Oye ASTRA»: the microphone stays open, heard only on the PC, to wake
    /// ASTRA by voice (needs the dictation model). Off until asked for.
    pub wake_word: bool,
    /// «¿Qué hay en pantalla?»: a picture of the screen for the chat, only
    /// when asked (its shortcut, the palette, or by voice).
    pub screen_look: bool,
    /// The island on the phone: a page the phone opens on the home network
    /// (the music, the agents and their requests, the latest notifications,
    /// the clipboards when asked). Off until asked for.
    pub remote: bool,
    /// Presentation mode: while the user presents or shares the screen (a
    /// PowerPoint slide show, a call sharing it), the drop hides and Do not
    /// disturb goes on; both come back after. Reads the windows on screen
    /// (their class and title, on the PC) every couple of seconds (Windows).
    pub presentation: bool,
    /// "Salida de sonido": the outputs (speakers, headphones, AirPods) on
    /// the island's Sound page and in the palette, to switch in one touch.
    /// Read only when asked; nothing runs in the background.
    pub output: bool,
    /// «Te quedaste en…»: where each series and film was left, from Windows'
    /// media sessions (needs Media), kept on this PC only
    /// (`state/watching.json`, never in backups); «Seguir viendo» in Music
    /// and «Te quedaste en T2E5» when the same show starts again. Off until
    /// asked for.
    pub watching: bool,
}

impl Default for FeaturesConfig {
    fn default() -> Self {
        Self {
            media: true,
            lyrics: false,
            agents: true,
            chat: true,
            integrations: true,
            clipboard: true,
            palette: true,
            system: true,
            automations: true,
            notifications: false,
            screenshots: true,
            downloads: true,
            phone: false,
            dictation: true,
            in_use: true,
            selection: true,
            steam: true,
            away: true,
            morning: true,
            record: true,
            airpods: true,
            shortcuts: false,
            printer: true,
            screen_time: false,
            smart_home: false,
            wake_word: false,
            screen_look: true,
            remote: false,
            presentation: true,
            output: true,
            watching: false,
        }
    }
}

impl ConfigDomain for FeaturesConfig {
    const FILE: &'static str = "features.json";
    const VERSION: u32 = 2;

    /// 1 → 2: the lyrics start off. They used to be on for everyone, and
    /// came up on by themselves; whoever wants them turns them on again (in
    /// Music or Features), and that choice is kept from then on.
    fn migrate(from: u32, mut value: serde_json::Value) -> Result<serde_json::Value, super::store::MigrationError> {
        match from {
            1 => {
                let map = value
                    .as_object_mut()
                    .ok_or_else(|| super::store::MigrationError::Invalid("not an object".into()))?;
                map.insert("lyrics".into(), serde_json::Value::Bool(false));
                Ok(value)
            }
            other => Err(super::store::MigrationError::Unsupported(other)),
        }
    }
}

/// What the drop does when a notification arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Arrival {
    /// Opens on that one notification alone (the list is a tap away).
    #[default]
    One,
    /// Opens on the whole list.
    List,
    /// Stays closed: the notch shows a dot and the list waits in the drop.
    Closed,
}

/// Windows notifications in ASTRA.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NotificationsConfig {
    /// Hide Windows' own banners for apps whose notifications ASTRA shows
    /// (they still reach the notification centre). Off unless the user turns it on.
    pub hide_windows_banners: bool,
    /// Apps never shown in ASTRA (app ids).
    pub muted: Vec<String>,
    /// Apps that keep Windows' own banner even with `hide_windows_banners`
    /// on (app ids): those the user answers or acts on in Windows' banner.
    pub keep_windows_banner: Vec<String>,
    /// What the drop does when one arrives.
    pub arrival: Arrival,
    /// A one-time code in a notification ("Tu código es 482913") shows big
    /// with a Copy button (`astra_core::otp`). On unless switched off.
    pub otp: bool,
    /// A code copied from there leaves the clipboard two minutes later, if
    /// nothing else was copied meanwhile (Windows). On unless switched off.
    pub otp_clear: bool,
    /// «Resumir» in the notifications list: the AI sums up what is waiting
    /// (only on a click). On unless switched off; it needs the chat's AI.
    pub ai_summary: bool,
    /// The summary also comes by itself in «Mientras no estabas», back after
    /// a while away (it sends the notifications without a click). Off unless
    /// the user turns it on.
    pub summary_on_back: bool,
    /// Parcels: "llega hoy", "en reparto", "entregado" read in the
    /// notifications of shops, couriers and mail, shown in the island.
    /// On unless switched off.
    pub parcels: bool,
    /// Phone Link's notifications from an iPhone show as the iPhone app
    /// they come from (WhatsApp, Mensajes, Teléfono…: `astra_core::
    /// phone_link`), with its logo and an «iPhone» badge; its calls and codes
    /// are read without the app's name. Off unless the user turns it on
    /// (Settings › iPhone).
    pub iphone_apps: bool,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            hide_windows_banners: false,
            muted: Vec::new(),
            keep_windows_banner: Vec::new(),
            arrival: Arrival::default(),
            otp: true,
            otp_clear: true,
            ai_summary: true,
            summary_on_back: false,
            parcels: true,
            iphone_apps: false,
        }
    }
}

impl NotificationsConfig {
    pub const MAX_MUTED: usize = 500;

    /// Muted apps and apps keeping their banner once each, at most
    /// `MAX_MUTED` of each (a hand-edited file).
    pub fn sanitized(mut self) -> Self {
        for list in [&mut self.muted, &mut self.keep_windows_banner] {
            let mut seen = std::collections::HashSet::new();
            list.retain(|m| !m.is_empty() && m.len() <= 512 && seen.insert(m.clone()));
            list.truncate(Self::MAX_MUTED);
        }
        self
    }
}

impl ConfigDomain for NotificationsConfig {
    const FILE: &'static str = "notifications.json";
    const VERSION: u32 = 1;
}

/// ASTRA's personality (Settings › Personality): the mascot in the island,
/// the one-touch modes and the achievements. Each one switchable off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PersonalityConfig {
    /// A little creature lives in the closed notch or island.
    pub mascot: bool,
    pub mascot_size: crate::personality::MascotSize,
    /// It sleeps at night (23:00–7:00) unless woken.
    pub mascot_night: bool,
    /// Modes offered in the palette, the tray and Home.
    pub modes: bool,
    /// What each mode changes.
    #[serde(deserialize_with = "lenient_knobs")]
    pub work: Vec<crate::personality::ModeKnob>,
    #[serde(deserialize_with = "lenient_knobs")]
    pub game: Vec<crate::personality::ModeKnob>,
    #[serde(deserialize_with = "lenient_knobs")]
    pub night: Vec<crate::personality::ModeKnob>,
    /// The mode on now. Only Rust changes it (`mode_apply`).
    pub mode: crate::personality::Mode,
    /// What the mode on now changed, to put back. Only Rust changes it.
    pub saved: crate::personality::ModeSaved,
    /// Achievements are counted (locally) and celebrated in the island.
    pub achievements: bool,
}

/// Knobs this version does not know (a newer one's, a hand edit) are skipped.
fn lenient_knobs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<crate::personality::ModeKnob>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Array(items) => items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        _ => Vec::new(),
    })
}

impl Default for PersonalityConfig {
    fn default() -> Self {
        use crate::personality::ModeKnob::*;
        Self {
            mascot: true,
            mascot_size: crate::personality::MascotSize::Normal,
            mascot_night: true,
            modes: true,
            work: vec![AnnounceAgents, NoLyrics, NotificationsOpen],
            game: vec![DoNotDisturb, HideInFullscreen, GameMode, Mute],
            night: vec![DoNotDisturb, SoftSounds, DarkTheme],
            mode: crate::personality::Mode::Normal,
            saved: crate::personality::ModeSaved::default(),
            achievements: true,
        }
    }
}

impl PersonalityConfig {
    /// What `mode` changes.
    pub fn knobs(&self, mode: crate::personality::Mode) -> &[crate::personality::ModeKnob] {
        use crate::personality::Mode;
        match mode {
            Mode::Normal => &[],
            Mode::Work => &self.work,
            Mode::Game => &self.game,
            Mode::Night => &self.night,
        }
    }

    /// Each knob once, in the order Settings lists them.
    pub fn sanitized(mut self) -> Self {
        for list in [&mut self.work, &mut self.game, &mut self.night] {
            list.sort();
            list.dedup();
        }
        self
    }
}

impl ConfigDomain for PersonalityConfig {
    const FILE: &'static str = "personality.json";
    const VERSION: u32 = 2;

    /// 1 → 2: a mode on now no longer puts the lyrics back on when it ends
    /// (they start off from this version: features.json 2).
    fn migrate(from: u32, mut value: serde_json::Value) -> Result<serde_json::Value, super::store::MigrationError> {
        match from {
            1 => {
                if let Some(saved) = value.get_mut("saved").and_then(serde_json::Value::as_object_mut) {
                    saved.remove("lyrics");
                }
                Ok(value)
            }
            other => Err(super::store::MigrationError::Unsupported(other)),
        }
    }
}

#[cfg(test)]
mod personality_tests {
    use super::*;
    use crate::personality::{Mode, ModeKnob};

    #[test]
    fn personality_is_on_by_default_and_survives_odd_files() {
        let p: PersonalityConfig = serde_json::from_str("{}").unwrap();
        assert!(p.mascot && p.mascot_night && p.modes && p.achievements);
        assert_eq!(p.mode, Mode::Normal);
        assert!(p.knobs(Mode::Game).contains(&ModeKnob::DoNotDisturb));
        assert!(p.knobs(Mode::Normal).is_empty());
        let odd: PersonalityConfig =
            serde_json::from_str(r#"{"game":["mute","mute","party",7,"doNotDisturb"],"work":"x","mode":"night"}"#).unwrap();
        let odd = odd.sanitized();
        assert_eq!(odd.game, vec![ModeKnob::DoNotDisturb, ModeKnob::Mute]);
        assert!(odd.work.is_empty());
        assert_eq!(odd.mode, Mode::Night);
        let v = serde_json::to_value(&odd).unwrap();
        assert_eq!(v["mascotSize"], "normal");
        assert_eq!(v["game"], serde_json::json!(["doNotDisturb", "mute"]));
    }
}
