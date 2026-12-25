//! ASTRA Settings: its window and the commands behind it.
//!
//! The window is created on demand and destroyed on close (a WebView2 costs
//! tens of MB; Settings is opened rarely). It is created from an async task,
//! never from a synchronous handler, which on Windows can deadlock WebView2.
//!
//! Every change is validated by deserialising it into the domain's type, saved
//! atomically, applied live, and announced (`astra://settings-changed`) so
//! every window redraws with it.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use astra_core::agent_hooks::{self, HookPreview, HookStatus, Tool};
use astra_core::config::{
    AccessibilityConfig, AiConfig, AppearanceConfig, DeveloperConfig, FeaturesConfig, GeneralConfig, IntegrationsConfig,
    LanguagePref, MotionConfig, NotificationsConfig, PersonalityConfig, ShortcutsConfig,
};
use astra_core::i18n::{self, Catalog, ResolvedLanguage};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::window::{Color, Effect, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::{agents, tray, AppCore};

pub const LABEL: &str = "settings";
/// Same as `additionalBrowserArgs` in tauri.conf.json (a test checks). Autoplay
/// without a gesture: ASTRA's alert sounds play when something happens, not on
/// a click. No spare renderer: WebView2 otherwise keeps one more renderer
/// process warm (tens of MB) for a window that may never open; Settings opens
/// a few ms later instead (docs/dev/performance.md).
pub(crate) const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,SpareRendererForSitePerProcess --autoplay-policy=no-user-gesture-required";
const AUTOSTART_NAME: &str = "ASTRA";

/// Pages the panel may open Settings on (with none, Settings opens on Home).
const PAGES: &[&str] = &[
    "home",
    "general",
    "features",
    "appearance",
    "personality",
    "accessibility",
    "motion",
    "drop",
    "panel",
    "files",
    "notifications",
    "sounds",
    "today",
    "media",
    "claude",
    "integrations",
    "phone",
    "apple",
    "smartHome",
    "dictation",
    "ai",
    "automations",
    "plugins",
    "shortcuts",
    "clipboard",
    "system",
    "privacy",
    "backups",
    "updates",
    "developer",
    "about",
];

pub fn open(app: &AppHandle, page: Option<&str>) {
    let page = page.filter(|p| PAGES.contains(p));
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = w.emit("astra://settings-page", p);
        }
        return;
    }
    let url = match page {
        Some(p) => format!("settings.html?page={p}"),
        None => "settings.html".to_string(),
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Copied out first: `build()` waits for the main thread, and a lock
        // held across it would deadlock any command there that takes it.
        let title = app.state::<Arc<AppCore>>().catalog.lock().t("settings.title", &[]);
        let (theme, glass) = {
            let a = app.state::<Arc<AppCore>>().appearance.lock().clone();
            (window_theme(a.theme), a.glass)
        };
        // 920 × 640 (more with a larger text size: the page is zoomed as a
        // whole, so the window grows with it), or what a small or scaled
        // screen has room for (a 1366 × 768 laptop at 125 % has 576 logical
        // px under its taskbar).
        let k = text_scale(&app.state::<Arc<AppCore>>());
        let (width, height) = crate::setup::fitting(&app, 920.0 * k, 640.0 * k, 640.0, 440.0);
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App(url.into()))
            .title(title)
            .inner_size(width, height)
            .min_inner_size(f64::min(760.0, width), f64::min(520.0, height))
            .center();
        // Windows 11's Mica (Acrylic with the glass) behind the page; elsewhere
        // (Windows 10, Linux) an opaque window: the page paints its own
        // background (data-mica).
        let built = with_backdrop(built, theme, glass)
            .theme(theme)
            .focused(true)
            // Every WebView2 in the process must be created with the same
            // arguments as the surface's (tauri.conf.json), or it fails.
            .additional_browser_args(BROWSER_ARGS)
            .build();
        match built {
            // Left open behind other windows, it keeps less in memory.
            Ok(w) => crate::memory::low_when_unfocused(&w),
            Err(err) => tracing::error!(target: "ui", %err, "cannot open Settings"),
        }
    });
}

/// Accessibility › Text size as a factor (Windows' own when following it).
pub(crate) fn text_scale(core: &AppCore) -> f64 {
    let system = core.system_look.lock().text_scale;
    core.accessibility.lock().text_size.scale(system)
}

/// A larger text size grows Settings and the setup with it (never shrinks a
/// window the user sized; never past the screen).
pub(crate) fn grow_windows(app: &AppHandle, core: &AppCore) {
    let k = text_scale(core);
    for (label, w, h) in [(LABEL, 920.0, 640.0), (crate::setup::LABEL, 760.0, 600.0)] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        let (want_w, want_h) = crate::setup::fitting(app, w * k, h * k, 0.0, 0.0);
        let Ok(scale) = window.scale_factor() else { continue };
        let Ok(now) = window.inner_size().map(|s| s.to_logical::<f64>(scale)) else {
            continue;
        };
        if now.width + 1.0 < want_w || now.height + 1.0 < want_h {
            let _ = window.set_size(tauri::LogicalSize::new(now.width.max(want_w), now.height.max(want_h)));
            let _ = window.center();
        }
    }
}

