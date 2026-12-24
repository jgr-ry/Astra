//! Which picture stands for an app in the notification centre: the pure part
//! of the Windows logo lookup (`astra_platform::notifications`).
//!
//! Windows' notification listener gives the sending app (its AppUserModelID)
//! and a logo through `AppDisplayInfo.GetLogo`, which is often not the one the
//! person knows: a Store app's plated tile (its icon on a coloured square, or
//! a tiny scale-100 asset), and for most desktop programs a generic window
//! drawn by Windows — the same picture for every one of them. This module
//! decides, without touching the system:
//!
//! - which of a Store package's logo files to read (`manifest_logo`,
//!   `best_asset`): the "unplated" one at a size that is sharp in the panel,
//!   as the taskbar draws it;
//! - where a desktop app's own icon is: the `IconUri` it registered for its
//!   notifications (`local_icon_path`) or the program an id that is a path
//!   names (`exe_of_app_id`) — local files only, never a link;
//! - when to ask again for a logo that did not come or was only a stand-in
//!   (`LogoAsks`), and which stand-ins are Windows' generic picture
//!   (`GenericLogos`: the same image for two different apps).
//!
//! The toast's own image (`appLogoOverride`: a site's icon in a browser's
//! notification, the phone app's in Phone Link's) is not read: the listener
//! gives only a notification's text, never its images.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

/// Where an app's logo came from, as far as asking again goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Got {
    /// Nothing (or only Windows' generic picture).
    Nothing,
    /// A stand-in that may be Windows' generic picture: shown, and a better one
    /// is still looked for.
    StandIn,
    /// The app's own logo: never asked again.
    Own,
}

/// Waits between asks, after the first, second… ask (the shell is often busy
/// right after signing in, and an app's Start menu entry can appear later).
const ASK_AGAIN_MS: [i64; 7] = [60_000, 120_000, 300_000, 600_000, 1_800_000, 1_800_000, 1_800_000];

/// How often one app's logo was asked for, and what came. While the app has
/// notifications in Windows' list and its own logo has not come, it is asked
/// again later, less and less often, up to eight times in all (about two
/// hours); one that came stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogoAsks {
    asks: u8,
    last_ms: i64,
    best: Got,
}

impl Default for LogoAsks {
    fn default() -> Self {
        Self {
            asks: 0,
            last_ms: 0,
            best: Got::Nothing,
        }
    }
}

impl LogoAsks {
    /// Whether to ask now (`now_ms` on a clock that only goes forward).
    pub fn due(&self, now_ms: i64) -> bool {
        if self.best == Got::Own {
            return false;
        }
        if self.asks == 0 {
            return true;
        }
        ASK_AGAIN_MS
            .get(usize::from(self.asks) - 1)
            .is_some_and(|wait| now_ms - self.last_ms >= *wait)
    }

    /// Records an ask and what it brought (a worse answer never undoes a
    /// better one: a stand-in shown stays until the app's own logo comes).
    pub fn asked(&mut self, now_ms: i64, got: Got) {
        self.asks = self.asks.saturating_add(1);
        self.last_ms = now_ms;
        self.best = self.best.max(got);
    }

    pub fn best(&self) -> Got {
        self.best
    }
}

/// Windows' generic picture: the stand-in logos `GetLogo` gave, by content.
/// The same image for two different apps is no app's own logo.
#[derive(Debug, Default)]
pub struct GenericLogos {
    by_image: HashMap<u64, BTreeSet<String>>,
}

/// What a stand-in logo turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StandIn {
    /// Only this app has it so far: it may be shown.
    Unique,
    /// Other apps got the same image: it is Windows' generic picture, for
    /// this app and for them (whose logo, if shown, is to be taken back).
    Generic { others: Vec<String> },
}

impl GenericLogos {
    pub fn note(&mut self, app_id: &str, image: &[u8]) -> StandIn {
        let mut h = DefaultHasher::new();
        image.hash(&mut h);
        let apps = self.by_image.entry(h.finish()).or_default();
        apps.insert(app_id.to_string());
        if apps.len() < 2 {
            return StandIn::Unique;
        }
        StandIn::Generic {
            others: apps.iter().filter(|a| *a != app_id).cloned().collect(),
        }
    }
}

