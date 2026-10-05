//! Global shortcuts as text ("Ctrl+Alt+Space") ⇄ Win32 modifiers and virtual keys.
//! Pure, so it is tested on any machine.

/// MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

/// Parses "Ctrl+Alt+Space", "Win+Shift+K", "Ctrl+F9"… into (modifiers, virtual key).
/// At least one modifier is required (a bare key would steal normal typing),
/// except for F13–F24.
pub fn parse_shortcut(text: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(vk(other)?);
            }
        }
    }
    let key = key?;
    let high_function = (0x7C..=0x87).contains(&key);
    (mods != 0 || high_function).then_some((mods, key))
}

fn vk(name: &str) -> Option<u32> {
    let b = name.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_alphanumeric()) {
        return Some(b[0].to_ascii_uppercase() as u32);
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then(|| 0x70 + n - 1);
    }
    Some(match name {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "backspace" => 0x08,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "," => 0xBC,
        "." => 0xBE,
        "-" => 0xBD,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_parse() {
        assert_eq!(parse_shortcut("Ctrl+Alt+Space"), Some((MOD_CONTROL | MOD_ALT, 0x20)));
        assert_eq!(parse_shortcut("win + shift + k"), Some((MOD_WIN | MOD_SHIFT, b'K' as u32)));
        assert_eq!(parse_shortcut("Ctrl+F9"), Some((MOD_CONTROL, 0x78)));
        assert_eq!(parse_shortcut("F13"), Some((0, 0x7C)));
    }

    #[test]
    fn bare_keys_and_nonsense_are_refused() {
        assert_eq!(parse_shortcut("Space"), None);
        assert_eq!(parse_shortcut("Ctrl+Alt"), None);
        assert_eq!(parse_shortcut("Ctrl+A+B"), None);
        assert_eq!(parse_shortcut("Ctrl+Hyper"), None);
    }
}