/// Mica behind a window where there is Mica (Windows 11); otherwise an opaque
/// window in the theme's colour (the page paints over it: `data-mica`).
/// With the glass (Appearance) and where Windows has it, Acrylic instead:
/// Mica only tints with the wallpaper, Acrylic blurs whatever is behind the
/// window (other windows too), which is what glass looks like.
pub(crate) fn with_backdrop<'a, R: tauri::Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
    theme: Option<tauri::Theme>,
    glass: bool,
) -> WebviewWindowBuilder<'a, R, M> {
    if astra_platform::os::mica() {
        builder
            .transparent(true)
            .effects(EffectsBuilder::new().effect(backdrop(glass)).build())
            .background_color(Color(0, 0, 0, 0))
    } else if theme == Some(tauri::Theme::Light) {
        builder.background_color(Color(236, 236, 239, 255))
    } else {
        builder.background_color(Color(31, 31, 35, 255))
    }
}

/// The system material behind Settings: Acrylic for the glass where Windows
/// draws it as a system backdrop (Windows 11 22H2), Mica otherwise.
fn backdrop(glass: bool) -> Effect {
    if glass && astra_platform::os::acrylic() {
        Effect::Acrylic
    } else {
        Effect::Mica
    }
}

/// The window theme for ASTRA's theme: Windows' own for "system", so the
/// Mica material and title bar always match the page.
pub(crate) fn window_theme(theme: astra_core::config::Theme) -> Option<tauri::Theme> {
    match theme {
        astra_core::config::Theme::System => None,
        astra_core::config::Theme::Dark => Some(tauri::Theme::Dark),
        astra_core::config::Theme::Light => Some(tauri::Theme::Light),
    }
}

/// A choice with a stable id and a display name (languages, models).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageOption {
    tag: &'static str,
    /// The language's own name ("Español"), the model's name…
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSnapshot {
    version: &'static str,
    general: GeneralConfig,
    appearance: AppearanceConfig,
    motion: MotionConfig,
    accessibility: AccessibilityConfig,
    developer: DeveloperConfig,
    ai: AiConfig,
    ai_key_present: bool,
    /// Which cloud AIs have a key stored (never the keys).
    ai_keys: std::collections::BTreeMap<&'static str, bool>,
    integrations: IntegrationsConfig,
    shortcuts: ShortcutsConfig,
    features: FeaturesConfig,
    notifications: NotificationsConfig,
    personality: PersonalityConfig,
    /// What Windows actually registered (a shortcut can be taken by another app).
    shortcut_status: crate::input::ShortcutsStatus,
    integration_keys: std::collections::BTreeMap<&'static str, bool>,
    n8n_url_present: bool,
    models: Vec<LanguageOption>,
    language: ResolvedLanguage,
    /// What "Automatic" would pick from Windows' languages (the setup
    /// recommends it, whatever was chosen since).
    recommended_language: String,
    languages: &'static [LanguageOption],
    /// Windows' regional format (dates, times, numbers), e.g. "es-ES".
    region_locale: String,
    system_reduced_motion: bool,
    /// Windows' text size, contrast theme, transparency and accent colour.
    system_look: astra_platform::look::SystemLook,
    /// The wallpaper's colour and brightness, while the glass or the
    /// «Wallpaper» accent wants them (and once read).
    wallpaper: Option<crate::wallpaper::WallpaperInfo>,
    autostart: bool,
    /// Laptop or desktop, how it is powered, and whether ASTRA is saving battery.
    device: crate::power::DeviceStatus,
    /// What this system lets ASTRA do (Linux is a beta: less than Windows).
    platform: PlatformInfo,
    /// The screens connected now (for the notch's screens).
    screens: Vec<crate::surface::Screen>,
    /// This version, and whether (and from where) it can update itself.
    updates: crate::updates::UpdatesInfo,
    /// The chat's actions this computer can do (`openApp`…).
    actions: Vec<&'static str>,
    /// Settings files written by a newer ASTRA (read only).
    read_only: Vec<&'static str>,
    paths: Value,
}

