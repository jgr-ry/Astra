//! "What's new" after an update (ADR 0015): which version to tell the user
//! about, from the last one they saw (`state/version.json`). Pure; the app
//! reads and writes the file.

/// The version to announce now, if any: this one when the user last saw an
/// older one — or saw none, but ASTRA was already set up here (0.1, which did
/// not keep track). A fresh install announces nothing.
pub fn announce(seen: Option<&str>, current: &str, already_set_up: bool) -> Option<String> {
    match seen {
        Some(s) if s == current => None,
        Some(s) if newer(current, s) => Some(current.to_string()),
        // Seen a newer one (a downgrade): nothing to say.
        Some(_) => None,
        None if already_set_up => Some(current.to_string()),
        None => None,
    }
}

/// `a` is a later version than `b` ("0.10.0" > "0.9.3"; anything after a
/// `-` or `+` ignored).
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> {
        v.split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect()
    };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_is_announced_once() {
        assert_eq!(announce(Some("0.1.0"), "0.2.0", true).as_deref(), Some("0.2.0"));
        assert_eq!(announce(Some("0.2.0"), "0.2.0", true), None);
        // From 0.1 (it kept no track): ASTRA was set up already.
        assert_eq!(announce(None, "0.2.0", true).as_deref(), Some("0.2.0"));
        // A fresh install has nothing new to tell.
        assert_eq!(announce(None, "0.2.0", false), None);
        // Going back to an older version says nothing.
        assert_eq!(announce(Some("0.3.0"), "0.2.0", true), None);
        assert!(newer("0.10.0", "0.9.3") && newer("1.0", "0.99.99") && !newer("0.2.0", "0.2.0") && newer("0.2.1-beta", "0.2.0"));
    }
}
