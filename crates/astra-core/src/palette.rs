//! What the command palette finds without an AI: the installed apps worth
//! listing, and the pages of Windows Settings it can open. Pure: the app
//! lists the apps (astra-platform `desktop::apps`, the Start menu's own list
//! on Windows, the applications menu on Linux) and opens what is chosen.

use crate::actions::{normalize, App};

/// The Windows Settings pages the palette offers: an id, and the
/// `ms-settings:` page it opens (Microsoft's documented page ids). The words
/// for each are `palette.windowsSettings.<id>` (its name) and
/// `palette.windowsKeywords.<id>` (what else finds it) in every catalogue.
/// Only these are ever opened: the page names an id, never a link.
pub const WINDOWS_SETTINGS: &[(&str, &str)] = &[
    ("bluetooth", "ms-settings:bluetooth"),
    ("wifi", "ms-settings:network-wifi"),
    ("network", "ms-settings:network-status"),
    ("airplane", "ms-settings:network-airplanemode"),
    ("vpn", "ms-settings:network-vpn"),
    ("proxy", "ms-settings:network-proxy"),
    ("display", "ms-settings:display"),
    ("nightLight", "ms-settings:nightlight"),
    ("sound", "ms-settings:sound"),
    ("notifications", "ms-settings:notifications"),
    ("focus", "ms-settings:quiethours"),
    ("power", "ms-settings:powersleep"),
    ("storage", "ms-settings:storagesense"),
    ("multitasking", "ms-settings:multitasking"),
    ("clipboard", "ms-settings:clipboard"),
    ("about", "ms-settings:about"),
    ("update", "ms-settings:windowsupdate"),
    ("apps", "ms-settings:appsfeatures"),
    ("defaultApps", "ms-settings:defaultapps"),
    ("startupApps", "ms-settings:startupapps"),
    ("mouse", "ms-settings:mousetouchpad"),
    ("typing", "ms-settings:typing"),
    ("printers", "ms-settings:printers"),
    ("privacy", "ms-settings:privacy"),
    ("microphone", "ms-settings:privacy-microphone"),
    ("camera", "ms-settings:privacy-webcam"),
    ("personalization", "ms-settings:personalization"),
    ("background", "ms-settings:personalization-background"),
    ("colors", "ms-settings:colors"),
    ("taskbar", "ms-settings:taskbar"),
    ("dateTime", "ms-settings:dateandtime"),
    ("language", "ms-settings:regionlanguage"),
    ("accessibility", "ms-settings:easeofaccess-display"),
    ("accounts", "ms-settings:yourinfo"),
    ("signIn", "ms-settings:signinoptions"),
    ("gaming", "ms-settings:gaming-gamemode"),
    ("security", "ms-settings:windowsdefender"),
];

/// The ids of [`WINDOWS_SETTINGS`], in its order.
pub fn windows_settings_ids() -> Vec<&'static str> {
    WINDOWS_SETTINGS.iter().map(|(id, _)| *id).collect()
}

/// The page a Windows Settings id opens; None for anything not in the table.
pub fn windows_settings_uri(id: &str) -> Option<&'static str> {
    WINDOWS_SETTINGS.iter().find(|(i, _)| *i == id).map(|(_, uri)| *uri)
}

/// Words of a name that make an entry an uninstaller or a read-me, whatever
/// it came with ("Uninstall Foo", "Desinstalar Foo", "Desinstal·la Foo",
/// "Léame", "Llegiu-me"). Whole words: "Revo Uninstaller" is an app.
const NEVER: &[&str] = &[
    "uninstall",
    "desinstalar",
    "desinstala",
    "desinstal",
    "readme",
    "read me",
    "leame",
    "llegiu me",
];

/// Words of a desktop shortcut's name that make it a help file, a manual or a
/// web link that came with a program, not a program ("Foo Help", "Ayuda de
/// Foo", "Foo Website", "Licencia"). Store apps are spared: "Get Help" and
/// "Obtener ayuda" are Windows' own app.
const NOT_PROGRAMS: &[&str] = &[
    "help",
    "ayuda",
    "ajuda",
    "manual",
    "user guide",
    "documentation",
    "documentacion",
    "documentacio",
    "website",
    "web site",
    "sitio web",
    "pagina web",
    "lloc web",
    "home page",
    "homepage",
    "on the web",
    "license",
    "licencia",
    "llicencia",
    "release notes",
    "notas de la version",
    "changelog",
];

/// What a desktop shortcut may point at and still be a document, not a program.
const DOCUMENTS: &[&str] = &[
    "txt", "rtf", "pdf", "chm", "hlp", "htm", "html", "url", "website", "md", "doc", "docx", "xps", "ini", "log", "nfo",
];