/// What this system lets ASTRA do. Settings greys out the rest and says why.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    /// "windows" or "linux".
    pub os: &'static str,
    /// The drop can follow the pointer (Windows, X11). Otherwise: notch only.
    pub drop: bool,
    /// Windows notifications in the drop.
    pub notifications: bool,
    /// System-wide shortcuts.
    pub hotkeys: bool,
    /// Clipboard history.
    pub clipboard: bool,
    /// ASTRA can tell a full-screen app is in front (hide, game mode).
    pub fullscreen: bool,
    /// A session's terminal can be brought to the front.
    pub terminal: bool,
    /// The chat can look at the screen: how the drop keeps out of the picture
    /// ("exclude": the system leaves it out; "hide": the page hides itself).
    pub capture: Option<&'static str>,
    /// Each app's volume and the microphone (the Sound page).
    pub sound: bool,
    /// The resting notch can be drawn on other screens too.
    pub mirrors: bool,
    /// Windows 11's Mica behind Settings and the setup (else an opaque page).
    pub mica: bool,
    /// Acrylic behind Settings with the glass: a real blur of what is behind.
    pub acrylic: bool,
    /// The screen can be recorded here (Windows 10 1903+).
    pub record: bool,
}

/// Checked once: on Linux it asks `pactl`.
fn sound_available() -> bool {
    static SOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SOUND.get_or_init(astra_platform::audio::available)
}

pub fn platform() -> PlatformInfo {
    if cfg!(windows) {
        return PlatformInfo {
            os: "windows",
            drop: true,
            notifications: true,
            hotkeys: true,
            clipboard: true,
            fullscreen: true,
            terminal: true,
            capture: astra_platform::capture::method().map(|m| m.id()),
            sound: sound_available(),
            mirrors: astra_platform::mirror::available(),
            mica: astra_platform::os::mica(),
            acrylic: astra_platform::os::acrylic(),
            record: astra_platform::record::available(),
        };
    }
    // Linux: X11 shows the pointer and the active window; Wayland neither.
    let x11 = astra_platform::global_pointer();
    PlatformInfo {
        os: "linux",
        drop: x11,
        notifications: false,
        hotkeys: false,
        clipboard: false,
        fullscreen: x11,
        terminal: false,
        capture: astra_platform::capture::method().map(|m| m.id()),
        sound: sound_available(),
        mirrors: astra_platform::mirror::available(),
        mica: false,
        acrylic: false,
        record: astra_platform::record::available(),
    }
}

/// Which keys are stored (never the keys). Reading the Credential Manager nine
/// times per snapshot is slow, so this is cached until a key is set or removed.
#[derive(Clone, Default)]
struct KeysPresent {
    /// Claude's key (kept for the "add your key" prompts).
    ai: bool,
    /// Each cloud AI's key.
    ai_keys: std::collections::BTreeMap<&'static str, bool>,
    integrations: std::collections::BTreeMap<&'static str, bool>,
    n8n_url: bool,
}

/// The cached answer, the last one read (kept while a newer one is read) and
/// a generation: a key saved while the store was being read bumps it, so that
/// (now stale) reading is not kept as fresh.
struct KeysCache {
    generation: u64,
    fresh: Option<KeysPresent>,
    last: Option<KeysPresent>,
}

static KEYS: parking_lot::Mutex<KeysCache> = parking_lot::Mutex::new(KeysCache {
    generation: 0,
    fresh: None,
    last: None,
});
/// Someone is reading the secret store right now.
static READING_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn keys_present() -> KeysPresent {
    use std::sync::atomic::Ordering;
    let generation = {
        let cache = KEYS.lock();
        if let Some(k) = &cache.fresh {
            return k.clone();
        }
        // Only one reader at a time: the store may be waiting for the user
        // (a locked keyring at start). Anyone else, the main thread above all,
        // gets what was known and never waits; that reader tells every window.
        if READING_KEYS.swap(true, Ordering::AcqRel) {
            return cache.last.clone().unwrap_or_default();
        }
        cache.generation
    };
    // Read outside the lock: the secret store can be slow (a locked keyring).
    let ai_keys = crate::chat::keys_stored();
    let k = KeysPresent {
        ai: ai_keys.get("anthropic").copied().unwrap_or(false),
        ai_keys,
        integrations: crate::integrations::keys_present(),
        n8n_url: astra_platform::secrets::read_secret(astra_core::integrations::N8N_URL).is_some(),
    };
    let mut cache = KEYS.lock();
    if cache.generation == generation {
        cache.fresh = Some(k.clone());
    }
    cache.last = Some(k.clone());
    READING_KEYS.store(false, Ordering::Release);
    k
}

/// Which cloud AIs have a key stored (cached; never the keys).
pub fn ai_keys() -> std::collections::BTreeMap<&'static str, bool> {
    keys_present().ai_keys
}

/// A key was saved or removed: the next snapshot reads them again.
pub fn keys_changed() {
    let mut cache = KEYS.lock();
    cache.generation += 1;
    cache.fresh = None;
}

/// Reads which keys are stored on a thread of its own at start, so the first
/// snapshot does not wait for the secret store, and tells every window.
pub fn warm_keys(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("astra-keys".into()).spawn(move || {
        keys_present();
        let core = app.state::<Arc<AppCore>>().inner().clone();
        broadcast(&app, &core);
    });
    if let Err(err) = spawned {
        tracing::warn!(target: "core", %err, "cannot read keys ahead");
    }
}

