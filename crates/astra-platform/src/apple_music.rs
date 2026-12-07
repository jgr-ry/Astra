//! Apple Music for Windows' Favorite button, through UI Automation
//! (`astra_core::apple_music` says why and how it is picked). Read and
//! pressed on a thread of its own with COM; nothing is focused, nothing is
//! brought to the front, no key is sent. Windows only; elsewhere there is
//! no Apple Music app.

/// What the app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Favorite {
    /// No Apple Music window (not running, or only in the tray).
    NotRunning,
    /// A window, but no Favorite button found in it.
    NotFound,
    /// The button: whether the song is a favourite (`None`: it does not say).
    Found(Option<bool>),
}

/// The Favorite button's state now.
pub fn favorite() -> Favorite {
    imp::run(false)
}

/// Presses the Favorite button; what it shows after.
pub fn press_favorite() -> Favorite {
    imp::run(true)
}

#[cfg(windows)]
mod imp {
    use std::time::Duration;

    use astra_core::apple_music::{self, Element};
    use windows::core::{Interface, BSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationInvokePattern,
        IUIAutomationTogglePattern, IUIAutomationTreeWalker, ToggleState_On, TreeScope_Children, UIA_ButtonControlTypeId,
        UIA_CheckBoxControlTypeId, UIA_InvokePatternId, UIA_TogglePatternId,
    };

    use super::Favorite;

    /// Elements looked at to find the playback bar in a window.
    const FIND_BUDGET: usize = 4000;
    /// Elements read in the bar (or, without one, in a mini player).
    const READ_BUDGET: usize = 600;
    /// The app redraws the button after a press.
    const SETTLE: Duration = Duration::from_millis(350);

    fn text(r: windows::core::Result<BSTR>) -> String {
        r.map(|b| b.to_string()).unwrap_or_default()
    }

    pub fn run(press: bool) -> Favorite {
        std::thread::Builder::new()
            .name("astra-apple-music".into())
            .spawn(move || {
                // SAFETY: COM for this thread, released at the end.
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                // SAFETY: an in-process COM object, used on this thread only.
                let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok();
                let r = uia.map_or(Favorite::NotRunning, |u| look(&u, press));
                if com {
                    // SAFETY: paired with the initialisation above.
                    unsafe { CoUninitialize() };
                }
                r
            })
            .ok()
            .and_then(|t| t.join().ok())
            .unwrap_or(Favorite::NotRunning)
    }

