//! iCloud in ASTRA (Settings › iPhone): the iCloud calendar on the Today page,
//! read over CalDAV, and where iCloud for Windows keeps the iPhone's photos.
//!
//! **The calendar.** The user gives their Apple ID (an e-mail) and an
//! app-specific password made at account.apple.com (Apple: "Sign in to apps
//! with your Apple Account using app-specific passwords",
//! <https://support.apple.com/102654>; it needs two-factor authentication).
//! With those, over HTTPS and Basic authentication, the app asks:
//!
//! 1. `PROPFIND https://caldav.icloud.com/` (Depth 0) for
//!    `DAV:current-user-principal` (RFC 5397 §3): `/<id>/principal/`.
//!    iCloud answers at its root, so RFC 6764's `/.well-known/caldav` step is
//!    not needed (a redirect from it is followed all the same).
//! 2. `PROPFIND` that principal (Depth 0) for `CALDAV:calendar-home-set`
//!    (RFC 4791 §6.2.1): an absolute URL on the user's own shard,
//!    `https://pNN-caldav.icloud.com:443/<id>/calendars/`.
//! 3. `PROPFIND` the home (Depth 1) for each collection's `DAV:resourcetype`
//!    (a calendar has `CALDAV:calendar`, RFC 4791 §4.2), `DAV:displayname`,
//!    Apple's `calendar-color` and `CALDAV:supported-calendar-component-set`
//!    (RFC 4791 §5.2.3: a list of reminders holds VTODO only). The user picks
//!    which calendars to show.
//! 4. For each chosen calendar, `REPORT` `CALDAV:calendar-query` (RFC 4791
//!    §7.8, Depth 1) filtered by a `time-range` on VEVENT (§9.9): the window
//!    Today shows. A recurring event comes whole (its master and overrides)
//!    when any instance overlaps (§9.9), and `calendar::upcoming` expands its
//!    RRULE, EXDATE and overrides as it does for an ICS feed.
//!
//! Replies are WebDAV `multistatus` (RFC 4918 §13, §14.16): each `response`
//! has an `href` and `propstat`s whose `status` says which properties were
//! found (only `200` ones count here).
//!
//! Redirects are followed here, not by the HTTP client (which would turn a
//! PROPFIND into a GET and drop its body), and only to `https` hosts under
//! `icloud.com`, so the credentials never go anywhere else. 401 means the
//! Apple ID or the app-specific password is wrong.
//!
//! **The photos.** iCloud for Windows keeps iCloud Photos in
//! `C:\Users\<user>\Pictures\iCloud Photos\Photos` (Apple: "Set up Photos in
//! iCloud for Windows", <https://support.apple.com/guide/icloud-windows/icw9f0ba665f>);
//! version 7 used `…\iCloud Photos\Downloads`
//! (<https://support.apple.com/guide/icloud-windows/icw864162159>). The
//! folder follows the Pictures library when it was moved.
//!
//! Pure: no network, no clock; every step is tested here with replies shaped
//! as iCloud's (`fixtures/icloud`).

use std::path::{Path, PathBuf};

use crate::calendar::{self, Event};
use crate::dav_xml::{self, Element, APPLE_ICAL, CALDAV, DAV};

/// Where discovery starts.
pub const ROOT: &str = "https://caldav.icloud.com/";
/// Where app-specific passwords are made (Sign-In and Security ›
/// App-Specific Passwords, after signing in).
pub const APP_PASSWORDS_PAGE: &str = "https://account.apple.com/account/manage";
/// Redirects followed for one request.
pub const MAX_REDIRECTS: u8 = 5;
/// Calendars listed (an account has a handful).
pub const MAX_CALENDARS: usize = 24;

/// One HTTP request to make, as the app sends it: `Depth` and an XML body
/// (`Content-Type: application/xml; charset=utf-8`), with Basic authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub depth: &'static str,
    pub body: String,
}

/// Why iCloud could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// 401 (or 403): the Apple ID or the app-specific password is wrong.
    Auth,
    /// 404: a calendar that is gone.
    NotFound,
    /// 5xx, 429, anything else: try again later.
    Server,
    /// A reply that is not the multistatus asked for.
    BadReply,
    /// A redirect elsewhere than iCloud, or too many.
    BadRedirect,
}