fn languages() -> &'static [LanguageOption] {
    static LIST: std::sync::OnceLock<Vec<LanguageOption>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        i18n::supported()
            .into_iter()
            .map(|tag| LanguageOption {
                tag,
                name: Catalog::bundled(tag).t("$language", &[]),
            })
            .collect()
    })
}

pub fn snapshot(core: &AppCore) -> SettingsSnapshot {
    // Each value is copied out under its own short lock: guards created inside
    // the struct literal below would all be held together until its end.
    let general = core.general.lock().clone();
    let appearance = core.appearance.lock().clone();
    let motion = core.motion.lock().clone();
    let accessibility = core.accessibility.lock().clone();
    let developer = core.developer.lock().clone();
    let ai = core.ai.lock().clone();
    let integrations = core.integrations.lock().clone();
    let shortcuts = core.shortcuts.lock().clone();
    let features = core.features.lock().clone();
    let notifications = core.notifications.lock().clone();
    let personality = core.personality.lock().clone();
    let language = core.language.lock().clone();
    let read_only = core.read_only.lock().iter().copied().collect();
    let keys = keys_present();
    SettingsSnapshot {
        version: env!("CARGO_PKG_VERSION"),
        general,
        appearance,
        motion,
        accessibility,
        developer,
        ai,
        ai_key_present: keys.ai,
        ai_keys: keys.ai_keys,
        integrations,
        shortcuts,
        features,
        notifications,
        personality,
        shortcut_status: crate::input::status(),
        integration_keys: keys.integrations,
        n8n_url_present: keys.n8n_url,
        models: astra_core::ai::MODELS
            .iter()
            .map(|(tag, name)| LanguageOption {
                tag,
                name: (*name).to_string(),
            })
            .collect(),
        language,
        recommended_language: i18n::resolve(&LanguagePref::Auto, &astra_platform::ui_languages(), &i18n::supported()).tag,
        languages: languages(),
        region_locale: astra_platform::region_locale(),
        system_reduced_motion: core.system_reduced_motion.load(std::sync::atomic::Ordering::Relaxed),
        system_look: core.system_look.lock().clone(),
        wallpaper: crate::wallpaper::current(),
        autostart: astra_platform::autostart::autostart_command(AUTOSTART_NAME).is_some(),
        device: crate::power::status(core),
        platform: platform(),
        screens: crate::surface::screens(),
        updates: crate::updates::info(),
        actions: crate::actions::possible(core).into_iter().map(|k| k.id()).collect(),
        read_only,
        paths: json!({
            "data": core.paths.root.display().to_string(),
            "logs": core.paths.logs.display().to_string(),
        }),
    }
}

/// Off the main thread: a snapshot may have to wait for the secret store.
#[tauri::command(async)]
pub fn settings_get(core: State<'_, Arc<AppCore>>) -> SettingsSnapshot {
    snapshot(&core)
}

/// Every window redraws with the current settings.
pub fn broadcast(app: &AppHandle, core: &AppCore) {
    let _ = app.emit("astra://settings-changed", &snapshot(core));
}

/// Errors the UI translates (`settings.errors.<code>`).
fn invalid(e: serde_json::Error) -> String {
    tracing::warn!(target: "core", "settings rejected: {e}");
    "invalid".into()
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(invalid)
}

/// Saves `next` and swaps it in under the domain's lock, so a change made at
/// the same moment elsewhere (the tray, an automation) cannot leave the disk
/// and memory disagreeing. Returns what it replaced.
fn store<T: astra_core::config::ConfigDomain>(core: &AppCore, slot: &parking_lot::Mutex<T>, next: T) -> Result<T, String> {
    let mut current = slot.lock();
    core.save(&next)?;
    Ok(std::mem::replace(&mut *current, next))
}

/// Changes one domain in place: read, change, save and swap under one lock,
/// so two changes at the same moment (the chat and Settings) cannot lose one.
/// `change` says whether there was anything to change. Returns (before, after).
pub fn modify<T: astra_core::config::ConfigDomain + Clone>(
    core: &AppCore,
    slot: &parking_lot::Mutex<T>,
    change: impl FnOnce(&mut T) -> bool,
) -> Result<Option<(T, T)>, String> {
    let mut current = slot.lock();
    let mut next = current.clone();
    if !change(&mut next) {
        return Ok(None);
    }
    core.save(&next)?;
    let before = std::mem::replace(&mut *current, next.clone());
    Ok(Some((before, next)))
}

