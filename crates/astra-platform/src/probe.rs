//! What only the probe reads (`astra --probe`, plan of round M): read-only
//! looks at Windows that decide whether a feature can be built at all.
//!
//! - **Notification banners as UI Automation sees them** (M-1): Windows lets
//!   no app act on another app's notification (`UserNotificationListener`
//!   only reads). What is left is the banner on screen, or the notification
//!   centre, as UI Automation shows them: whether the reply field and the
//!   buttons are there, and with which patterns (Invoke, Value). Only the
//!   tree's shape is written: names are masked (letters `x`, digits `9`)
//!   unless they are one of a few words of Windows' own interface ("Reply",
//!   "Close"…). Nothing is invoked, typed or read from a field.
//! - **Screen capture in Windows' consent record** (M-5): the top-level keys
//!   of `…\CapabilityAccessManager\ConsentStore`, and for those about screen
//!   capture, how many apps and whether one has `LastUsedTimeStop` = 0 (in
//!   use now), as with the camera and the microphone.

use std::time::Duration;

/// The tree of the notification banners and the notification centre on
/// screen within `wait` (it looks every half second until both were seen or
/// the time is up), as lines of text.
pub fn toast_ui(wait: Duration) -> String {
    imp::toast_ui(wait)
}

/// A top-level key of the consent record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentKey {
    pub name: String,
    /// For a screen capture key: how many apps it lists, and whether one has
    /// `LastUsedTimeStop` = 0.
    pub capture: Option<(usize, bool)>,
}

/// The consent record's top-level keys; `None` when it cannot be read (or,
/// off Windows, there is none).
pub fn capture_consent() -> Option<Vec<ConsentKey>> {
    imp::capture_consent()
}

/// A key of the consent record is about screen capture.
pub fn is_capture_key(name: &str) -> bool {
    name.to_ascii_lowercase().contains("graphicscapture")
}

/// Words of Windows' and the apps' own interface, shown as they are: the
/// rest of every name is masked.
const KNOWN: [&str; 62] = [
    "Responder",
    "Reply",
    "Respon",
    "Enviar",
    "Send",
    "Envia",
    "Cerrar",
    "Close",
    "Tanca",
    "Descartar",
    "Dismiss",
    "Descarta",
    "Abrir",
    "Open",
    "Obre",
    "Configuración",
    "Settings",
    "Configuració",
    "Escribe un mensaje",
    "Escribe una respuesta",
    "Type a message",
    "Type a reply",
    "Escriu un missatge",
    "Marcar como leído",
    "Mark as read",
    "Marca com a llegit",
    "Silenciar",
    "Mute",
    "Aceptar",
    "Accept",
    "Accepta",
    "Rechazar",
    "Decline",
    "Rebutja",
    "Expandir",
    "Expand",
    "Contraer",
    "Collapse",
    "Más opciones",
    "More options",
    "Més opcions",
    "Ver más",
    "See more",
    "Nueva notificación",
    "New notification",
    "Notificació nova",
    "Centro de notificaciones",
    "Notification Center",
    "Notification centre",
    "Centre de notificacions",
    "Centro de actividades",
    "Action center",
    "Notificaciones",
    "Notifications",
    "Notificacions",
    "Borrar todo",
    "Clear all",
    "Esborra-ho tot",
    "No molestar",
    "Do not disturb",
    "No molestis",
    "Notification settings",
];

/// Longest part of a name written (characters).
const NAME_CHARS: usize = 40;

/// A name for the probe's file: one of the known words as it is, else its
/// first 40 characters masked (letters `x`, digits `9`, other symbols `*`,
/// spaces and ASCII punctuation kept) and its length.
pub fn mask(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "\"\"".into();
    }
    if KNOWN.iter().any(|k| k.eq_ignore_ascii_case(trimmed)) {
        return format!("{trimmed:?}");
    }
    let masked: String = name
        .chars()
        .take(NAME_CHARS)
        .map(|c| match c {
            c if c.is_alphabetic() => 'x',
            c if c.is_numeric() => '9',
            c if c.is_whitespace() => ' ',
            c if c.is_ascii_punctuation() => c,
            _ => '*',
        })
        .collect();
    format!("\"{masked}\"({})", name.chars().count())
}

/// What a top-level window is, from its name, class and program file: a
/// notification banner ("banner"), the notification centre ("centre"), or
/// neither. Only windows of the shell (or Windows' own CoreWindow class).
pub fn window_kind(name: &str, class: &str, exe: &str) -> Option<&'static str> {
    if !is_shell(exe) && class != "Windows.UI.Core.CoreWindow" {
        return None;
    }
    let n = name.to_lowercase();
    const CENTRE: [&str; 7] = [
        "centro de notificaciones",
        "notification center",
        "notification centre",
        "centre de notificacions",
        "centro de actividades",
        "action center",
        "centre d'activitats",
    ];
    if CENTRE.iter().any(|c| n.contains(c)) {
        Some("centre")
    } else if n.contains("notificaci") || n.contains("notification") {
        Some("banner")
    } else {
        None
    }
}