/// Whether the palette lists this entry of the Start menu (Windows) or the
/// applications menu (Linux) as an app to open: not an uninstaller, a
/// read-me, a help file or a web page that a program put next to itself.
pub fn listed_app(app: &App) -> bool {
    let name = normalize(&app.name);
    if name.is_empty() || app.id.trim().is_empty() {
        return false;
    }
    let padded = format!(" {name} ");
    let says = |phrase: &&str| padded.contains(&format!(" {phrase} "));
    if NEVER.iter().any(says) {
        return false;
    }
    // A Store app's id has a "!" (`Package_hash!App`): Windows' own list,
    // never an uninstaller or a help file of an installer's.
    if app.id.contains('!') {
        return true;
    }
    if NOT_PROGRAMS.iter().any(says) {
        return false;
    }
    // What a shortcut points at: `{known folder}\Foo\unins000.exe`,
    // `C:\…\README.txt`, a `.desktop` file id on Linux.
    let target = app.id.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase();
    // Inno Setup's `unins000.exe`, NSIS's `uninst.exe`, `uninstall.exe`.
    if target.starts_with("unins") {
        return false;
    }
    let ext = target.rsplit_once('.').map_or("", |(_, e)| e);
    !DOCUMENTS.contains(&ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, id: &str) -> App {
        App {
            name: name.into(),
            id: id.into(),
        }
    }

    #[test]
    fn every_windows_settings_page_is_a_settings_page_with_words_in_every_language() {
        let catalogs: Vec<(&str, serde_json::Value)> = [
            ("es-ES", include_str!("../../../locales/es-ES.json")),
            ("en-US", include_str!("../../../locales/en-US.json")),
            ("ca-ES", include_str!("../../../locales/ca-ES.json")),
        ]
        .into_iter()
        .map(|(tag, json)| (tag, serde_json::from_str(json).expect("catalogue")))
        .collect();
        assert!(WINDOWS_SETTINGS.len() >= 25, "{}", WINDOWS_SETTINGS.len());
        let mut seen = std::collections::HashSet::new();
        for (id, uri) in WINDOWS_SETTINGS {
            assert!(seen.insert(*id), "{id} twice");
            let page = uri.strip_prefix("ms-settings:").unwrap_or_else(|| panic!("{id}: {uri}"));
            assert!(
                !page.is_empty() && page.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{id}: {uri}"
            );
            for (tag, c) in &catalogs {
                for key in ["windowsSettings", "windowsKeywords"] {
                    let words = c["palette"][key][id].as_str().unwrap_or("");
                    assert!(!words.trim().is_empty(), "{tag}: palette.{key}.{id}");
                }
            }
        }
        // And no words for a page that is not in the table.
        for (tag, c) in &catalogs {
            for key in ["windowsSettings", "windowsKeywords"] {
                let listed = c["palette"][key].as_object().map(|o| o.len()).unwrap_or(0);
                assert_eq!(listed, WINDOWS_SETTINGS.len(), "{tag}: palette.{key}");
            }
        }
    }

    #[test]
    fn only_a_page_of_the_table_is_opened() {
        assert_eq!(windows_settings_uri("bluetooth"), Some("ms-settings:bluetooth"));
        assert_eq!(windows_settings_uri("update"), Some("ms-settings:windowsupdate"));
        for bad in ["", "Bluetooth", "ms-settings:bluetooth", "https://example.com", "bluetooth "] {
            assert_eq!(windows_settings_uri(bad), None, "{bad}");
        }
        assert_eq!(windows_settings_ids().len(), WINDOWS_SETTINGS.len());
        assert_eq!(windows_settings_ids()[0], "bluetooth");
    }

    #[test]
    fn uninstallers_and_read_mes_are_not_apps() {
        for (name, id) in [
            (
                "Uninstall Notepad++",
                r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Notepad++\uninstall.exe",
            ),
            (
                "Desinstalar VLC",
                r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\VideoLAN\VLC\uninstall.exe",
            ),
            ("Desinstal·la el GIMP", r"C:\Program Files\GIMP 2\uninst\unins000.exe"),
            ("Léame", r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Foo\readme.txt"),
            ("Read Me", r"C:\Foo\README"),
            ("Llegiu-me", r"C:\Foo\llegiu.txt"),
            // Named like a program, but the uninstaller (Inno Setup) or a document.
            ("7-Zip", r"C:\Program Files\7-Zip\unins000.exe"),
            ("Foo Guide", r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Foo\guide.pdf"),
            ("Foo on the web", r"C:\Foo\Foo.url"),
            ("Foo", r"C:\Foo\Foo.chm"),
        ] {
            assert!(!listed_app(&app(name, id)), "{name}");
        }
    }

    #[test]
    fn help_and_web_links_that_came_with_a_program_are_not_apps() {
        for name in [
            "Foo Help",
            "Ayuda de Foo",
            "Ajuda del Foo",
            "Foo Website",
            "Sitio web de Foo",
            "Licencia",
            "Release Notes",
        ] {
            assert!(!listed_app(&app(name, r"C:\Foo\foo.exe")), "{name}");
        }
        // Windows' own app is called just that.
        assert!(listed_app(&app("Obtener ayuda", "Microsoft.GetHelp_8wekyb3d8bbwe!App")));
        assert!(listed_app(&app("Get Help", "Microsoft.GetHelp_8wekyb3d8bbwe!App")));
    }

    #[test]
    fn programs_are_apps() {
        for (name, id) in [
            ("Google Chrome", "Chrome"),
            (
                "Revo Uninstaller",
                r"{6D809377-6AF0-444B-8957-A3773F02200E}\VS Revo Group\Revo Uninstaller\RevoUnin.exe",
            ),
            ("Bloc de notas", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe"),
            ("Explorador de archivos", "Microsoft.Windows.Explorer"),
            ("Calculadora", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            ("Manualidades", r"C:\Craft\craft.exe"),
            ("Firefox", "firefox.desktop"),
            ("Files", "org.gnome.Nautilus.desktop"),
        ] {
            assert!(listed_app(&app(name, id)), "{name}");
        }
        assert!(!listed_app(&app("", "foo.desktop")));
        assert!(!listed_app(&app("Foo", " ")));
    }
}