/// The drop may change only what its own controls change: Do not disturb and
/// the chat's AI. Its value is laid over the current settings field by field,
/// so it can neither touch anything else (a compromised page repointing the
/// chat at another server) nor write back a stale copy of the rest.
fn from_surface(core: &AppCore, domain: &str, value: &Value) -> Result<Value, String> {
    let (mut current, field) = match domain {
        "general" => (serde_json::to_value(&*core.general.lock()), "doNotDisturb"),
        "ai" => (serde_json::to_value(&*core.ai.lock()), "active"),
        // The lyrics button in Music.
        "features" => (serde_json::to_value(&*core.features.lock()), "lyrics"),
        _ => return Err("forbidden".into()),
    };
    let current = current.as_mut().map_err(|_| "invalid".to_string())?;
    let wanted = value.get(field).cloned().ok_or_else(|| "invalid".to_string())?;
    current[field] = wanted;
    Ok(current.take())
}

/// Do not disturb on or off from the chat (an action the user allowed), as
/// the drop's own switch does.
pub fn set_do_not_disturb(app: &AppHandle, core: &AppCore, on: bool) -> Result<(), String> {
    let Some((_, next)) = modify(core, &core.general, |g| std::mem::replace(&mut g.do_not_disturb, on) != on)? else {
        return Ok(());
    };
    agents::set_paused(on);
    crate::quick::refresh(app);
    apply_language(app, core, &next);
    broadcast(app, core);
    tracing::info!(target: "core", on, "do not disturb set (chat, voice or presentation)");
    Ok(())
}

/// Changes `general` from Rust (a calendar added in Settings), saves and applies it.
pub fn change_general(app: &AppHandle, core: &AppCore, change: impl FnOnce(&mut GeneralConfig)) -> Result<(), String> {
    let changed = modify(core, &core.general, |g| {
        change(g);
        *g = g.clone().sanitized();
        true
    })?;
    let Some((_, next)) = changed else { return Ok(()) };
    apply_language(app, core, &next);
    broadcast(app, core);
    Ok(())
}

/// "Silence this app" from the drop: added to the muted apps and applied.
pub fn mute_notifications_app(app: &AppHandle, core: &Arc<AppCore>, app_id: &str) -> Result<(), String> {
    let changed = modify(core, &core.notifications, |n| {
        if n.muted.iter().any(|m| m == app_id) {
            return false;
        }
        n.muted.push(app_id.to_string());
        true
    })?;
    let Some((previous, next)) = changed else { return Ok(()) };
    crate::notifications::config_changed(app, core, &previous, &next);
    broadcast(app, core);
    tracing::info!(target: "notification", app = app_id, "app muted from the drop");
    Ok(())
}

/// "Always" on a chat card: that kind of action no longer asks (Settings › AI
/// can take it back). Only Rust writes this, answering a real card.
pub fn set_action_policy(
    app: &AppHandle,
    core: &AppCore,
    kind: astra_core::actions::ActionKind,
    policy: astra_core::actions::Policy,
) {
    match modify(core, &core.ai, |ai| ai.actions.policies.insert(kind, policy) != Some(policy)) {
        Ok(_) => {
            tracing::info!(target: "ai", kind = kind.id(), ?policy, "action policy set from the chat");
            broadcast(app, core);
        }
        Err(e) => tracing::warn!(target: "ai", "action policy not saved: {e}"),
    }
}