/// The shell's own processes (the banners, the centre, Start and Quick settings).
pub fn is_shell(exe: &str) -> bool {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    matches!(
        file.as_str(),
        "shellexperiencehost.exe" | "shellhost.exe" | "startmenuexperiencehost.exe"
    )
}

/// UI Automation's control type id as a word.
pub fn control_type_name(id: i32) -> String {
    const NAMES: [&str; 41] = [
        "Button",
        "Calendar",
        "CheckBox",
        "ComboBox",
        "Edit",
        "Hyperlink",
        "Image",
        "ListItem",
        "List",
        "Menu",
        "MenuBar",
        "MenuItem",
        "ProgressBar",
        "RadioButton",
        "ScrollBar",
        "Slider",
        "Spinner",
        "StatusBar",
        "Tab",
        "TabItem",
        "Text",
        "ToolBar",
        "ToolTip",
        "Tree",
        "TreeItem",
        "Custom",
        "Group",
        "Thumb",
        "DataGrid",
        "DataItem",
        "Document",
        "SplitButton",
        "Window",
        "Pane",
        "Header",
        "HeaderItem",
        "Table",
        "TitleBar",
        "Separator",
        "SemanticZoom",
        "AppBar",
    ];
    usize::try_from(id - 50000)
        .ok()
        .and_then(|i| NAMES.get(i))
        .map_or_else(|| format!("Type{id}"), |n| (*n).to_string())
}

#[cfg(windows)]
mod imp {
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    use windows::core::{w, Interface, BSTR, PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCondition, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationTreeWalker, IUIAutomationValuePattern, TreeScope_Children, UIA_ButtonControlTypeId, UIA_EditControlTypeId,
        UIA_InvokePatternId, UIA_ValuePatternId,
    };

    use super::{control_type_name, is_capture_key, is_shell, mask, window_kind, ConsentKey};

    /// Levels of the tree written below each window.
    const DEPTH: usize = 8;
    /// Elements written per window at most.
    const MAX_NODES: usize = 600;
    const POLL: Duration = Duration::from_millis(500);
    /// A banner slides in: its content is read a moment after it appears.
    const SETTLE: Duration = Duration::from_millis(700);

    struct Top {
        el: IUIAutomationElement,
        name: String,
        class: String,
        exe: String,
        offscreen: bool,
    }

    fn text(r: windows::core::Result<BSTR>) -> String {
        r.map(|b| b.to_string()).unwrap_or_default()
    }

    fn file_name(path: &str) -> String {
        path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
    }

