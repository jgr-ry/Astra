//! What a release must get right that no other test sees: one version
//! everywhere, the licence the installer shows, the open-source list complete
//! for what is shipped, and the update key the same in both places.

use std::collections::BTreeSet;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(rel: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{rel}")).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn one_version_everywhere() {
    let pkg: serde_json::Value = serde_json::from_str(&read("package.json")).unwrap();
    assert_eq!(pkg["version"], env!("CARGO_PKG_VERSION"), "package.json and Cargo.toml");
    let lock: serde_json::Value = serde_json::from_str(&read("package-lock.json")).unwrap();
    assert_eq!(
        lock["version"],
        env!("CARGO_PKG_VERSION"),
        "package-lock.json (npm install --package-lock-only)"
    );
}

#[test]
fn the_installer_shows_astras_licence() {
    let bytes = std::fs::read(format!("{ROOT}/crates/astra-app/bundle/LICENSE.txt")).unwrap();
    assert_eq!(&bytes[..2], b"\xff\xfe", "UTF-16 with a BOM, for NSIS");
    let units: Vec<u16> = bytes[2..].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let shown = String::from_utf16(&units).unwrap().replace("\r\n", "\n");
    assert_eq!(shown, read("LICENSE").replace("\r\n", "\n"), "run tools/release/licenses.py");
    assert!(shown.contains("JoseGR"));
}

/// Every crate in Cargo.lock is either listed with its licence or listed as
/// not shipped; nothing listed is gone. (tools/release/licenses.py)
#[test]
fn the_open_source_list_matches_the_dependencies() {
    let lock = read("Cargo.lock");
    let mut locked = BTreeSet::new();
    let (mut name, mut version) = (String::new(), String::new());
    for line in lock.lines().chain(std::iter::once("[[package]]")) {
        if line == "[[package]]" {
            if !name.is_empty() && !name.starts_with("astra-") {
                locked.insert(format!("{name} {version}"));
            }
            name.clear();
            version.clear();
        } else if let Some(v) = line.strip_prefix("name = ") {
            name = v.trim_matches('"').to_string();
        } else if let Some(v) = line.strip_prefix("version = ") {
            version = v.trim_matches('"').to_string();
        }
    }
    let list = crate::settings::OPEN_SOURCE;
    let mut listed = BTreeSet::new();
    for line in list.lines() {
        let entry = line.strip_prefix("- ").or_else(|| line.strip_prefix("~ "));
        let Some(entry) = entry else { continue };
        let words: Vec<&str> = entry.split(' ').collect();
        if words.len() >= 2 && !words[0].starts_with("npm:") && words[0] != "Coucou" && !entry.contains(" — ") {
            listed.insert(format!("{} {}", words[0], words[1]));
        } else if let Some((head, _)) = entry.split_once(" — ") {
            let mut w = head.split(' ');
            if let (Some(n), Some(v)) = (w.next(), w.next()) {
                if !n.starts_with("npm:") && n != "Coucou" {
                    listed.insert(format!("{n} {v}"));
                }
            }
        }
    }
    let missing: Vec<_> = locked.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "not in the open-source list (run tools/release/licenses.py): {missing:?}"
    );
    // The list's own lines: only crates that are still dependencies.
    let gone: Vec<_> = listed
        .iter()
        .filter(|e| {
            !locked.contains(*e) && !e.starts_with("NSIS") && !e.starts_with("nsis_tauri_utils") && !e.starts_with("Microsoft")
        })
        .collect();
    assert!(gone.is_empty(), "listed but no longer a dependency: {gone:?}");
    // What the page itself is built with.
    let pkg: serde_json::Value = serde_json::from_str(&read("package.json")).unwrap();
    for dep in pkg["dependencies"].as_object().unwrap().keys() {
        assert!(
            list.contains(&format!("- npm:{dep} ")),
            "npm:{dep} not in the open-source list"
        );
    }
}

/// The public key the build checks (tauri.conf.json) is the one updates are
/// signed for (updater.json): `tauri build` refuses to sign otherwise.
#[test]
fn the_update_key_is_the_same_in_both_places() {
    let conf: serde_json::Value = serde_json::from_str(&read("crates/astra-app/tauri.conf.json")).unwrap();
    let upd: serde_json::Value =
        serde_json::from_str(read("crates/astra-app/updater.json").trim_start_matches('\u{feff}')).unwrap();
    assert_eq!(conf["plugins"]["updater"]["pubkey"], upd["pubkey"]);
    let endpoint = upd["endpoint"].as_str().unwrap_or("");
    assert!(
        endpoint.is_empty() || endpoint == "https://github.com/jgr-ry/Astra/releases/latest/download/latest.json",
        "{endpoint}"
    );
}