    /// Apple Music's top-level windows (its process's).
    fn windows(uia: &IUIAutomation) -> Vec<IUIAutomationElement> {
        let mut out = Vec::new();
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            let (Ok(root), Ok(all)) = (uia.GetRootElement(), uia.CreateTrueCondition()) else {
                return out;
            };
            let Ok(found) = root.FindAll(TreeScope_Children, &all) else {
                return out;
            };
            for i in 0..found.Length().unwrap_or(0).min(500) {
                let Ok(el) = found.GetElement(i) else { continue };
                let pid = el.CurrentProcessId().unwrap_or(0) as u32;
                let exe = crate::audio::exe_of(pid).unwrap_or_default();
                let file = exe.rsplit(['\\', '/']).next().unwrap_or_default();
                if file.eq_ignore_ascii_case(apple_music::EXE) {
                    out.push(el);
                }
            }
        }
        out
    }

    /// The first element (breadth first) whose AutomationId is `id`.
    fn find(walker: &IUIAutomationTreeWalker, root: &IUIAutomationElement, id: &str) -> Option<IUIAutomationElement> {
        let mut queue = std::collections::VecDeque::from([root.clone()]);
        let mut seen = 0;
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            while let Some(el) = queue.pop_front() {
                seen += 1;
                if seen > FIND_BUDGET {
                    return None;
                }
                if text(el.CurrentAutomationId()) == id {
                    return Some(el);
                }
                let mut child = walker.GetFirstChildElement(&el).ok();
                while let Some(c) = child {
                    child = walker.GetNextSiblingElement(&c).ok();
                    queue.push_back(c);
                }
            }
        }
        None
    }

    /// Every element under `root` (depth first, in tree order), as the core
    /// reads them; patterns asked only of buttons and check boxes.
    fn read(walker: &IUIAutomationTreeWalker, root: &IUIAutomationElement) -> Vec<(IUIAutomationElement, Element)> {
        let mut out = Vec::new();
        let mut stack = vec![root.clone()];
        // SAFETY: COM calls on live objects of this thread; every result is checked.
        unsafe {
            while let Some(el) = stack.pop() {
                if out.len() >= READ_BUDGET {
                    break;
                }
                let kind = el.CurrentControlType().map(|t| t.0).unwrap_or(0);
                let pressable = kind == UIA_ButtonControlTypeId.0 || kind == UIA_CheckBoxControlTypeId.0;
                let toggle = if pressable {
                    el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .ok()
                        .and_then(|p| p.CurrentToggleState().ok())
                        .map(|s| s == ToggleState_On)
                } else {
                    None
                };
                let invoke = pressable
                    && el
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .is_ok();
                let e = Element {
                    automation_id: text(el.CurrentAutomationId()),
                    name: text(el.CurrentName()),
                    toggle,
                    invoke,
                };
                // Children pushed in reverse, so they come off in order.
                let mut kids = Vec::new();
                let mut child = walker.GetFirstChildElement(&el).ok();
                while let Some(c) = child {
                    child = walker.GetNextSiblingElement(&c).ok();
                    kids.push(c);
                }
                stack.extend(kids.into_iter().rev());
                out.push((el, e));
            }
        }
        out
    }

    fn look(uia: &IUIAutomation, press: bool) -> Favorite {
        if let Ok(two) = uia.cast::<IUIAutomation2>() {
            // SAFETY: plain setters: a window that does not answer costs a second or two at most.
            unsafe {
                let _ = two.SetConnectionTimeout(1000);
                let _ = two.SetTransactionTimeout(2000);
            }
        }
        // SAFETY: a plain getter.
        let Ok(walker) = (unsafe { uia.ControlViewWalker() }) else {
            return Favorite::NotRunning;
        };
        let windows = windows(uia);
        if windows.is_empty() {
            return Favorite::NotRunning;
        }
        for w in &windows {
            // The main window's playback bar; a mini player has none: all of it.
            let scope = find(&walker, w, apple_music::TRANSPORT_BAR).unwrap_or_else(|| w.clone());
            let found = read(&walker, &scope);
            let list: Vec<Element> = found.iter().map(|(_, e)| e.clone()).collect();
            let Some((i, state)) = apple_music::pick(&list) else {
                continue;
            };
            if !press {
                return Favorite::Found(state);
            }
            let (el, e) = &found[i];
            // SAFETY: COM calls on a live element of this thread; every result is checked.
            let pressed = unsafe {
                if e.toggle.is_some() {
                    el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .and_then(|p| p.Toggle())
                        .is_ok()
                } else {
                    el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .and_then(|p| p.Invoke())
                        .is_ok()
                }
            };
            if !pressed {
                return Favorite::NotFound;
            }
            std::thread::sleep(SETTLE);
            // The same element, read again (its toggle, or its new name).
            // SAFETY: as above.
            let after = unsafe {
                Element {
                    automation_id: text(el.CurrentAutomationId()),
                    name: text(el.CurrentName()),
                    toggle: el
                        .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .ok()
                        .and_then(|p| p.CurrentToggleState().ok())
                        .map(|s| s == ToggleState_On),
                    invoke: e.invoke,
                }
            };
            return Favorite::Found(apple_music::state_of(&after).or(state.map(|s| !s)));
        }
        Favorite::NotFound
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Favorite;

    pub fn run(_press: bool) -> Favorite {
        Favorite::NotRunning
    }
}