    /// The desktop's top-level windows.
    fn tops(root: &IUIAutomationElement, all: &IUIAutomationCondition) -> Vec<Top> {
        let mut out = Vec::new();
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            let Ok(found) = root.FindAll(TreeScope_Children, all) else {
                return out;
            };
            for i in 0..found.Length().unwrap_or(0).min(500) {
                let Ok(el) = found.GetElement(i) else { continue };
                let pid = el.CurrentProcessId().unwrap_or(0) as u32;
                out.push(Top {
                    name: text(el.CurrentName()),
                    class: text(el.CurrentClassName()),
                    exe: crate::audio::exe_of(pid).map(|e| file_name(&e)).unwrap_or_default(),
                    offscreen: el.CurrentIsOffscreen().map(|b| b.as_bool()).unwrap_or(false),
                    el,
                });
            }
        }
        out
    }

    #[derive(Default)]
    struct Tally {
        nodes: usize,
        edits: usize,
        writable_edits: usize,
        buttons: usize,
        invokable_buttons: usize,
    }

    fn dump(walker: &IUIAutomationTreeWalker, el: &IUIAutomationElement, depth: usize, out: &mut String, tally: &mut Tally) {
        if tally.nodes >= MAX_NODES {
            return;
        }
        tally.nodes += 1;
        // SAFETY: COM calls on live objects of this thread; every result is
        // checked. Patterns are only asked for, never used.
        unsafe {
            let kind = el.CurrentControlType().map(|t| t.0).unwrap_or(0);
            let mut patterns = Vec::new();
            let invoke = el
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .is_ok();
            if invoke {
                patterns.push("Invoke".to_string());
            }
            let value = el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).ok();
            let writable = value
                .as_ref()
                .and_then(|v| v.CurrentIsReadOnly().ok())
                .map(|ro| !ro.as_bool());
            match (value.is_some(), writable) {
                (true, Some(true)) => patterns.push("Value(writable)".into()),
                (true, Some(false)) => patterns.push("Value(read-only)".into()),
                (true, None) => patterns.push("Value".into()),
                _ => {}
            }
            if kind == UIA_EditControlTypeId.0 {
                tally.edits += 1;
                if writable == Some(true) {
                    tally.writable_edits += 1;
                }
            }
            if kind == UIA_ButtonControlTypeId.0 {
                tally.buttons += 1;
                if invoke {
                    tally.invokable_buttons += 1;
                }
            }
            let id: String = text(el.CurrentAutomationId()).chars().take(60).collect();
            let class: String = text(el.CurrentClassName()).chars().take(60).collect();
            let _ = writeln!(
                out,
                "{}{} {} id={id:?} class={class:?} [{}]",
                "  ".repeat(depth + 1),
                control_type_name(kind),
                mask(&text(el.CurrentName())),
                patterns.join(", ")
            );
            if depth >= DEPTH {
                return;
            }
            let Ok(mut child) = walker.GetFirstChildElement(el) else {
                return;
            };
            loop {
                dump(walker, &child, depth + 1, out, tally);
                if tally.nodes >= MAX_NODES {
                    let _ = writeln!(out, "{}… (stopped at {MAX_NODES} elements)", "  ".repeat(depth + 2));
                    return;
                }
                match walker.GetNextSiblingElement(&child) {
                    Ok(next) => child = next,
                    Err(_) => break,
                }
            }
        }
    }

    pub fn toast_ui(wait: Duration) -> String {
        let mut out = String::new();
        // SAFETY: COM for this thread, released at the end.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        // SAFETY: an in-process COM object, used on this thread only.
        let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok();
        match uia {
            Some(uia) => look(&uia, wait, &mut out),
            None => {
                let _ = writeln!(out, "UI Automation unavailable");
            }
        }
        if com {
            // SAFETY: paired with the initialisation above.
            unsafe { CoUninitialize() };
        }
        out
    }

    fn look(uia: &IUIAutomation, wait: Duration, out: &mut String) {
        if let Ok(two) = uia.cast::<IUIAutomation2>() {
            // SAFETY: plain setters: a window that does not answer costs a second at most.
            unsafe {
                let _ = two.SetConnectionTimeout(1000);
                let _ = two.SetTransactionTimeout(2000);
            }
        }
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        let (root, all, walker) = unsafe {
            match (uia.GetRootElement(), uia.CreateTrueCondition(), uia.ControlViewWalker()) {
                (Ok(r), Ok(a), Ok(w)) => (r, a, w),
                _ => {
                    let _ = writeln!(out, "UI Automation: no desktop");
                    return;
                }
            }
        };
        let _ = writeln!(
            out,
            "looking for {} s for a notification banner and the notification centre (Win+N)",
            wait.as_secs()
        );
        let started = Instant::now();
        let mut seen: Vec<&'static str> = Vec::new();
        let mut last;
        loop {
            let now = tops(&root, &all);
            for t in &now {
                let Some(kind) = window_kind(&t.name, &t.class, &t.exe) else {
                    continue;
                };
                if seen.contains(&kind) || t.offscreen {
                    continue;
                }
                seen.push(kind);
                std::thread::sleep(SETTLE);
                let _ = writeln!(
                    out,
                    "\nfound {kind}: {} | {} | class={:?} | after {} ms",
                    mask(&t.name),
                    t.exe,
                    t.class,
                    started.elapsed().as_millis()
                );
                let mut tally = Tally::default();
                dump(&walker, &t.el, 0, out, &mut tally);
                let _ = writeln!(
                    out,
                    "summary {kind}: {} elements | edits {} (writable {}) | buttons {} (invoke {})",
                    tally.nodes, tally.edits, tally.writable_edits, tally.buttons, tally.invokable_buttons
                );
            }
            last = now;
            if seen.len() == 2 || started.elapsed() >= wait {
                break;
            }
            std::thread::sleep(POLL);
        }
        for kind in ["banner", "centre"] {
            if !seen.contains(&kind) {
                let _ = writeln!(out, "\nno {kind} seen in {} s", wait.as_secs());
            }
        }
        // The shell's windows at the end, to tell a banner Windows names
        // otherwise from no banner at all.
        let _ = writeln!(out, "\nshell windows:");
        for t in last
            .iter()
            .filter(|t| is_shell(&t.exe) || t.class == "Windows.UI.Core.CoreWindow")
        {
            let name = if is_shell(&t.exe) {
                format!("{:?}", t.name.chars().take(super::NAME_CHARS).collect::<String>())
            } else {
                mask(&t.name)
            };
            let _ = writeln!(out, "  {} | class={:?} | {name} | offscreen={}", t.exe, t.class, t.offscreen);
        }
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: a key this module opened, closed once.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn open(parent: HKEY, path: &str) -> Option<Key> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let mut key = HKEY::default();
        // SAFETY: `key` is written by the call and owned (closed) by `Key`.
        let r = unsafe { RegOpenKeyExW(parent, PCWSTR(wide.as_ptr()), Some(0), KEY_READ, &mut key) };
        (r == ERROR_SUCCESS).then_some(Key(key))
    }

    fn subkeys(key: &Key) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..4096u32 {
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` holds `len` UTF-16 units; the call writes at most that.
            let r = unsafe { RegEnumKeyExW(key.0, i, Some(PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
            if r != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..len as usize]));
        }
        out
    }

    /// The app under `sub` has `LastUsedTimeStop` = 0.
    fn stop_is_zero(key: &Key, sub: &str) -> bool {
        let wide: Vec<u16> = sub.encode_utf16().chain(Some(0)).collect();
        let mut v: u64 = 1;
        let mut size = 8u32;
        // SAFETY: a REG_QWORD read into 8 bytes.
        let r = unsafe {
            RegGetValueW(
                key.0,
                PCWSTR(wide.as_ptr()),
                w!("LastUsedTimeStop"),
                RRF_RT_REG_QWORD,
                None,
                Some(&mut v as *mut u64 as *mut core::ffi::c_void),
                Some(&mut size),
            )
        };
        r == ERROR_SUCCESS && v == 0
    }

    /// How many apps a capability key lists, and whether one has `LastUsedTimeStop` = 0.
    fn apps_of(key: &Key) -> (usize, bool) {
        let (mut count, mut zero) = (0, false);
        for sub in subkeys(key) {
            if sub == "NonPackaged" {
                if let Some(np) = open(key.0, "NonPackaged") {
                    for program in subkeys(&np) {
                        count += 1;
                        zero |= stop_is_zero(&np, &program);
                    }
                }
            } else {
                count += 1;
                zero |= stop_is_zero(key, &sub);
            }
        }
        (count, zero)
    }

    pub fn capture_consent() -> Option<Vec<ConsentKey>> {
        let store = open(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore",
        )?;
        Some(
            subkeys(&store)
                .into_iter()
                .map(|name| {
                    let capture = is_capture_key(&name)
                        .then(|| open(store.0, &name).map(|k| apps_of(&k)))
                        .flatten();
                    ConsentKey { name, capture }
                })
                .collect(),
        )
    }
}

#[cfg(not(windows))]
mod imp {
    use std::time::Duration;

    use super::ConsentKey;

    pub fn toast_ui(_wait: Duration) -> String {
        "unsupported (Windows only)\n".into()
    }

    pub fn capture_consent() -> Option<Vec<ConsentKey>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_masked_but_windows_own_words() {
        assert_eq!(mask("Responder"), "\"Responder\"");
        assert_eq!(mask(" reply "), "\"reply\"");
        assert_eq!(mask("Ana: ¿cenamos a las 9?"), "\"xxx: *xxxxxxx x xxx 9?\"(22)");
        assert_eq!(mask("📷 Foto"), "\"* xxxx\"(6)");
        assert_eq!(mask(""), "\"\"");
        let long = "a".repeat(100);
        assert_eq!(mask(&long), format!("\"{}\"(100)", "x".repeat(40)));
    }

    #[test]
    fn banners_and_the_centre_are_told_apart_only_in_the_shell() {
        let core = "Windows.UI.Core.CoreWindow";
        assert_eq!(
            window_kind("Nueva notificación", core, "ShellExperienceHost.exe"),
            Some("banner")
        );
        assert_eq!(
            window_kind("New notification", "", r"C:\Windows\SystemApps\x\ShellExperienceHost.exe"),
            Some("banner")
        );
        assert_eq!(
            window_kind("Notificació nova", core, "ShellExperienceHost.exe"),
            Some("banner")
        );
        assert_eq!(
            window_kind("Centro de notificaciones", core, "ShellExperienceHost.exe"),
            Some("centre")
        );
        assert_eq!(window_kind("Action center", core, "ShellExperienceHost.exe"), Some("centre"));
        assert_eq!(window_kind("Inicio", core, "StartMenuExperienceHost.exe"), None);
        // An app's own window that talks about notifications is not one.
        assert_eq!(
            window_kind("Notification settings - Chrome", "Chrome_WidgetWin_1", "chrome.exe"),
            None
        );
    }

    #[test]
    fn control_types_have_names() {
        assert_eq!(control_type_name(50000), "Button");
        assert_eq!(control_type_name(50004), "Edit");
        assert_eq!(control_type_name(50033), "Pane");
        assert_eq!(control_type_name(50040), "AppBar");
        assert_eq!(control_type_name(50041), "Type50041");
        assert_eq!(control_type_name(0), "Type0");
        assert!(is_capture_key("graphicsCaptureProgrammatic"));
        assert!(is_capture_key("graphicsCaptureWithoutBorder"));
        assert!(!is_capture_key("webcam"));
    }
}
