//! Terminal output as text: colours and cursor moves taken out, and a stream
//! of bytes cut into the pieces a terminal would show as lines.
//!
//! Escape sequences per ECMA-48 (CSI `ESC [ … final byte 0x40–0x7E`, OSC
//! `ESC ] … BEL | ESC \`), which is what cargo, tsc, eslint, vite and pytest
//! print when asked for colours.

/// The text without escape sequences or other control characters (tabs kept).
pub fn strip(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.peek() {
                Some('[') => {
                    chars.next();
                    // Parameters and intermediates, up to the final byte.
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // Up to BEL or ST (ESC \).
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' {
                            break;
                        }
                        if c == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                // A two-character sequence (ESC 7, ESC =…).
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Cuts terminal output into lines as they complete: at `\n`, and at `\r`
/// (cargo's progress bar rewrites its line with `\r`, and the message that
/// follows it shares that "line"). What is left waits for the next chunk.
#[derive(Debug, Default)]
pub struct Lines {
    pending: String,
}

/// Longest piece kept for one line: a minified bundle printed whole is cut.
pub const MAX_LINE: usize = 4096;

impl Lines {
    /// The complete pieces in `chunk`, escape sequences and all.
    pub fn push(&mut self, chunk: &str) -> Vec<String> {
        let mut out = Vec::new();
        for c in chunk.chars() {
            if c == '\n' || c == '\r' {
                out.push(std::mem::take(&mut self.pending));
            } else if self.pending.len() < MAX_LINE {
                self.pending.push(c);
            }
        }
        out
    }

    /// What is left at the end of the output.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.pending);
        (!rest.is_empty()).then_some(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_cursor_moves_go() {
        // From cargo's coloured output (fixtures/dev/cargo-color.txt).
        let raw = "\u{1b}[1m\u{1b}[91merror[E0425]\u{1b}[0m\u{1b}[1m: cannot find value `y` in this scope\u{1b}[0m";
        assert_eq!(strip(raw), "error[E0425]: cannot find value `y` in this scope");
        assert_eq!(strip("\u{1b}[K\tok"), "\tok");
        // A hyperlink (OSC 8) keeps only its text.
        assert_eq!(strip("\u{1b}]8;;file:///a.rs\u{1b}\\a.rs\u{1b}]8;;\u{7}"), "a.rs");
    }

    #[test]
    fn progress_rewrites_split_into_lines() {
        let mut l = Lines::default();
        let a = l.push("    Building [=>  ] 1/3: a\r\u{1b}[Kerror: x\n  --> src/a");
        assert_eq!(a.len(), 2);
        assert_eq!(strip(&a[1]), "error: x");
        assert_eq!(l.push(".rs:1:2\n"), vec!["  --> src/a.rs:1:2".to_string()]);
        assert!(l.finish().is_none());
        l.push("tail");
        assert_eq!(l.finish().as_deref(), Some("tail"));
    }
}