/// Replaces one domain with `value`, saves it and applies it at once.
#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    window: tauri::WebviewWindow,
    core: State<'_, Arc<AppCore>>,
    domain: String,
    value: Value,
) -> Result<SettingsSnapshot, String> {
    // Settings and the first-run setup write whole domains; the drop only its own switches (do not disturb, the AI to ask, the lyrics).
    let value = if window.label() == LABEL || window.label() == crate::setup::LABEL {
        value
    } else {
        from_surface(&core, &domain, &value)?
    };
    // Before the notice is accepted only the setup may write, and only what
    // its pages before the notice hold (the language, the theme), with nothing
    // applied beyond saving it: nothing that would set a service going
    // (features start readers and listeners; a phone name restarts the
    // phone) runs early. ASTRA restarts once the notice is accepted and
    // applies everything then.
    let gated = crate::setup::gated();
    if gated && (window.label() != crate::setup::LABEL || !matches!(domain.as_str(), "general" | "appearance")) {
        crate::setup::not_gated()?;
    }
    match domain.as_str() {
        "general" => {
            let next = parse::<GeneralConfig>(value)?.sanitized();
            let previous = store(&core, &core.general, next.clone())?;
            if gated {
                // The language only: the setup's own page follows it.
                if previous.language != next.language {
                    apply_language(&app, &core, &next);
                }
                let snap = snapshot(&core);
                let _ = app.emit("astra://settings-changed", &snap);
                return Ok(snap);
            }
            general_applied(&app, &core, &previous, &next);
        }
        "appearance" => {
            let next: AppearanceConfig = parse(value)?;
            store(&core, &core.appearance, next.clone())?;
            appearance_applied(&app, &next);
        }
        "motion" => {
            store(&core, &core.motion, parse::<MotionConfig>(value)?)?;
        }
        "accessibility" => {
            store(&core, &core.accessibility, parse::<AccessibilityConfig>(value)?)?;
            grow_windows(&app, &core);
        }
        "developer" => {
            let next: DeveloperConfig = parse(value)?;
            let verbose = next.verbose;
            store(&core, &core.developer, next)?;
            crate::logging::set_verbose(verbose);
        }
        "shortcuts" => {
            let next: ShortcutsConfig = parse(value)?;
            for combo in [&next.palette, &next.media, &next.note, &next.screen].into_iter().flatten() {
                if astra_platform::keys::parse_shortcut(combo).is_none() {
                    return Err("invalidShortcut".into());
                }
            }
            store(&core, &core.shortcuts, next)?;
            crate::input::apply(&app, &core);
        }
        "integrations" => {
            let mut next = parse::<IntegrationsConfig>(value)?;
            next.home = next.home.sanitized();
            let previous = store(&core, &core.integrations, next.clone())?;
            crate::integrations::refresh_all();
            crate::live::refresh_all();
            if previous.home != next.home {
                crate::smart_home::refresh();
            }
        }
        "ai" => {
            let next: AiConfig = parse::<AiConfig>(value)?.sanitized();
            if !astra_core::ai::MODELS.iter().any(|(m, _)| *m == next.model) {
                return Err("unknownModel".into());
            }
            store(&core, &core.ai, next)?;
            // How long an unused chat is kept may have changed.
            crate::chat::arm(&app);
        }
        "features" => {
            let next: FeaturesConfig = parse(value)?;
            let previous = store(&core, &core.features, next.clone())?;
            if previous.lyrics != next.lyrics {
                // The user's own choice of lyrics stands: a mode on now (Work
                // turns them off) does not put the old value back when it ends.
                let _ = modify(&core, &core.personality, |p| p.saved.lyrics.take().is_some());
            }
            crate::features::apply(&app, &core, &previous, &next);
        }
        "notifications" => {
            let next = parse::<NotificationsConfig>(value)?.sanitized();
            let previous = store(&core, &core.notifications, next.clone())?;
            crate::notifications::config_changed(&app, &core, &previous, &next);
        }
        "personality" => {
            // The mode on and what it changed are Rust's (`mode_apply`): a
            // copy from Settings never writes them back.
            let mut next = parse::<PersonalityConfig>(value)?.sanitized();
            modify(&core, &core.personality, |p| {
                next.mode = p.mode;
                next.saved = p.saved.clone();
                let changed = *p != next;
                *p = next;
                changed
            })?;
            tray::refresh_now(&app, &core);
        }
        _ => return Err("invalid".into()),
    }
    tracing::info!(target: "core", domain, "settings changed");
    let snap = snapshot(&core);
    let _ = app.emit("astra://settings-changed", &snap);
    Ok(snap)
}

/// What a new `general` sets going: Do not disturb, the language, the battery
/// saver, Today, the phone's name, the quick alerts, the devices' battery,
/// «Bloquear al alejarte», the iPhone's photos, iPhone → PC.
pub(crate) fn general_applied(app: &AppHandle, core: &Arc<AppCore>, previous: &GeneralConfig, next: &GeneralConfig) {
    agents::set_paused(next.do_not_disturb);
    if previous.do_not_disturb != next.do_not_disturb || previous.language != next.language {
        apply_language(app, core, next);
    }
    if previous.battery_saver != next.battery_saver {
        crate::power::update(app, core);
    }
    if previous.today != next.today {
        crate::today::refresh();
    }
    if previous.voice != next.voice {
        crate::voice::restart(app, core);
    }
    if previous.phone_name != next.phone_name {
        crate::phone::apply(app, core);
    }
    if previous.remote_https != next.remote_https {
        crate::shortcuts::apply(app, core);
    }
    if previous.lock_away != next.lock_away || previous.lock_phone != next.lock_phone || previous.wake_back != next.wake_back {
        crate::proximity::apply(core);
    }
    if previous.contact_photos != next.contact_photos {
        crate::contacts::apply(core);
    }
    if previous.dev != next.dev {
        crate::dev::apply(app, core);
    }
    if previous.watching_youtube != next.watching_youtube {
        crate::watching::apply(app, core);
    }
    if previous.iphone_photos != next.iphone_photos || previous.iphone_photos_folder != next.iphone_photos_folder {
        crate::recent::apply_iphone(app, core);
    }
    if previous.files != next.files {
        crate::library::apply(app, core);
    }
    if previous.airpods_ear != next.airpods_ear
        || previous.airpods_ear_when != next.airpods_ear_when
        || previous.airpods_pill != next.airpods_pill
        || previous.airpods_noise != next.airpods_noise
        || previous.airpods_switch != next.airpods_switch
        || previous.airpods_switch_back != next.airpods_switch_back
        || previous.airpods_switch_minutes != next.airpods_switch_minutes
        || previous.airpods_loud != next.airpods_loud
        || previous.airpods_loud_lower != next.airpods_loud_lower
        || previous.airpods_left != next.airpods_left
    {
        crate::airpods::apply(app, core);
    }
    if previous.quick != next.quick
        || previous.airpods_pill != next.airpods_pill
        || previous.display_mode != next.display_mode
        || previous.do_not_disturb != next.do_not_disturb
        || previous.follow_windows_quiet != next.follow_windows_quiet
    {
        crate::quick::apply(app, core);
    }
    if previous.notch_items != next.notch_items {
        crate::device_battery::apply(app, core);
    }
    if previous.shot_after != next.shot_after {
        crate::input::apply(app, core);
    }
    if previous.iphone != next.iphone {
        crate::iphone::settings_changed(app, core, &previous.iphone, &next.iphone);
    }
}

