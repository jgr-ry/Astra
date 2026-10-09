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

/// `a` is a later version than `b`, by semantic versioning: "0.10.0" >
/// "0.9.3", and a pre-release comes before its release ("0.3.0-beta.2" >
/// "0.3.0-beta.1", "0.3.0" > "0.3.0-beta.2"). Build metadata (`+…`) is ignored.
pub fn newer(a: &str, b: &str) -> bool {
    compare(a, b) == std::cmp::Ordering::Greater
}

fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let split = |v: &str| -> (Vec<u64>, Option<String>) {
        let v = v.trim().trim_start_matches('v');
        let v = v.split('+').next().unwrap_or("");
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (v, None),
        };
        (core.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect(), pre)
    };
    let ((ca, pa), (cb, pb)) = (split(a), split(b));
    for i in 0..ca.len().max(cb.len()) {
        let (x, y) = (ca.get(i).copied().unwrap_or(0), cb.get(i).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let (ia, ib): (Vec<&str>, Vec<&str>) = (pa.split('.').collect(), pb.split('.').collect());
            for i in 0..ia.len().max(ib.len()) {
                let ord = match (ia.get(i), ib.get(i)) {
                    (Some(x), Some(y)) => match (x.parse::<u64>(), y.parse::<u64>()) {
                        (Ok(x), Ok(y)) => x.cmp(&y),
                        // Numeric identifiers come before alphanumeric ones.
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => x.cmp(y),
                    },
                    (None, Some(_)) => Ordering::Less,
                    (Some(_), None) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            Ordering::Equal
        }
    }
}

/// The catalogue key of a version's news: `whatsNew.v0_3_0_beta_1.1`, `.2`…
pub fn news_key(version: &str) -> String {
    let id: String = version
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("whatsNew.v{id}")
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

    #[test]
    fn betas_come_in_order_and_before_their_release() {
        let order = [
            "0.2.0",
            "0.3.0-beta.1",
            "0.3.0-beta.2",
            "0.3.0-beta.10",
            "0.3.0-rc.1",
            "0.3.0",
            "0.3.1",
        ];
        for w in order.windows(2) {
            assert!(newer(w[1], w[0]) && !newer(w[0], w[1]), "{} > {}", w[1], w[0]);
        }
        assert!(!newer("0.3.0-beta.1", "0.3.0-beta.1"));
        assert!(!newer("0.3.0+build.5", "0.3.0"));
        // A beta after another of the same release is announced.
        assert_eq!(
            announce(Some("0.3.0-beta.1"), "0.3.0-beta.2", true).as_deref(),
            Some("0.3.0-beta.2")
        );
        assert_eq!(news_key("0.3.0-beta.1"), "whatsNew.v0_3_0_beta_1");
        assert_eq!(news_key("0.2.0"), "whatsNew.v0_2_0");
    }
}