impl Failure {
    /// The error code the app and the page use.
    pub fn code(self) -> &'static str {
        match self {
            Failure::Auth => "icloudAuth",
            Failure::NotFound => "icloudNotFound",
            Failure::Server => "network",
            Failure::BadReply | Failure::BadRedirect => "icloudBad",
        }
    }
}

/// What a status says: read the body, follow a redirect, or fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Body,
    Redirect(String),
}

/// Reads a reply's status (`location`: its Location header, `from`: the URL asked).
pub fn classify(status: u16, location: Option<&str>, from: &str) -> Result<Reply, Failure> {
    match status {
        200 | 207 => Ok(Reply::Body),
        301 | 302 | 303 | 307 | 308 => location
            .and_then(|l| resolve(from, l))
            .map(Reply::Redirect)
            .ok_or(Failure::BadRedirect),
        401 | 403 => Err(Failure::Auth),
        404 | 410 => Err(Failure::NotFound),
        _ => Err(Failure::Server),
    }
}

// ---------------------------------------------------------------------------
// URLs
// ---------------------------------------------------------------------------

/// A URL as kept and asked: `https://<host><path>`, the host lower-case
/// and under `icloud.com`, no port but 443 (dropped), no user, query or
/// fragment. `None` for anything else, so credentials go only to iCloud.
pub fn normalize(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &url[8..]))?;
    let (authority, path) = match rest.find('/') {
        Some(n) => (&rest[..n], &rest[n..]),
        None => (rest, "/"),
    };
    if authority.contains('@') || url.len() > 2048 {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if port.is_some_and(|p| p != "443") {
        return None;
    }
    let host = host.to_ascii_lowercase();
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
        && !host.contains("..")
        && (host == "icloud.com" || host.ends_with(".icloud.com"));
    let path_ok = path.starts_with('/')
        && !path
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\'));
    (host_ok && path_ok).then(|| format!("https://{host}{path}"))
}

/// Whether a URL may be asked with the user's credentials.
pub fn allowed(url: &str) -> bool {
    normalize(url).is_some_and(|n| n == url)
}

/// An `href` from a reply, resolved against the URL that was asked: an
/// absolute URL, an absolute path (same host), or a path relative to it.
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    if href.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
        return normalize(href);
    }
    if href.contains("://") {
        return None;
    }
    let base = normalize(base)?;
    let origin_end = base[8..].find('/').map_or(base.len(), |n| n + 8);
    if href.starts_with('/') {
        return normalize(&format!("{}{href}", &base[..origin_end]));
    }
    let dir_end = base.rfind('/').filter(|&n| n >= origin_end).map_or(base.len(), |n| n + 1);
    normalize(&format!("{}{href}", &base[..dir_end]))
}

// ---------------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------------

pub(crate) const XML_HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

pub(crate) fn propfind(url: &str, depth: &'static str, props: &str, extra_ns: &str) -> Request {
    Request {
        method: "PROPFIND",
        url: url.to_string(),
        depth,
        body: format!("{XML_HEAD}<d:propfind xmlns:d=\"DAV:\"{extra_ns}><d:prop>{props}</d:prop></d:propfind>"),
    }
}

/// Step 1 (RFC 5397): who the user is.
pub fn principal_request(url: &str) -> Request {
    propfind(url, "0", "<d:current-user-principal/>", "")
}

/// Step 2 (RFC 4791 §6.2.1): where their calendars are.
pub fn home_request(url: &str) -> Request {
    propfind(
        url,
        "0",
        "<c:calendar-home-set/>",
        " xmlns:c=\"urn:ietf:params:xml:ns:caldav\"",
    )
}

/// Step 3: the collections in the home, with what tells a calendar of events.
pub fn calendars_request(home: &str) -> Request {
    propfind(
        home,
        "1",
        "<d:resourcetype/><d:displayname/><a:calendar-color/><c:supported-calendar-component-set/>",
        " xmlns:c=\"urn:ietf:params:xml:ns:caldav\" xmlns:a=\"http://apple.com/ns/ical/\"",
    )
}

/// A UTC instant as CalDAV's `time-range` wants it (`20261206T000000Z`).
fn utc_stamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .format("%Y%m%dT%H%M%SZ")
        .to_string()
}