/// Mica (and the title bar) follow the chosen theme, not only Windows'; the
/// glass swaps Mica for Acrylic in the open windows (Settings, the setup); the wallpaper is
/// followed while the glass or its accent wants it.
pub(crate) fn appearance_applied(app: &AppHandle, next: &AppearanceConfig) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_theme(window_theme(next.theme));
    }
    if astra_platform::os::mica() {
        for label in [LABEL, crate::setup::LABEL] {
            if let Some(w) = app.get_webview_window(label) {
                let _ = w.set_effects(EffectsBuilder::new().effect(backdrop(next.glass)).build());
            }
        }
    }
    crate::wallpaper::apply(app, next);
}

/// Windows' display language or regional formats changed: "Automatic" follows
/// the new language, and every window picks up the new formats.
pub fn follow_system_language(app: &AppHandle, core: &AppCore) {
    let general = core.general.lock().clone();
    apply_language(app, core, &general);
    broadcast(app, core);
}

/// Plugged in or out, battery level, Windows' energy saver.
pub fn power_changed(app: &AppHandle, core: &AppCore) {
    crate::power::update(app, core);
}

/// A new language (or do-not-disturb state) reaches the tray and every window now.
fn apply_language(app: &AppHandle, core: &AppCore, general: &GeneralConfig) {
    let system = astra_platform::ui_languages();
    let language = i18n::resolve(&general.language, &system, &i18n::supported());
    let catalog = Catalog::bundled(&language.tag);
    let title = catalog.t("settings.title", &[]);
    let setup_title = catalog.t("setup.title", &[]);
    // The tray is rebuilt on the main thread; no lock of ours is held meanwhile.
    tray::refresh(app, &catalog, general.do_not_disturb);
    *core.catalog.lock() = catalog;
    *core.language.lock() = language;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_title(&title);
    }
    if let Some(w) = app.get_webview_window(crate::setup::LABEL) {
        let _ = w.set_title(&setup_title);
    }
}

/// Start with the system: Windows' HKCU Run key (no admin rights), or an XDG
/// autostart entry on Linux.
#[tauri::command]
pub fn autostart_set(core: State<'_, Arc<AppCore>>, enabled: bool) -> Result<bool, String> {
    crate::setup::not_gated()?;
    // An AppImage runs from a new mount each time: the image itself starts.
    let ok = register_autostart(enabled);
    tracing::info!(target: "core", enabled, ok, "start with Windows");
    if ok {
        remember_autostart(&core, enabled);
        Ok(enabled)
    } else {
        Err("autostart".into())
    }
}

/// What the user chose for "Start with Windows", kept by ASTRA too: installing
/// a new version by hand runs the old uninstaller, which removes Windows' entry.
const AUTOSTART_FILE: &str = "autostart.json";

fn remember_autostart(core: &AppCore, on: bool) {
    let _ = astra_core::backup::write_atomic(
        &core.paths.state.join(AUTOSTART_FILE),
        json!({ "on": on }).to_string().as_bytes(),
    );
}

/// At start: puts "Start with Windows" back if the user had it on and an
/// uninstall took Windows' entry away (never turns it on otherwise).
pub fn keep_autostart(core: &AppCore) {
    let wanted = std::fs::read(core.paths.state.join(AUTOSTART_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["on"].as_bool())
        .unwrap_or(false);
    if !wanted {
        return;
    }
    if astra_platform::autostart::switched_off_by_system(AUTOSTART_NAME) {
        // Switched off in Task Manager (or the desktop's startup tools): the
        // user's call, so ASTRA remembers it instead of switching it back on.
        tracing::info!(target: "core", "start with Windows switched off in Windows; noted");
        remember_autostart(core, false);
        return;
    }
    // Missing, or pointing at a copy that is no longer there (an older
    // install that was moved or removed): put back as this ASTRA, or "Start
    // with Windows" would start nothing. One that points at another copy that
    // still exists is left alone (a build run by hand beside the installed
    // ASTRA must not steal its start-up).
    let current = astra_platform::autostart::autostart_command(AUTOSTART_NAME);
    let gone = current
        .as_deref()
        .map(program_of)
        .is_some_and(|exe| !exe.is_empty() && !std::path::Path::new(exe).exists());
    if current.is_none() || gone {
        let back = register_autostart(true);
        tracing::info!(target: "core", back, was = ?current, "start with Windows put back");
    }
}

/// The program of a start-up command: what is between the first double
/// quotes, or up to the first space (`"C:\...\astra.exe" --flag`, `/usr/bin/x`).
fn program_of(command: &str) -> &str {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => c.split_whitespace().next().unwrap_or(""),
    }
}