/// One XML tag of a package manifest: its name without a prefix, and its
/// attributes (names without a prefix too, values with entities decoded).
#[derive(Debug)]
enum Tag<'a> {
    Open {
        name: &'a str,
        attrs: Vec<(&'a str, String)>,
        closed: bool,
    },
    Close(&'a str),
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The tags of an XML document, in order (comments, declarations and text
/// skipped). Enough for `AppxManifest.xml`; stops at the first malformed tag.
fn tags(xml: &str) -> Vec<Tag<'_>> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        if let Some(after) = rest.strip_prefix("!--") {
            match after.find("-->") {
                Some(end) => rest = &after[end + 3..],
                None => break,
            }
            continue;
        }
        if rest.starts_with('?') || rest.starts_with('!') {
            match rest.find('>') {
                Some(end) => rest = &rest[end + 1..],
                None => break,
            }
            continue;
        }
        if let Some(after) = rest.strip_prefix('/') {
            let Some(end) = after.find('>') else { break };
            out.push(Tag::Close(local_name(after[..end].trim())));
            rest = &after[end + 1..];
            continue;
        }
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(rest.len());
        let name = local_name(&rest[..name_end]);
        rest = &rest[name_end..];
        let mut attrs = Vec::new();
        let closed;
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix("/>") {
                closed = true;
                rest = after;
                break;
            }
            if let Some(after) = rest.strip_prefix('>') {
                closed = false;
                rest = after;
                break;
            }
            let Some(eq) = rest.find('=') else { return out };
            let attr = local_name(rest[..eq].trim());
            let value = rest[eq + 1..].trim_start();
            let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                return out;
            };
            let Some(end) = value[1..].find(quote) else { return out };
            attrs.push((attr, unescape(&value[1..1 + end])));
            rest = &value[1 + end + 1..];
        }
        if name.is_empty() {
            break;
        }
        out.push(Tag::Open { name, attrs, closed });
    }
    out
}

/// The logo a Store app's manifest names for the app with this id (the part
/// of its AppUserModelID after "!"): the small square one the taskbar and
/// the Start menu use (`Square44x44Logo`; `Square30x30Logo` in older
/// manifests; else `Square150x150Logo`), as a path inside the package.
pub fn manifest_logo(xml: &str, app: &str) -> Option<String> {
    let mut inside = false;
    let mut depth = 0usize;
    for tag in tags(xml) {
        match tag {
            Tag::Open { name, attrs, closed } => {
                if !inside {
                    let ours = name == "Application" && attrs.iter().any(|(k, v)| *k == "Id" && v.eq_ignore_ascii_case(app));
                    if ours && !closed {
                        inside = true;
                        depth = 0;
                    }
                    continue;
                }
                if name == "VisualElements" {
                    for wanted in ["Square44x44Logo", "Square30x30Logo", "Square150x150Logo"] {
                        if let Some((_, v)) = attrs.iter().find(|(k, v)| *k == wanted && !v.trim().is_empty()) {
                            return Some(v.trim().to_string());
                        }
                    }
                    return None;
                }
                if !closed {
                    depth += 1;
                }
            }
            Tag::Close(name) => {
                if inside {
                    if depth == 0 && name == "Application" {
                        return None;
                    }
                    depth = depth.saturating_sub(1);
                }
            }
        }
    }
    None
}

/// A path inside a package as its parts, if it stays inside (no "..", no
/// drive, no leading separator, no empty part).
pub fn safe_relative(path: &str) -> Option<Vec<String>> {
    let path = path.trim();
    if path.is_empty() || path.starts_with(['\\', '/']) || path.contains(':') {
        return None;
    }
    let parts: Vec<String> = path.split(['\\', '/']).map(str::to_string).collect();
    let ok = parts
        .iter()
        .all(|p| !p.is_empty() && p != "." && p != ".." && !p.chars().any(|c| c.is_control()));
    ok.then_some(parts)
}

/// The size in pixels one of a logo's files is drawn at, and how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Form {
    /// Some other look (high contrast, a light theme…): last.
    Other,
    /// Meant for a coloured plate (a Store tile's background).
    Plated,
    /// Without a plate, for a light taskbar.
    LightUnplated,
    /// Without a plate: the icon alone, as the taskbar draws it.
    Unplated,
}

