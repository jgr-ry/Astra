//! «Añadir al PATH»: ASTRA's `bin` folder (where `astra run` lives) in the
//! user's own PATH (`HKCU\Environment\Path`), so `astra run …` works in any
//! new terminal. Only ever appended; the rest of the value is kept as it was.

/// Longest PATH value ASTRA will touch: past it something is odd (Windows
/// itself caps an environment variable at 32 767 characters).
pub const MAX_PATH_VALUE: usize = 30_000;

fn same_dir(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_ascii_lowercase();
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// Whether `dir` is among the folders of a PATH value (`;`-separated, case
/// and a trailing backslash aside).
pub fn contains(path: &str, dir: &str) -> bool {
    path.split(';').any(|p| same_dir(p, dir))
}

/// The value with `dir` added at the end, or None when it is already there,
/// when the folder has a `;` in it (it would split), or when the value is
/// too long to be trusted.
pub fn with_dir(path: &str, dir: &str) -> Option<String> {
    if dir.contains(';') || dir.trim().is_empty() || contains(path, dir) || path.len() > MAX_PATH_VALUE {
        return None;
    }
    let trimmed = path.trim_end_matches(';');
    Some(if trimmed.is_empty() {
        dir.to_string()
    } else {
        format!("{trimmed};{dir}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_is_appended_once() {
        let dir = r"C:\Users\jose\AppData\Local\ASTRA\bin";
        let path = r"%USERPROFILE%\.cargo\bin;C:\Users\jose\AppData\Local\Microsoft\WindowsApps;";
        assert_eq!(
            with_dir(path, dir).unwrap(),
            format!(r"%USERPROFILE%\.cargo\bin;C:\Users\jose\AppData\Local\Microsoft\WindowsApps;{dir}")
        );
        assert_eq!(with_dir("", dir).unwrap(), dir);
        // Already there (another case, a trailing backslash, quotes).
        assert!(with_dir(r#"C:\x;"c:\users\jose\appdata\local\astra\bin\""#, dir).is_none());
        assert!(contains(r"C:\x;C:\Users\jose\AppData\Local\ASTRA\bin\", dir));
        assert!(!contains(r"C:\x;C:\Users\jose\AppData\Local\ASTRA", dir));
        assert!(with_dir(path, r"C:\a;b").is_none());
        assert!(with_dir(&"x".repeat(MAX_PATH_VALUE + 1), dir).is_none());
    }
}