/// How Windows is told to start this very copy of ASTRA.
fn autostart_command_for_this_exe() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let exe = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).unwrap_or(exe);
    Some(format!("\"{}\"", exe.display()))
}

fn register_autostart(enabled: bool) -> bool {
    let Some(command) = autostart_command_for_this_exe() else {
        return false;
    };
    astra_platform::autostart::set_autostart(AUTOSTART_NAME, enabled.then_some(command.as_str()))
}

/// Opens one of ASTRA's own folders in Explorer. Only these two: nothing the
/// UI passes in becomes a path.
#[tauri::command]
pub fn open_folder(core: State<'_, Arc<AppCore>>, which: String) {
    let path = match which.as_str() {
        "logs" => core.paths.logs.clone(),
        "data" => core.paths.root.clone(),
        "backups" => core.paths.backups.clone(),
        _ => return,
    };
    astra_platform::open::open_folder(&path);
}

/// The open-source components inside ASTRA and their licences
/// (`tools/release/licenses.py` writes the file; a test keeps it complete).
#[tauri::command]
pub fn third_party_notices() -> &'static str {
    OPEN_SOURCE
}

pub(crate) const OPEN_SOURCE: &str = include_str!("../licenses/open-source.txt");

/// Settings › About: who made ASTRA, this build, and its licence.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    version: &'static str,
    /// The commit it was built from, if known.
    commit: &'static str,
    /// When it was built (Unix seconds), if known.
    built: u64,
    system: String,
    /// ASTRA's licence (both languages).
    license: &'static str,
    /// Open-source components listed.
    components: usize,
}

#[tauri::command]
pub fn about_info(app: AppHandle) -> AboutInfo {
    AboutInfo {
        version: app_version(&app),
        commit: option_env!("ASTRA_COMMIT").unwrap_or(""),
        built: option_env!("ASTRA_BUILT").and_then(|s| s.parse().ok()).unwrap_or(0),
        system: astra_platform::os::describe(),
        license: include_str!("../../../LICENSE"),
        components: OPEN_SOURCE.lines().filter(|l| l.starts_with("- ")).count(),
    }
}

fn app_version(app: &AppHandle) -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| app.package_info().version.to_string())
}

// ── Agent hooks (Claude Code, Codex, Cursor) ─────────────────────────────────

fn hooks_file(tool: Tool) -> Result<std::path::PathBuf, String> {
    dirs::home_dir()
        .map(|h| agent_hooks::config_path(tool, &h))
        .ok_or_else(|| "noHome".into())
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// What Codex shows while it waits for the drop, in ASTRA's language.
fn waiting_message(core: &AppCore) -> String {
    core.catalog.lock().t("settings.claude.codexWaiting", &[])
}

#[tauri::command]
pub fn agent_hooks_status(core: State<'_, Arc<AppCore>>, tool: Tool) -> Result<HookStatus, String> {
    Ok(agent_hooks::status(tool, &hooks_file(tool)?, &agents::hook_exe_path(&core)))
}

#[tauri::command]
pub fn agent_hooks_preview(core: State<'_, Arc<AppCore>>, tool: Tool, install: bool) -> Result<HookPreview, String> {
    let message = waiting_message(&core);
    agent_hooks::preview(
        tool,
        &hooks_file(tool)?,
        &agents::hook_exe_path(&core),
        install,
        &message,
        unix_secs(),
    )
}

/// Writes exactly the previewed change (same fingerprint), after a backup.
#[tauri::command]
pub fn agent_hooks_apply(
    core: State<'_, Arc<AppCore>>,
    tool: Tool,
    install: bool,
    fingerprint: String,
) -> Result<String, String> {
    let message = waiting_message(&core);
    let result = agent_hooks::write(
        tool,
        &hooks_file(tool)?,
        &agents::hook_exe_path(&core),
        install,
        &message,
        &fingerprint,
        unix_secs(),
    );
    match &result {
        Ok(backup) => tracing::info!(target: "agents", ?tool, install, backup, "agent hooks updated"),
        Err(err) => tracing::warn!(target: "agents", ?tool, install, err, "agent hooks not changed"),
    }
    result
}