/// The qualifiers of one of a logo's files ("Square44x44Logo.targetsize-48_altform-unplated.png"
/// for "Square44x44Logo.png"): its size in pixels and its look. None when the
/// name is not one of that logo's files.
fn variant(logo: &str, name: &str, base_px: u32) -> Option<(u32, Form)> {
    let (stem, ext) = logo.rsplit_once('.')?;
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = (stem.to_ascii_lowercase(), ext.to_ascii_lowercase());
    let middle = lower.strip_prefix(&stem)?.strip_suffix(&ext)?.strip_suffix('.')?;
    if middle.is_empty() {
        return Some((base_px, Form::Plated));
    }
    let qualifiers = middle.strip_prefix('.')?;
    let (mut px, mut form) = (None, Form::Plated);
    for q in qualifiers.split('_') {
        let (key, value) = q.split_once('-')?;
        match key {
            "targetsize" => px = Some(value.parse::<u32>().ok()?),
            "scale" => {
                let scale = value.parse::<u32>().ok()?;
                px = px.or(Some(base_px * scale / 100));
            }
            "altform" => {
                form = match value {
                    "unplated" => Form::Unplated,
                    "lightunplated" => Form::LightUnplated,
                    _ => Form::Other,
                }
            }
            "contrast" if value != "standard" => form = Form::Other,
            "theme" if value == "light" => form = Form::Other,
            _ => {}
        }
    }
    Some((px.unwrap_or(base_px), form))
}

/// The logo's own size at 100 %: "Square44x44Logo.png" → 44 (50 when the
/// name has none, as a StoreLogo).
fn base_px(logo: &str) -> u32 {
    let digits: String = logo
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok().filter(|n| (8..=512).contains(n)).unwrap_or(50)
}

/// Of a folder's file names, the best file of the logo `logo` (the file name a
/// manifest gives, "Square44x44Logo.png") to draw at `want` pixels: one at
/// least half that size first; then without a plate (the icon alone) over
/// plated; then the smallest at least `want` (up to 256), else the largest
/// below it. None when the folder has none of its files.
pub fn best_asset(logo: &str, names: &[String], want: u32) -> Option<String> {
    let base = base_px(logo);
    names
        .iter()
        .filter_map(|n| variant(logo, n, base).map(|(px, form)| (n, px, form)))
        .max_by_key(|(_, px, form)| {
            let fits = if *px > 256 {
                0
            } else if *px >= want {
                2
            } else {
                1
            };
            // Within "fits": the smallest; below: the largest; above 256: the smallest.
            let size = if fits == 1 { i64::from(*px) } else { -i64::from(*px) };
            (*px >= want / 2, *form, fits, size)
        })
        .map(|(n, _, _)| n.clone())
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A local file's path from an app's registered `IconUri` (`C:\…\icon.png`
/// or `file:///C:/…`). None for anything else: a link, a network share, a
/// relative path or one that climbs out with "..".
pub fn local_icon_path(uri: &str) -> Option<String> {
    let uri = uri.trim().trim_matches('"');
    let path = if uri.len() > 8 && uri.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("file:///")) {
        percent_decode(&uri[8..])?.replace('/', "\\")
    } else {
        uri.to_string()
    };
    let b = path.as_bytes();
    let drive = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let ok = drive
        && !path[3..]
            .split('\\')
            .any(|p| p.is_empty() || p == ".." || p == "." || p.contains(':'))
        && !path.chars().any(|c| c.is_control());
    ok.then_some(path)
}

/// A program an app id that is a path names, as Windows writes the ids of
/// desktop programs that have none of their own: `{known folder}\rest.exe`
/// (the folder's GUID, without braces) or `C:\…\app.exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExeId {
    InKnownFolder { folder: String, rest: String },
    Path(String),
}