/// Step 4 (RFC 4791 §7.8.1, §9.9): the events of one calendar that overlap
/// [from, to) (Unix ms), each resource whole.
pub fn events_request(calendar_url: &str, from: i64, to: i64) -> Request {
    Request {
        method: "REPORT",
        url: calendar_url.to_string(),
        depth: "1",
        body: format!(
            "{XML_HEAD}<c:calendar-query xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\">\
             <d:prop><d:getetag/><c:calendar-data/></d:prop>\
             <c:filter><c:comp-filter name=\"VCALENDAR\"><c:comp-filter name=\"VEVENT\">\
             <c:time-range start=\"{}\" end=\"{}\"/>\
             </c:comp-filter></c:comp-filter></c:filter></c:calendar-query>",
            utc_stamp(from),
            utc_stamp(to)
        ),
    }
}

// ---------------------------------------------------------------------------
// Replies
// ---------------------------------------------------------------------------

/// One `response` of a multistatus: its href and the properties found (200).
pub(crate) struct Found<'a> {
    pub(crate) href: &'a str,
    pub(crate) props: Vec<&'a Element>,
    /// The response's own `status`, outside any propstat (RFC 6578 §3.2: a
    /// member removed since a sync token is a lone `404`).
    pub(crate) status: Option<u16>,
}

/// `HTTP/1.1 200 OK` → 200.
fn status_code(el: Option<&Element>) -> Option<u16> {
    el?.trimmed().split_whitespace().nth(1)?.parse().ok()
}

pub(crate) fn multistatus(root: &Element) -> Result<Vec<Found<'_>>, Failure> {
    if !root.is(DAV, "multistatus") {
        return Err(Failure::BadReply);
    }
    Ok(root
        .all(DAV, "response")
        .filter_map(|r| {
            let href = r.child(DAV, "href")?.trimmed();
            let props = r
                .all(DAV, "propstat")
                .filter(|ps| status_code(ps.child(DAV, "status")).is_some_and(|s| (200..300).contains(&s)))
                .filter_map(|ps| ps.child(DAV, "prop"))
                .flat_map(|p| p.children.iter())
                .collect();
            Some(Found {
                href,
                props,
                status: status_code(r.child(DAV, "status")),
            })
        })
        .collect())
}

pub(crate) fn parsed(body: &str) -> Result<Element, Failure> {
    dav_xml::parse(body).ok_or(Failure::BadReply)
}

pub(crate) fn prop<'a>(found: &Found<'a>, ns: &str, name: &str) -> Option<&'a Element> {
    found.props.iter().copied().find(|p| p.is(ns, name))
}

/// The first `<href>` inside a property of any response (`current-user-principal`,
/// `calendar-home-set`), resolved against the URL asked.
pub(crate) fn href_prop(body: &str, asked: &str, ns: &str, name: &str) -> Result<String, Failure> {
    let root = parsed(body)?;
    let found = multistatus(&root)?;
    found
        .iter()
        .find_map(|f| prop(f, ns, name)?.child(DAV, "href").map(Element::trimmed))
        .and_then(|h| resolve(asked, h))
        .ok_or(Failure::BadReply)
}

/// Step 1's answer: the principal's URL.
pub fn parse_principal(body: &str, asked: &str) -> Result<String, Failure> {
    href_prop(body, asked, DAV, "current-user-principal")
}

/// Step 2's answer: the calendar home's URL.
pub fn parse_home(body: &str, asked: &str) -> Result<String, Failure> {
    href_prop(body, asked, CALDAV, "calendar-home-set")
}

/// A calendar of the user's, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteCalendar {
    pub url: String,
    pub name: String,
    /// `#rrggbb`, when iCloud gives one.
    pub color: Option<String>,
}

/// `#RRGGBB` or `#RRGGBBAA` (Apple's) → `#rrggbb`.
pub fn color(raw: &str) -> Option<String> {
    let hex = raw.trim().strip_prefix('#')?;
    ((hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex[..6].to_ascii_lowercase()))
}

