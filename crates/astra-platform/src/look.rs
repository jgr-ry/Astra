//! What the system says about how things should look, for the accessibility
//! and appearance settings that follow it: the text scale (Settings →
//! Accessibility → Text size), high contrast (a contrast theme is on),
//! transparency effects, and the accent colour.
//!
//! Windows: `Windows.UI.ViewManagement.UISettings` / `AccessibilitySettings`
//! (WinRT, work without package identity), with their change events so a
//! change made in Windows Settings reaches ASTRA at once. Elsewhere: defaults.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemLook {
    /// Windows' text size, 1.0–2.25 (1.0 = 100 %).
    pub text_scale: f64,
    /// A high-contrast theme is active.
    pub high_contrast: bool,
    /// Transparency effects are on (off: the user asked for opaque surfaces).
    pub transparency: bool,
    /// The accent colour as `#rrggbb`, when the system has one.
    pub accent: Option<String>,
    /// Apps use the light theme (Settings → Personalisation → Colours).
    pub light_theme: bool,
}

impl Default for SystemLook {
    fn default() -> Self {
        SystemLook {
            text_scale: 1.0,
            high_contrast: false,
            transparency: true,
            accent: None,
            light_theme: false,
        }
    }
}

pub use imp::{system_look, watch_look};

#[cfg(windows)]
mod imp {
    use super::SystemLook;
    use std::sync::OnceLock;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::ViewManagement::{AccessibilitySettings, UIColorType, UISettings};

    /// Kept alive for their events (a dropped `UISettings` stops reporting).
    static WATCHED: OnceLock<(UISettings, AccessibilitySettings)> = OnceLock::new();

    pub fn system_look() -> SystemLook {
        let mut look = SystemLook::default();
        if let Ok(ui) = UISettings::new() {
            if let Ok(scale) = ui.TextScaleFactor() {
                if scale.is_finite() && (1.0..=3.0).contains(&scale) {
                    look.text_scale = scale;
                }
            }
            if let Ok(on) = ui.AdvancedEffectsEnabled() {
                look.transparency = on;
            }
            if let Ok(c) = ui.GetColorValue(UIColorType::Accent) {
                look.accent = Some(format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B));
            }
            // The app background is white with the light theme, black with the
            // dark one: the documented way to tell them apart.
            if let Ok(c) = ui.GetColorValue(UIColorType::Background) {
                look.light_theme = u32::from(c.R) + u32::from(c.G) + u32::from(c.B) > 3 * 128;
            }
        }
        if let Ok(a) = AccessibilitySettings::new() {
            if let Ok(hc) = a.HighContrast() {
                look.high_contrast = hc;
            }
        }
        look
    }

    /// Calls `changed` (on a system thread) whenever any of it changes.
    pub fn watch_look(changed: fn()) {
        let (Ok(ui), Ok(a)) = (UISettings::new(), AccessibilitySettings::new()) else {
            return;
        };
        let tell = move || {
            changed();
            Ok(())
        };
        let _ = ui.TextScaleFactorChanged(&TypedEventHandler::new(move |_, _| tell()));
        let _ = ui.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| tell()));
        let _ = ui.ColorValuesChanged(&TypedEventHandler::new(move |_, _| tell()));
        let _ = a.HighContrastChanged(&TypedEventHandler::new(move |_, _| tell()));
        let _ = WATCHED.set((ui, a));
    }
}

#[cfg(not(windows))]
mod imp {
    use super::SystemLook;

    pub fn system_look() -> SystemLook {
        SystemLook::default()
    }

    pub fn watch_look(_changed: fn()) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_default_is_a_plain_system() {
        let l = super::SystemLook::default();
        assert_eq!(l.text_scale, 1.0);
        assert!(!l.high_contrast && l.transparency && l.accent.is_none() && !l.light_theme);
    }
}
