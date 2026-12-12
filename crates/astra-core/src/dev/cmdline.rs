//! Command lines and paths as Windows and Linux write them.

/// Splits a Windows command line the way the C runtime does for `argv`
/// (CommandLineToArgvW's rules): spaces and tabs separate arguments outside
/// quotes; `2n` backslashes before a quote are `n` backslashes and the quote
/// toggles quoting, `2n+1` are `n` and a literal quote; other backslashes are
/// literal. The first argument (the program) takes backslashes literally.
/// <https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments>
pub fn split_windows(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = line.chars().peekable();
    // The program name: up to the first space, or between quotes.
    while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
        chars.next();
    }
    if chars.peek().is_none() {
        return args;
    }
    let mut first = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        for c in chars.by_ref() {
            if c == '"' {
                break;
            }
            first.push(c);
        }
    }
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '\t' {
            break;
        }
        first.push(c);
        chars.next();
    }
    args.push(first);

    let mut current = String::new();
    let mut in_arg = false;
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' if !quoted => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '\\' => {
                let mut n = 1;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    n += 1;
                }
                in_arg = true;
                if chars.peek() == Some(&'"') {
                    current.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        chars.next();
                        current.push('"');
                    }
                } else {
                    current.extend(std::iter::repeat_n('\\', n));
                }
            }
            '"' => {
                in_arg = true;
                // "" inside quotes is a literal quote (the CRT since 2008).
                if quoted && chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    quoted = !quoted;
                }
            }
            c => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    args
}

/// A path's parts, whichever separator it uses.
pub fn parts(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

/// The last part of a path ("node.exe").
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The program's name in lower case, without `.exe`/`.cmd`/`.bat`/`.js`/…:
/// `C:\Program Files\nodejs\node.exe` → `node`.
pub fn stem(path: &str) -> String {
    let name = file_name(path).to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".ps1", ".js", ".cjs", ".mjs", ".py"] {
        if let Some(s) = name.strip_suffix(ext) {
            return s.to_string();
        }
    }
    name
}

/// The program's name as written, without its extension:
/// `C:\dev\shop\bin\Debug\net8.0\Shop.exe` → `Shop`.
pub fn bare_name(path: &str) -> &str {
    let name = file_name(path);
    match name.rfind('.') {
        Some(i) if i > 0 && name[i..].len() <= 5 && name[i + 1..].chars().all(|c| c.is_ascii_alphanumeric()) => &name[..i],
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_lines_split_like_argv() {
        // npm as Windows starts it (Task Manager's "Command line" column).
        let npm = r#""C:\Program Files\nodejs\node.exe" "C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js" run build"#;
        assert_eq!(
            split_windows(npm),
            vec![
                r"C:\Program Files\nodejs\node.exe",
                r"C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js",
                "run",
                "build"
            ]
        );
        assert_eq!(
            split_windows(r"cargo.exe  build --release"),
            vec!["cargo.exe", "build", "--release"]
        );
        // The documented examples (Microsoft's table).
        assert_eq!(split_windows(r#"x "a b c" d e"#), vec!["x", "a b c", "d", "e"]);
        assert_eq!(split_windows(r#"x "ab\"c" "\\" d"#), vec!["x", "ab\"c", "\\", "d"]);
        assert_eq!(split_windows(r#"x a\\\b d"e f"g h"#), vec!["x", r"a\\\b", "de fg", "h"]);
        assert_eq!(split_windows(r#"x a\\\"b c d"#), vec!["x", "a\\\"b", "c", "d"]);
        assert_eq!(split_windows(r#"x a\\\\"b c" d e"#), vec!["x", r"a\\b c", "d", "e"]);
        assert!(split_windows("   ").is_empty());
    }

    #[test]
    fn names_of_programs() {
        assert_eq!(stem(r"C:\Program Files\nodejs\node.exe"), "node");
        assert_eq!(stem("/usr/bin/python3.12"), "python3.12");
        assert_eq!(file_name(r"C:\dev\astra\target\debug\astra.exe"), "astra.exe");
        assert_eq!(parts(r"C:\dev\x/y"), vec!["C:", "dev", "x", "y"]);
        assert_eq!(bare_name(r"C:\dev\shop\bin\Debug\net8.0\Shop.exe"), "Shop");
        assert_eq!(bare_name("/home/jose/x/target/debug/astra"), "astra");
        assert_eq!(bare_name("demo-0.0.1.jar"), "demo-0.0.1");
    }
}