/// Step 3's answer: the calendars that hold events, in the order given.
pub fn parse_calendars(body: &str, home: &str) -> Result<Vec<RemoteCalendar>, Failure> {
    let root = parsed(body)?;
    let mut out: Vec<RemoteCalendar> = Vec::new();
    for f in multistatus(&root)? {
        let is_calendar = prop(&f, DAV, "resourcetype").is_some_and(|t| t.child(CALDAV, "calendar").is_some());
        if !is_calendar {
            continue;
        }
        // Without the property a calendar may hold anything (RFC 4791 §5.2.3).
        let events = prop(&f, CALDAV, "supported-calendar-component-set").is_none_or(|set| {
            set.all(CALDAV, "comp")
                .any(|c| dav_xml::attr(c, "name").is_some_and(|n| n.eq_ignore_ascii_case("VEVENT")))
        });
        let Some(url) = resolve(home, f.href) else { continue };
        if !events || out.iter().any(|c| c.url == url) {
            continue;
        }
        let name: String = prop(&f, DAV, "displayname")
            .map(Element::trimmed)
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| f.href.trim_end_matches('/').rsplit('/').next().unwrap_or_default())
            .chars()
            .filter(|c| !c.is_control())
            .take(60)
            .collect();
        out.push(RemoteCalendar {
            url,
            name,
            color: prop(&f, APPLE_ICAL, "calendar-color").and_then(|c| color(&c.text)),
        });
        if out.len() >= MAX_CALENDARS {
            break;
        }
    }
    Ok(out)
}

/// Step 4's answer: each resource's iCalendar text.
pub fn parse_events(body: &str) -> Result<Vec<String>, Failure> {
    let root = parsed(body)?;
    Ok(multistatus(&root)?
        .iter()
        .filter_map(|f| prop(f, CALDAV, "calendar-data"))
        .map(|d| d.text.clone())
        .filter(|t| t.contains("BEGIN:VCALENDAR"))
        .collect())
}

/// Step 4, read: the event instances overlapping [from, to), as for a feed
/// (`calendar::upcoming`, RRULEs expanded), sorted, at most `limit`. A
/// resource that does not read is skipped.
pub fn upcoming(
    body: &str,
    from: i64,
    to: i64,
    limit: usize,
    local: &dyn Fn(chrono::NaiveDateTime) -> Option<i64>,
) -> Result<Vec<Event>, Failure> {
    let mut out: Vec<Event> = Vec::new();
    for ics in parse_events(body)? {
        out.extend(calendar::upcoming(&ics, from, to, limit, local).unwrap_or_default());
    }
    out.sort_by(|a, b| (a.start, &a.title, &a.uid).cmp(&(b.start, &b.title, &b.uid)));
    out.dedup();
    out.truncate(limit);
    Ok(out)
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Principal,
    Home,
    Calendars,
}

/// Steps 1–3, one request at a time: the app sends [`Discovery::request`],
/// hands the reply to [`Discovery::feed`], and goes on until it is done.
#[derive(Debug, Clone)]
pub struct Discovery {
    step: Step,
    url: String,
    redirects: u8,
}

/// What discovery found: the home, and the calendars of events in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discovered {
    pub home: String,
    pub calendars: Vec<RemoteCalendar>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Next(Request),
    Done(Discovered),
}

impl Default for Discovery {
    fn default() -> Self {
        Self::new()
    }
}

impl Discovery {
    pub fn new() -> Self {
        Self {
            step: Step::Principal,
            url: ROOT.to_string(),
            redirects: 0,
        }
    }

    /// The request for the step it is on.
    pub fn request(&self) -> Request {
        match self.step {
            Step::Principal => principal_request(&self.url),
            Step::Home => home_request(&self.url),
            Step::Calendars => calendars_request(&self.url),
        }
    }

    /// The reply to [`Self::request`]: the next request, or what was found.
    pub fn feed(&mut self, status: u16, location: Option<&str>, body: &str) -> Result<Progress, Failure> {
        if let Reply::Redirect(to) = classify(status, location, &self.url)? {
            self.redirects += 1;
            if self.redirects > MAX_REDIRECTS {
                return Err(Failure::BadRedirect);
            }
            self.url = to;
            return Ok(Progress::Next(self.request()));
        }
        self.redirects = 0;
        match self.step {
            Step::Principal => {
                self.url = parse_principal(body, &self.url)?;
                self.step = Step::Home;
            }
            Step::Home => {
                self.url = parse_home(body, &self.url)?;
                self.step = Step::Calendars;
            }
            Step::Calendars => {
                return Ok(Progress::Done(Discovered {
                    calendars: parse_calendars(body, &self.url)?,
                    home: self.url.clone(),
                }));
            }
        }
        Ok(Progress::Next(self.request()))
    }
}