pub fn exe_of_app_id(app_id: &str) -> Option<ExeId> {
    if !app_id.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    if let Some(after) = app_id.strip_prefix('{') {
        let (guid, rest) = after.split_once("}\\")?;
        let guid_ok = guid.len() == 36 && guid.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let rest_ok = !rest
            .split('\\')
            .any(|p| p.is_empty() || p == ".." || p == "." || p.contains(':'));
        return (guid_ok && rest_ok).then(|| ExeId::InKnownFolder {
            folder: guid.to_string(),
            rest: rest.to_string(),
        });
    }
    local_icon_path(app_id).map(ExeId::Path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_unplated_logo_at_a_sharp_size_is_chosen() {
        let files = names(&[
            "Square44x44Logo.scale-100.png",
            "Square44x44Logo.scale-200.png",
            "Square44x44Logo.targetsize-16.png",
            "Square44x44Logo.targetsize-48.png",
            "Square44x44Logo.targetsize-16_altform-unplated.png",
            "Square44x44Logo.targetsize-48_altform-unplated.png",
            "Square44x44Logo.targetsize-64_altform-unplated.png",
            "Square44x44Logo.targetsize-256_altform-unplated.png",
            "Square44x44Logo.targetsize-64_altform-lightunplated.png",
            "Square44x44Logo.targetsize-64_contrast-black.png",
            "Square150x150Logo.scale-200.png",
            "StoreLogo.png",
        ]);
        assert_eq!(
            best_asset("Square44x44Logo.png", &files, 64).as_deref(),
            Some("Square44x44Logo.targetsize-64_altform-unplated.png")
        );
        // Only a small unplated one: a sharp plated one is better than a blurry icon.
        let files = names(&[
            "Square44x44Logo.targetsize-16_altform-unplated.png",
            "Square44x44Logo.scale-200.png",
        ]);
        assert_eq!(
            best_asset("Square44x44Logo.png", &files, 64).as_deref(),
            Some("Square44x44Logo.scale-200.png")
        );
        // Nothing at 64 or more: the largest below; above 256 only when it is all there is.
        let files = names(&[
            "Square44x44Logo.targetsize-32_altform-unplated.png",
            "Square44x44Logo.targetsize-48_altform-unplated.png",
        ]);
        assert_eq!(
            best_asset("Square44x44Logo.png", &files, 64).as_deref(),
            Some("Square44x44Logo.targetsize-48_altform-unplated.png")
        );
        let files = names(&["Logo.targetsize-512.png", "Logo.targetsize-1024.png"]);
        assert_eq!(best_asset("Logo.png", &files, 64).as_deref(), Some("Logo.targetsize-512.png"));
    }

    #[test]
    fn only_a_logos_own_files_count_whatever_their_case() {
        let files = names(&[
            "square44x44logo.TARGETSIZE-48_ALTFORM-UNPLATED.PNG",
            "Square44x44LogoBig.png",
            "Square44x44Logo.png.bak",
            "Square44x44Logo.weird.png",
        ]);
        assert_eq!(
            best_asset("Square44x44Logo.png", &files, 64).as_deref(),
            Some("square44x44logo.TARGETSIZE-48_ALTFORM-UNPLATED.PNG")
        );
        assert_eq!(best_asset("Square44x44Logo.png", &names(&["Other.png"]), 64), None);
        // The plain file alone is the logo at 100 %.
        assert_eq!(
            best_asset("Square44x44Logo.png", &names(&["Square44x44Logo.png"]), 64).as_deref(),
            Some("Square44x44Logo.png")
        );
    }

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10">
  <!-- <Application Id="App"><uap:VisualElements Square44x44Logo="Wrong.png"/></Application> -->
  <Properties><Logo>Assets\StoreLogo.png</Logo></Properties>
  <Applications>
    <Application Id="Helper" Executable="helper.exe">
      <uap:VisualElements DisplayName="Helper" Square44x44Logo="Assets\Helper44.png" Square150x150Logo="Assets\Helper150.png" />
    </Application>
    <Application Id="App" Executable="WhatsApp.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="WhatsApp &amp; more" Description='x'
        BackgroundColor="transparent" Square150x150Logo="Assets\Square150x150Logo.png"
        Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide.png"/>
      </uap:VisualElements>
    </Application>
    <Application Id="NoLogo"><Extensions/></Application>
  </Applications>
</Package>"#;

    #[test]
    fn a_manifest_names_each_apps_small_logo() {
        assert_eq!(manifest_logo(MANIFEST, "App").as_deref(), Some(r"Assets\Square44x44Logo.png"));
        assert_eq!(manifest_logo(MANIFEST, "app").as_deref(), Some(r"Assets\Square44x44Logo.png"));
        assert_eq!(manifest_logo(MANIFEST, "Helper").as_deref(), Some(r"Assets\Helper44.png"));
        assert_eq!(manifest_logo(MANIFEST, "NoLogo"), None);
        assert_eq!(manifest_logo(MANIFEST, "Missing"), None);
        assert_eq!(manifest_logo("<Package><Application Id=", "App"), None);
        let old = r#"<Package><Applications><Application Id="App"><m2:VisualElements Square150x150Logo="a\b.png" Square30x30Logo="a\small.png"/></Application></Applications></Package>"#;
        assert_eq!(manifest_logo(old, "App").as_deref(), Some(r"a\small.png"));
    }

    #[test]
    fn package_paths_stay_inside_the_package() {
        assert_eq!(
            safe_relative(r"Assets\Square44x44Logo.png"),
            Some(names(&["Assets", "Square44x44Logo.png"]))
        );
        assert_eq!(safe_relative("Images/Logo.png"), Some(names(&["Images", "Logo.png"])));
        for bad in [
            "",
            r"..\x.png",
            r"Assets\..\..\x.png",
            r"\x.png",
            r"C:\x.png",
            r"a\\b.png",
            "a/./b",
        ] {
            assert_eq!(safe_relative(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_registered_icon_is_read_only_from_a_local_file() {
        assert_eq!(
            local_icon_path(r"C:\Program Files\App\icon.png").as_deref(),
            Some(r"C:\Program Files\App\icon.png")
        );
        assert_eq!(
            local_icon_path("file:///C:/Users/Jose/AppData/Local/App/My%20Icon.ico").as_deref(),
            Some(r"C:\Users\Jose\AppData\Local\App\My Icon.ico")
        );
        assert_eq!(local_icon_path("\"D:\\Apps\\x.png\"").as_deref(), Some(r"D:\Apps\x.png"));
        // An accent across the eighth byte is a path like any other.
        assert_eq!(local_icon_path(r"C:\Jardín\x.png").as_deref(), Some(r"C:\Jardín\x.png"));
        assert_eq!(local_icon_path("añññññññ"), None);
        for bad in [
            "https://example.com/icon.png",
            "http://example.com/icon.png",
            r"\\server\share\icon.png",
            "file://server/share/icon.png",
            r"icon.png",
            r"C:\Apps\..\Windows\x.png",
            "ms-appx:///Assets/Logo.png",
            "file:///C:/bad%zz.png",
            "",
        ] {
            assert_eq!(local_icon_path(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_app_id_that_is_a_path_names_its_program() {
        assert_eq!(
            exe_of_app_id(r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Steam\steam.exe"),
            Some(ExeId::InKnownFolder {
                folder: "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E".into(),
                rest: r"Steam\steam.exe".into()
            })
        );
        assert_eq!(
            exe_of_app_id(r"C:\Tools\app.EXE"),
            Some(ExeId::Path(r"C:\Tools\app.EXE".into()))
        );
        for not in [
            "com.squirrel.Discord.Discord",
            "Chrome",
            "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App",
            r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\..\x.exe",
            r"{nope}\x.exe",
            r"\\server\x.exe",
        ] {
            assert_eq!(exe_of_app_id(not), None, "{not}");
        }
    }

    #[test]
    fn a_logo_that_did_not_come_is_asked_again_less_and_less_often() {
        let mut a = LogoAsks::default();
        assert!(a.due(0));
        a.asked(0, Got::Nothing);
        assert!(!a.due(59_000));
        assert!(a.due(60_000));
        a.asked(60_000, Got::Nothing);
        assert!(!a.due(170_000));
        assert!(a.due(180_000));
        // Eight asks in all, then it gives up.
        let mut now = 180_000;
        for _ in 0..6 {
            assert!(a.due(now + 1_800_000));
            now += 1_800_000;
            a.asked(now, Got::Nothing);
        }
        assert!(!a.due(now + 100 * 3_600_000));
    }

    #[test]
    fn a_stand_in_is_replaced_but_the_apps_own_logo_stays() {
        let mut a = LogoAsks::default();
        a.asked(0, Got::StandIn);
        assert_eq!(a.best(), Got::StandIn);
        assert!(a.due(60_000), "a stand-in is not the end of it");
        a.asked(60_000, Got::Nothing);
        assert_eq!(a.best(), Got::StandIn, "a failed ask never undoes what came");
        a.asked(180_000, Got::Own);
        assert!(!a.due(10 * 3_600_000));
        let mut own = LogoAsks::default();
        own.asked(0, Got::Own);
        assert!(!own.due(3_600_000));
    }

    #[test]
    fn the_same_stand_in_for_two_apps_is_windows_generic_picture() {
        let mut g = GenericLogos::default();
        assert_eq!(g.note("Chrome", b"generic"), StandIn::Unique);
        assert_eq!(
            g.note("Chrome", b"generic"),
            StandIn::Unique,
            "asking again is not another app"
        );
        assert_eq!(g.note("Tool", b"its own"), StandIn::Unique);
        assert_eq!(
            g.note("Other", b"generic"),
            StandIn::Generic {
                others: vec!["Chrome".into()]
            }
        );
        let StandIn::Generic { others } = g.note("Third", b"generic") else {
            panic!()
        };
        assert_eq!(others, vec!["Chrome".to_string(), "Other".to_string()]);
    }
}