// ---------------------------------------------------------------------------
// Credentials
// ---------------------------------------------------------------------------

/// An Apple ID as typed: an e-mail address, trimmed. `None` if it is not one.
pub fn apple_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    let (user, domain) = s.split_once('@')?;
    let ok = (3..=254).contains(&s.len())
        && !user.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && !s.chars().any(|c| c.is_whitespace() || c.is_control() || c == ':');
    ok.then(|| s.to_string())
}

/// A password as pasted: spaces taken out (some copy it in groups).
/// `None` if nothing is left or it is far too long to be one.
pub fn password(raw: &str) -> Option<String> {
    let s: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (!s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)).then_some(s)
}

/// The shape of Apple's app-specific passwords: four groups of four
/// lower-case letters (`abcd-efgh-ijkl-mnop`). Used only to say, when iCloud
/// turns one down, that the Apple ID's own password does not work here.
pub fn looks_like_app_password(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 4
        && groups
            .iter()
            .all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_lowercase()))
}

// ---------------------------------------------------------------------------
// Photos
// ---------------------------------------------------------------------------

/// Where iCloud for Windows may keep iCloud Photos, most likely first: the
/// current versions' `iCloud Photos\Photos`, then version 7's
/// `iCloud Photos\Downloads`, under the Pictures folder (wherever it was
/// moved) and under the profile's own `Pictures`.
pub fn photo_folders(pictures: Option<&Path>, home: Option<&Path>) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    bases.extend(pictures.map(Path::to_path_buf));
    bases.extend(home.map(|h| h.join("Pictures")));
    let mut out: Vec<PathBuf> = Vec::new();
    for leaf in ["Photos", "Downloads"] {
        for base in &bases {
            let p = base.join("iCloud Photos").join(leaf);
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINCIPAL: &str = include_str!("../fixtures/icloud/principal.xml");
    const HOME: &str = include_str!("../fixtures/icloud/home.xml");
    const CALENDARS: &str = include_str!("../fixtures/icloud/calendars.xml");
    const EVENTS: &str = include_str!("../fixtures/icloud/events.xml");
    const UNAUTHORIZED: &str = include_str!("../fixtures/icloud/unauthorized.xml");
    const SHARD: &str = "https://p42-caldav.icloud.com/1234567890/calendars/";

    /// Madrid in winter (+01:00), as the user's own zone.
    fn local(dt: chrono::NaiveDateTime) -> Option<i64> {
        Some(dt.and_utc().timestamp_millis() - 3_600_000)
    }

    fn ms(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }

    #[test]
    fn only_https_icloud_urls_carry_the_credentials() {
        assert_eq!(
            normalize("https://p42-caldav.icloud.com:443/1234567890/calendars/").as_deref(),
            Some(SHARD)
        );
        assert_eq!(
            normalize("HTTPS://CalDAV.iCloud.com").as_deref(),
            Some("https://caldav.icloud.com/")
        );
        for bad in [
            "http://caldav.icloud.com/",
            "https://caldav.icloud.com.evil.example/",
            "https://evilicloud.com/",
            "https://user@caldav.icloud.com/",
            "https://caldav.icloud.com:8443/",
            "https://caldav.icloud.com/a?b",
            "https://caldav.icloud.com/a#b",
            "https://caldav.icloud.com/a b/",
            "https://caldav..icloud.com/",
            "ftp://caldav.icloud.com/",
        ] {
            assert!(normalize(bad).is_none(), "{bad}");
        }
        assert!(allowed(SHARD));
        assert!(!allowed("https://p42-caldav.icloud.com:443/1/"));
    }

    #[test]
    fn hrefs_resolve_against_the_url_asked() {
        // A letter of several bytes across the eighth byte does not stop it.
        assert!(resolve(ROOT, "/calendñario/").is_some());
        assert_eq!(
            resolve(ROOT, "/1234567890/principal/").as_deref(),
            Some("https://caldav.icloud.com/1234567890/principal/")
        );
        assert_eq!(
            resolve(ROOT, " https://p42-caldav.icloud.com:443/1/calendars/ ").as_deref(),
            Some("https://p42-caldav.icloud.com/1/calendars/")
        );
        assert_eq!(
            resolve(SHARD, "home/").as_deref(),
            Some("https://p42-caldav.icloud.com/1234567890/calendars/home/")
        );
        assert_eq!(resolve(ROOT, "https://example.com/steal/"), None);
        // A scheme-relative href is a path on the same host, never another host.
        assert_eq!(
            resolve(ROOT, "//example.com/x").as_deref(),
            Some("https://caldav.icloud.com//example.com/x")
        );
        assert_eq!(resolve(ROOT, "http://caldav.icloud.com/"), None);
        assert_eq!(resolve(ROOT, ""), None);
    }

    #[test]
    fn the_requests_are_what_rfc_4791_asks() {
        let r = Discovery::new().request();
        assert_eq!((r.method, r.url.as_str(), r.depth), ("PROPFIND", ROOT, "0"));
        assert!(r.body.contains("<d:current-user-principal/>"));
        let r = calendars_request(SHARD);
        assert_eq!(r.depth, "1");
        assert!(r.body.contains("xmlns:a=\"http://apple.com/ns/ical/\"") && r.body.contains("<a:calendar-color/>"));
        let r = events_request(
            &format!("{SHARD}home/"),
            ms("2026-12-06T09:30:00Z"),
            ms("2026-12-13T09:30:00Z"),
        );
        assert_eq!((r.method, r.depth), ("REPORT", "1"));
        assert!(r
            .body
            .contains("<c:time-range start=\"20261206T093000Z\" end=\"20261213T093000Z\"/>"));
        assert!(r
            .body
            .contains("<c:comp-filter name=\"VCALENDAR\"><c:comp-filter name=\"VEVENT\">"));
        // Every body is well-formed XML.
        for body in [
            principal_request(ROOT).body,
            home_request(ROOT).body,
            calendars_request(SHARD).body,
            r.body,
        ] {
            assert!(dav_xml::parse(&body).is_some(), "{body}");
        }
    }

    #[test]
    fn discovery_walks_principal_home_and_calendars() {
        let mut d = Discovery::new();
        let Progress::Next(r) = d.feed(207, None, PRINCIPAL).unwrap() else {
            panic!()
        };
        assert_eq!(r.url, "https://caldav.icloud.com/1234567890/principal/");
        assert!(r.body.contains("calendar-home-set"));
        let Progress::Next(r) = d.feed(207, None, HOME).unwrap() else {
            panic!()
        };
        assert_eq!((r.url.as_str(), r.depth), (SHARD, "1"));
        let Progress::Done(found) = d.feed(207, None, CALENDARS).unwrap() else {
            panic!()
        };
        assert_eq!(found.home, SHARD);
        assert_eq!(
            found.calendars,
            vec![
                RemoteCalendar {
                    url: format!("{SHARD}home/"),
                    name: "Casa".into(),
                    color: Some("#34aadc".into()),
                },
                RemoteCalendar {
                    url: format!("{SHARD}2F3A9C1E-6B0D-4E39-9C1B-7D7A1B2C3D4E/"),
                    name: "Trabajo & clientes".into(),
                    color: Some("#ff2968".into()),
                },
            ],
            "reminders, inbox, outbox and notifications are not calendars of events"
        );
    }

    #[test]
    fn redirects_stay_on_icloud_and_are_bounded() {
        let mut d = Discovery::new();
        let Progress::Next(r) = d.feed(301, Some("https://p01-caldav.icloud.com/"), "").unwrap() else {
            panic!()
        };
        assert_eq!((r.method, r.url.as_str()), ("PROPFIND", "https://p01-caldav.icloud.com/"));
        assert!(r.body.contains("current-user-principal"), "the same step, the same body");
        assert_eq!(d.feed(302, Some("https://evil.example/"), ""), Err(Failure::BadRedirect));
        assert_eq!(d.feed(307, None, ""), Err(Failure::BadRedirect));
        let mut d = Discovery::new();
        for _ in 0..MAX_REDIRECTS {
            assert!(d.feed(308, Some("/again/"), "").is_ok());
        }
        assert_eq!(d.feed(308, Some("/again/"), ""), Err(Failure::BadRedirect));
    }

    #[test]
    fn statuses_say_what_went_wrong() {
        let mut d = Discovery::new();
        assert_eq!(d.feed(401, None, UNAUTHORIZED), Err(Failure::Auth));
        assert_eq!(Failure::Auth.code(), "icloudAuth");
        assert_eq!(d.feed(503, None, ""), Err(Failure::Server));
        assert_eq!(Failure::Server.code(), "network");
        assert_eq!(d.feed(404, None, ""), Err(Failure::NotFound));
        // A 200 that is not a multistatus, or one without the property.
        assert_eq!(d.feed(200, None, "<html><body>Hi</body></html>"), Err(Failure::BadReply));
        assert_eq!(d.feed(207, None, UNAUTHORIZED), Err(Failure::BadReply));
        assert_eq!(d.feed(207, None, "<multistatus xmlns='DAV:'/>"), Err(Failure::BadReply));
        assert_eq!(d.feed(207, None, "not xml"), Err(Failure::BadReply));
    }

    #[test]
    fn a_home_set_elsewhere_is_refused() {
        let evil = HOME.replace("https://p42-caldav.icloud.com:443", "https://attacker.example");
        assert_eq!(parse_home(&evil, ROOT), Err(Failure::BadReply));
    }

    #[test]
    fn events_come_expanded_with_overrides_and_all_day() {
        let texts = parse_events(EVENTS).unwrap();
        assert_eq!(texts.len(), 2, "the 404 response has none");
        assert!(
            texts[0].contains("\r\nSUMMARY:Reunión de equipo\r\n"),
            "CRs from &#13; come back"
        );
        // Monday 7 to Sunday 13 December 2026, Madrid.
        let from = ms("2026-12-07T00:00:00+01:00");
        let to = ms("2026-12-14T00:00:00+01:00");
        let events = upcoming(EVENTS, from, to, 30, &local).unwrap();
        // Sorted by start: Monday's meeting, the holiday, Wednesday's moved one.
        assert_eq!(events[0].title, "Reunión de equipo");
        assert_eq!(events[0].location.as_deref(), Some("Sala 2, planta 1"));
        assert!(events[0].join.is_some(), "the Meet link in DESCRIPTION");
        assert_eq!(events[1].title, "Puente <Inmaculada>");
        assert_eq!(events[2].title, "Reunión de equipo (movida)");
        assert_eq!(events[2].start, ms("2026-12-09T12:00:00+01:00"));
        assert_eq!(events.len(), 3, "Wednesday 9:30 is replaced by its override");
        // A shorter limit keeps the first ones.
        assert_eq!(upcoming(EVENTS, from, to, 1, &local).unwrap().len(), 1);
    }

    #[test]
    fn credentials_as_typed() {
        assert_eq!(apple_id("  jose@icloud.com ").as_deref(), Some("jose@icloud.com"));
        for bad in [
            "",
            "jose",
            "@icloud.com",
            "jose@icloud",
            "jo se@icloud.com",
            "a:b@icloud.com",
            "jose@.com",
        ] {
            assert!(apple_id(bad).is_none(), "{bad}");
        }
        assert_eq!(password(" abcd efgh ijkl mnop ").as_deref(), Some("abcdefghijklmnop"));
        assert_eq!(password("   "), None);
        assert!(looks_like_app_password("abcd-efgh-ijkl-mnop"));
        assert!(!looks_like_app_password("MiContraseña2026"));
        assert!(!looks_like_app_password("abcd-efgh-ijkl"));
    }

    #[test]
    fn colors_drop_apples_alpha() {
        assert_eq!(color("#FF2968FF").as_deref(), Some("#ff2968"));
        assert_eq!(color(" #34aadc ").as_deref(), Some("#34aadc"));
        assert_eq!(color("blue"), None);
        assert_eq!(color("#12345"), None);
    }

    #[test]
    fn photo_folders_most_likely_first() {
        let list = photo_folders(Some(Path::new("D:/Fotos")), Some(Path::new("C:/Users/jose")));
        assert_eq!(
            list,
            vec![
                PathBuf::from("D:/Fotos/iCloud Photos/Photos"),
                PathBuf::from("C:/Users/jose/Pictures/iCloud Photos/Photos"),
                PathBuf::from("D:/Fotos/iCloud Photos/Downloads"),
                PathBuf::from("C:/Users/jose/Pictures/iCloud Photos/Downloads"),
            ]
        );
        // Pictures where it always was: each folder once.
        let list = photo_folders(Some(Path::new("C:/Users/jose/Pictures")), Some(Path::new("C:/Users/jose")));
        assert_eq!(list.len(), 2);
        assert!(photo_folders(None, None).is_empty());
    }
}
