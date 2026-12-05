//! Smart home through Home Assistant: the pure part (no network here).
//!
//! The user types their Home Assistant's address (`http://homeassistant.local:8123`)
//! and a long-lived access token (kept in the system's credential store as
//! `TOKEN_SECRET`, never in the settings files, never logged). ASTRA then only
//! ever talks to that one host: every request is that address plus a fixed
//! path (`/api/states`, `/api/services/<domain>/<service>`,
//! `/api/camera_proxy/<entity>`, `/api/websocket`) with an entity id checked by
//! `valid_entity_id`, so nothing typed elsewhere can send the token anywhere.
//!
//! Google Home has no local or public API to switch a light from a PC, so it
//! is not here; Home Assistant's own Google integration bridges the two.
//!
//! What is here: reading the address (`HomeUrl`), turning Home Assistant's
//! state JSON (`GET /api/states`, the WebSocket's `state_changed` events) into
//! the island's tiles (`Tile`), the service each tap calls (`service_for`),
//! which sensor changes are worth an alert (`alert_of`, `AlertGate`), the
//! WebSocket API's messages (`ha`) and a minimal RFC 6455 client codec (`ws`).

use serde::Serialize;
use serde_json::{json, Value};

/// The token's name in the credential store.
pub const TOKEN_SECRET: &str = "home-assistant-token";
/// At most this many tiles on the island's Casa page.
pub const MAX_ENTITIES: usize = 8;
/// At most this many sensors that alert.
pub const MAX_ALERTS: usize = 8;
/// Polling while the WebSocket is down.
pub const POLL_SECS: u64 = 10;
/// The same sensor alerts at most once in this long (a door opening and
/// closing, a motion sensor that flaps).
pub const ALERT_EVERY_MS: u64 = 30_000;

// ── The address ──────────────────────────────────────────────────────────────

/// Why an address was refused (`settings.smartHome.error.<code>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlError {
    Empty,
    /// Not http:// or https://.
    Scheme,
    /// No host, or one with characters a host cannot have, or a bad port.
    Host,
    /// `user:password@` in the address.
    Credentials,
    /// A query or a fragment (`?…`, `#…`), or odd characters in the path.
    Extra,
}

impl UrlError {
    pub fn code(self) -> &'static str {
        match self {
            UrlError::Empty => "urlEmpty",
            UrlError::Scheme => "urlScheme",
            UrlError::Host => "urlHost",
            UrlError::Credentials => "urlCredentials",
            UrlError::Extra => "urlExtra",
        }
    }
}

/// A Home Assistant address, checked: http or https, a host, a port, and the
/// path it may live under (behind a reverse proxy), without a trailing slash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeUrl {
    pub tls: bool,
    /// Lower case; an IPv6 address without its brackets.
    pub host: String,
    pub port: u16,
    /// "" or "/something" (no trailing slash).
    pub path: String,
}

impl HomeUrl {
    /// Reads what the user typed. No scheme means http:// (as Home Assistant's
    /// own default, `homeassistant.local:8123`); any other scheme is refused.
    pub fn parse(input: &str) -> Result<HomeUrl, UrlError> {
        let input = input.trim();
        if input.is_empty() {
            return Err(UrlError::Empty);
        }
        if input.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(UrlError::Host);
        }
        let (tls, rest) = match input.find("://") {
            Some(i) => match input[..i].to_ascii_lowercase().as_str() {
                "http" => (false, &input[i + 3..]),
                "https" => (true, &input[i + 3..]),
                _ => return Err(UrlError::Scheme),
            },
            None => (false, input),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        if authority.contains('@') {
            return Err(UrlError::Credentials);
        }
        if tail.contains(['?', '#']) {
            return Err(UrlError::Extra);
        }
        let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
            let close = v6.find(']').ok_or(UrlError::Host)?;
            let host = &v6[..close];
            if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
                return Err(UrlError::Host);
            }
            let after = &v6[close + 1..];
            let port = match after.strip_prefix(':') {
                Some(p) => Some(p),
                None if after.is_empty() => None,
                None => return Err(UrlError::Host),
            };
            (host.to_ascii_lowercase(), port)
        } else {
            let (h, p) = match authority.rsplit_once(':') {
                Some((h, p)) => (h, Some(p)),
                None => (authority, None),
            };
            if h.is_empty()
                || h.len() > 253
                || h.starts_with(['.', '-'])
                || !h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
            {
                return Err(UrlError::Host);
            }
            (h.to_ascii_lowercase(), p)
        };
        let port = match port {
            None => {
                if tls {
                    443
                } else {
                    80
                }
            }
            Some(p) => match p.parse::<u16>() {
                Ok(n) if n > 0 && !p.starts_with('+') => n,
                _ => return Err(UrlError::Host),
            },
        };
        let mut path = tail.trim_end_matches('/').to_string();
        // Pasted with the API's own path: the address is what comes before it.
        if let Some(p) = path.strip_suffix("/api") {
            path = p.to_string();
        }
        if !path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '~'))
            || path.contains("//")
            || path.split('/').any(|s| s == "..")
        {
            return Err(UrlError::Extra);
        }
        Ok(HomeUrl { tls, host, port, path })
    }

    fn default_port(&self) -> bool {
        self.port == if self.tls { 443 } else { 80 }
    }

    /// The host as it goes in a URL or a `Host:` header (with its port when
    /// it is not the scheme's own).
    pub fn authority(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.default_port() {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }

    /// The address as saved and shown: `http://homeassistant.local:8123`.
    pub fn base(&self) -> String {
        format!(
            "{}://{}{}",
            if self.tls { "https" } else { "http" },
            self.authority(),
            self.path
        )
    }

    /// An API URL on this host: `rest` is a fixed path ("/states").
    pub fn api(&self, rest: &str) -> String {
        format!("{}/api{rest}", self.base())
    }

    /// The WebSocket API's path on this host.
    pub fn ws_path(&self) -> String {
        format!("{}/api/websocket", self.path)
    }
}

/// `domain.object_id`, lower case letters, digits and underscores only: safe
/// to put in a URL path as it is.
pub fn valid_entity_id(id: &str) -> bool {
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    id.len() <= 255 && id.split_once('.').is_some_and(|(d, o)| ok(d) && ok(o))
}

/// The entity's domain ("light" of "light.salon").
pub fn domain_of(id: &str) -> &str {
    id.split_once('.').map_or("", |(d, _)| d)
}

/// The chosen entities, cleaned: valid, once each, at most `max`.
pub fn clean_ids(list: &[String], max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in list {
        let id = id.trim();
        if valid_entity_id(id) && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
        if out.len() >= max {
            break;
        }
    }
    out
}

// ── Tiles ────────────────────────────────────────────────────────────────────

/// What a tile is (and how it is drawn and what a tap does).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TileKind {
    Light,
    /// A switch, a plug (`plug` set), an input boolean.
    Switch,
    Fan,
    Scene,
    Script,
    Cover,
    Climate,
    Camera,
}

impl TileKind {
    /// The kind for an entity's domain; None for what the island cannot show.
    pub fn of_domain(domain: &str) -> Option<TileKind> {
        Some(match domain {
            "light" => TileKind::Light,
            "switch" | "input_boolean" => TileKind::Switch,
            "fan" => TileKind::Fan,
            "scene" => TileKind::Scene,
            "script" => TileKind::Script,
            "cover" => TileKind::Cover,
            "climate" => TileKind::Climate,
            "camera" => TileKind::Camera,
            _ => return None,
        })
    }
}

/// One tile on the island's Casa page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub id: String,
    pub kind: TileKind,
    pub name: String,
    /// Home Assistant's own state ("on", "off", "open", "heat", "idle"…).
    pub state: String,
    /// On (a light, a switch, a fan), open (a cover), not off (a climate);
    /// None for scenes, scripts and cameras.
    pub on: Option<bool>,
    /// Home Assistant knows it (not "unavailable" or "unknown"), and it is there.
    pub available: bool,
    /// A light that can be dimmed.
    pub dimmable: bool,
    /// A light's brightness, 1–100 % while on.
    pub brightness: Option<u8>,
    /// A cover's position, 0 (closed) – 100 (open), when it reports one.
    pub position: Option<u8>,
    /// A climate's room temperature and the one asked for.
    pub current_temp: Option<f64>,
    pub target_temp: Option<f64>,
    /// A switch that is a plug (device class "outlet").
    pub plug: bool,
}

/// What the picker in Settings lists: everything the island can show or
/// alert on, with its name and state.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityInfo {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub state: String,
    /// A tile can show it.
    pub tile: Option<TileKind>,
    /// It can alert (a door, a window, a doorbell, motion…).
    pub alert: Option<AlertKind>,
}

fn attr<'a>(state: &'a Value, key: &str) -> Option<&'a Value> {
    state.get("attributes").and_then(|a| a.get(key))
}

/// The friendly name, or the object id made readable ("cocina_techo" → "Cocina techo").
pub fn name_of(id: &str, state: &Value) -> String {
    if let Some(n) = attr(state, "friendly_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        return n.chars().take(60).collect();
    }
    let object = id.split_once('.').map_or(id, |(_, o)| o).replace('_', " ");
    let mut c = object.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => id.to_string(),
    }
}

fn pct(v: Option<&Value>, max: f64) -> Option<u8> {
    let n = v?.as_f64()?;
    if !n.is_finite() || max <= 0.0 {
        return None;
    }
    Some((n / max * 100.0).round().clamp(0.0, 100.0) as u8)
}

fn temp(v: Option<&Value>) -> Option<f64> {
    v?.as_f64().filter(|t| t.is_finite() && (-100.0..=200.0).contains(t))
}

/// A light can be dimmed: any colour mode but plain on/off (or, from older
/// versions, the brightness feature bit).
fn dimmable(state: &Value) -> bool {
    if let Some(modes) = attr(state, "supported_color_modes").and_then(Value::as_array) {
        return modes.iter().filter_map(Value::as_str).any(|m| m != "onoff");
    }
    attr(state, "supported_features")
        .and_then(Value::as_u64)
        .is_some_and(|f| f & 1 != 0)
}

/// A state object (`{"entity_id", "state", "attributes"}`) as a tile; None
/// for what the island cannot show, or something that is not a state.
pub fn tile_of(state: &Value) -> Option<Tile> {
    let id = state.get("entity_id")?.as_str()?;
    if !valid_entity_id(id) {
        return None;
    }
    let kind = TileKind::of_domain(domain_of(id))?;
    let raw = state.get("state").and_then(Value::as_str).unwrap_or("unknown");
    let available = !matches!(raw, "unavailable" | "unknown");
    let on = match kind {
        TileKind::Light | TileKind::Switch | TileKind::Fan => Some(raw == "on"),
        TileKind::Cover => Some(matches!(raw, "open" | "opening")),
        TileKind::Climate => Some(available && raw != "off"),
        TileKind::Scene | TileKind::Script | TileKind::Camera => None,
    }
    .map(|v| v && available);
    let is_light = kind == TileKind::Light;
    Some(Tile {
        id: id.to_string(),
        kind,
        name: name_of(id, state),
        state: raw.chars().take(40).collect(),
        on,
        available,
        dimmable: is_light && dimmable(state),
        brightness: if is_light && on == Some(true) {
            pct(attr(state, "brightness"), 255.0).map(|b| b.max(1))
        } else {
            None
        },
        position: if kind == TileKind::Cover {
            pct(attr(state, "current_position"), 100.0)
        } else {
            None
        },
        current_temp: if kind == TileKind::Climate {
            temp(attr(state, "current_temperature"))
        } else {
            None
        },
        target_temp: if kind == TileKind::Climate {
            temp(attr(state, "temperature"))
        } else {
            None
        },
        plug: kind == TileKind::Switch && attr(state, "device_class").and_then(Value::as_str) == Some("outlet"),
    })
}

/// A tile for an entity Home Assistant did not list (removed, renamed):
/// greyed out, with its id for a name, so the user sees what went.
pub fn missing_tile(id: &str) -> Option<Tile> {
    tile_of(&json!({ "entity_id": id, "state": "unavailable", "attributes": {} }))
}

/// The tiles for the chosen entities, in the user's order, from
/// `GET /api/states` (an array of state objects).
pub fn tiles(states: &Value, chosen: &[String]) -> Vec<Tile> {
    let list = states.as_array().map(Vec::as_slice).unwrap_or(&[]);
    chosen
        .iter()
        .filter_map(|id| {
            list.iter()
                .find(|s| s.get("entity_id").and_then(Value::as_str) == Some(id.as_str()))
                .and_then(tile_of)
                .or_else(|| missing_tile(id))
        })
        .collect()
}

/// A `state_changed` event's data (`{"entity_id", "new_state", "old_state"}`)
/// applied to the tiles: true when one of them changed.
pub fn apply_change(tiles: &mut [Tile], data: &Value) -> bool {
    let Some(id) = data.get("entity_id").and_then(Value::as_str) else {
        return false;
    };
    let Some(t) = tiles.iter_mut().find(|t| t.id == id) else {
        return false;
    };
    let next = match data.get("new_state") {
        Some(s) if s.is_object() => tile_of(s),
        // Removed from Home Assistant.
        _ => missing_tile(id).map(|m| Tile {
            name: t.name.clone(),
            ..m
        }),
    };
    match next {
        Some(n) if n != *t => {
            *t = n;
            true
        }
        _ => false,
    }
}

/// The states Home Assistant answers a service call with (the entities it
/// changed), applied to the tiles: true when one changed.
pub fn apply_states(tiles: &mut [Tile], changed: &Value) -> bool {
    let mut any = false;
    for s in changed.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let id = s.get("entity_id").cloned().unwrap_or(Value::Null);
        any |= apply_change(tiles, &json!({ "entity_id": id, "new_state": s }));
    }
    any
}

/// Everything the Settings picker can offer, tiles first then sensors, by name.
pub fn list_entities(states: &Value) -> Vec<EntityInfo> {
    let mut out: Vec<EntityInfo> = states
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .filter_map(|s| {
            let id = s.get("entity_id")?.as_str()?;
            if !valid_entity_id(id) {
                return None;
            }
            let domain = domain_of(id);
            let tile = TileKind::of_domain(domain);
            let alert = alert_kind(domain, s);
            if tile.is_none() && alert.is_none() {
                return None;
            }
            Some(EntityInfo {
                id: id.to_string(),
                name: name_of(id, s),
                domain: domain.to_string(),
                state: s
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .take(40)
                    .collect(),
                tile,
                alert,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.tile.is_none(), a.name.to_lowercase(), &a.id).cmp(&(b.tile.is_none(), b.name.to_lowercase(), &b.id)));
    out
}

// ── What a tap does ──────────────────────────────────────────────────────────

/// What the island (or the palette) asks of a tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    Toggle,
    On,
    Off,
    /// A light's brightness, 0–100 % (0 switches it off).
    Brightness(u8),
    /// A scene or a script.
    Run,
    Open,
    Close,
    Stop,
    /// A climate's temperature, half a degree up or down.
    Warmer,
    Cooler,
}

/// The tile a spoken target names ("la luz del salón", "salón", "ventilador"):
/// the one whose name holds every word of the target (accents and case
/// aside, little words left out), lights and switches first; else the one
/// holding the most of them, when it holds at least one meaningful word.
pub fn tile_for<'a>(tiles: &'a [Tile], target: &str) -> Option<&'a Tile> {
    const LITTLE: &[&str] = &[
        "el", "la", "los", "las", "de", "del", "en", "the", "of", "in", "a", "al", "l", "dels", "les", "luz", "luces", "light",
        "lights", "llum", "llums",
    ];
    let words = |s: &str| -> Vec<String> {
        crate::actions::normalize(s)
            .split_whitespace()
            .filter(|w| !LITTLE.contains(w))
            .map(str::to_string)
            .collect()
    };
    let want = words(target);
    let is_light = |t: &Tile| matches!(t.kind, TileKind::Light);
    let says_light = crate::actions::normalize(target)
        .split_whitespace()
        .any(|w| ["luz", "luces", "light", "lights", "llum", "llums"].contains(&w));
    let rank = |t: &Tile| -> (usize, bool) {
        let have = words(&t.name);
        let hits = want
            .iter()
            .filter(|w| have.iter().any(|h| h == *w || h.starts_with(w.as_str())))
            .count();
        (hits, !says_light || is_light(t))
    };
    if want.is_empty() {
        // "enciende la luz": the only light there is.
        let lights: Vec<&Tile> = tiles.iter().filter(|t| is_light(t)).collect();
        return (lights.len() == 1).then(|| lights[0]);
    }
    tiles
        .iter()
        .filter(|t| {
            matches!(
                t.kind,
                TileKind::Light | TileKind::Switch | TileKind::Fan | TileKind::Cover | TileKind::Scene | TileKind::Script
            )
        })
        .map(|t| (rank(t), t))
        .filter(|((hits, kind_ok), _)| *hits > 0 && *kind_ok)
        .max_by_key(|((hits, _), t)| {
            (
                *hits,
                *hits == want.len(),
                matches!(t.kind, TileKind::Light | TileKind::Switch),
            )
        })
        .map(|(_, t)| t)
}

impl Act {
    /// From the page's words (`toggle`, `on`, `brightness` with a value…).
    pub fn parse(action: &str, value: Option<f64>) -> Option<Act> {
        Some(match action {
            "toggle" => Act::Toggle,
            "on" => Act::On,
            "off" => Act::Off,
            "brightness" => Act::Brightness(value.filter(|v| v.is_finite())?.round().clamp(0.0, 100.0) as u8),
            "run" => Act::Run,
            "open" => Act::Open,
            "close" => Act::Close,
            "stop" => Act::Stop,
            "warmer" => Act::Warmer,
            "cooler" => Act::Cooler,
            _ => return None,
        })
    }
}

/// The service to call for `act` on `tile`: its domain, its name and its
/// body. None when the tile cannot do that.
pub fn service_for(tile: &Tile, act: Act) -> Option<(String, &'static str, Value)> {
    let domain = domain_of(&tile.id).to_string();
    let target = json!({ "entity_id": tile.id });
    let service = match (tile.kind, act) {
        (TileKind::Camera, _) => return None,
        (TileKind::Scene | TileKind::Script, Act::Run | Act::Toggle | Act::On) => "turn_on",
        (TileKind::Scene | TileKind::Script, _) => return None,
        (TileKind::Light, Act::Brightness(0)) => "turn_off",
        (TileKind::Light, Act::Brightness(p)) => {
            if !tile.dimmable {
                return None;
            }
            return Some((domain, "turn_on", json!({ "entity_id": tile.id, "brightness_pct": p })));
        }
        (TileKind::Cover, Act::Toggle) => "toggle",
        (TileKind::Cover, Act::Open | Act::On) => "open_cover",
        (TileKind::Cover, Act::Close | Act::Off) => "close_cover",
        (TileKind::Cover, Act::Stop) => "stop_cover",
        (TileKind::Climate, Act::Warmer | Act::Cooler) => {
            let now = tile.target_temp?;
            let step = if act == Act::Warmer { 0.5 } else { -0.5 };
            let next = ((now + step) * 2.0).round() / 2.0;
            return Some((
                domain,
                "set_temperature",
                json!({ "entity_id": tile.id, "temperature": next }),
            ));
        }
        (_, Act::Toggle) => "toggle",
        (_, Act::On) => "turn_on",
        (_, Act::Off) => "turn_off",
        _ => return None,
    };
    Some((domain, service, target))
}

// ── Alerts ───────────────────────────────────────────────────────────────────

/// What a sensor's alert says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AlertKind {
    Door,
    Window,
    Garage,
    Doorbell,
    Motion,
    Smoke,
    Leak,
    /// Any other binary sensor turning on.
    Other,
}

/// Whether (and how) an entity can alert: binary sensors by their device
/// class, and doorbell events.
pub fn alert_kind(domain: &str, state: &Value) -> Option<AlertKind> {
    let class = attr(state, "device_class").and_then(Value::as_str).unwrap_or("");
    match domain {
        "binary_sensor" => {
            // Many doorbells are a plain binary sensor named for what it is.
            let id = state.get("entity_id").and_then(Value::as_str).unwrap_or("");
            if id.contains("doorbell") || id.contains("timbre") {
                return Some(AlertKind::Doorbell);
            }
            Some(match class {
                "door" | "opening" => AlertKind::Door,
                "window" => AlertKind::Window,
                "garage_door" => AlertKind::Garage,
                "motion" | "occupancy" | "presence" => AlertKind::Motion,
                "smoke" | "gas" | "carbon_monoxide" | "heat" => AlertKind::Smoke,
                "moisture" => AlertKind::Leak,
                _ => AlertKind::Other,
            })
        }
        "event" if class == "doorbell" => Some(AlertKind::Doorbell),
        _ => None,
    }
}

/// An alert to show: which sensor, its name, what happened.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub entity: String,
    pub name: String,
    pub kind: AlertKind,
}

/// A `state_changed` event's data that is worth an alert: one of the
/// watched sensors turning on (from off: not at start-up, not coming back
/// from unavailable), or a doorbell pressed (its event entity's state is the
/// time of the last press: a new one is a press).
pub fn alert_of(data: &Value, watched: &[String]) -> Option<Alert> {
    let id = data.get("entity_id")?.as_str()?;
    if !watched.iter().any(|w| w == id) {
        return None;
    }
    let new = data.get("new_state").filter(|s| s.is_object())?;
    let old = data.get("old_state").filter(|s| s.is_object())?;
    let state = |s: &Value| s.get("state").and_then(Value::as_str).unwrap_or("").to_string();
    let (now, was) = (state(new), state(old));
    let domain = domain_of(id);
    let kind = alert_kind(domain, new)?;
    let fired = match domain {
        "binary_sensor" => now == "on" && was == "off",
        "event" => {
            now != was && !matches!(now.as_str(), "unavailable" | "unknown" | "") && !matches!(was.as_str(), "unavailable")
        }
        _ => false,
    };
    fired.then(|| Alert {
        entity: id.to_string(),
        name: name_of(id, new),
        kind,
    })
}

/// Keeps a sensor from alerting more than once per `ALERT_EVERY_MS`.
#[derive(Debug, Default)]
pub struct AlertGate {
    last: Vec<(String, u64)>,
}

impl AlertGate {
    /// True when `entity` may alert at `now_ms` (and remembers it did).
    pub fn allow(&mut self, entity: &str, now_ms: u64) -> bool {
        self.last.retain(|(_, at)| now_ms.saturating_sub(*at) < ALERT_EVERY_MS);
        if self.last.iter().any(|(e, _)| e == entity) {
            return false;
        }
        self.last.push((entity.to_string(), now_ms));
        true
    }
}

// ── The WebSocket API's messages ─────────────────────────────────────────────

pub mod ha {
    //! Home Assistant's WebSocket API: `auth_required` → `auth` →
    //! `auth_ok` / `auth_invalid`, then commands with ids and their results
    //! and events.

    use serde_json::{json, Value};

    /// What Home Assistant said.
    #[derive(Debug, Clone, PartialEq)]
    pub enum Msg {
        AuthRequired,
        AuthOk {
            version: Option<String>,
        },
        AuthInvalid,
        Result {
            id: u64,
            success: bool,
        },
        /// A subscription's event: its `event` object (`event_type`, `data`…).
        Event {
            id: u64,
            event: Value,
        },
        Pong {
            id: u64,
        },
        Other,
    }

    pub fn parse(text: &str) -> Msg {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return Msg::Other;
        };
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
        match v.get("type").and_then(Value::as_str) {
            Some("auth_required") => Msg::AuthRequired,
            Some("auth_ok") => Msg::AuthOk {
                version: v.get("ha_version").and_then(Value::as_str).map(str::to_string),
            },
            Some("auth_invalid") => Msg::AuthInvalid,
            Some("result") => Msg::Result {
                id,
                success: v.get("success").and_then(Value::as_bool).unwrap_or(false),
            },
            Some("event") => Msg::Event {
                id,
                event: v.get("event").cloned().unwrap_or(Value::Null),
            },
            Some("pong") => Msg::Pong { id },
            _ => Msg::Other,
        }
    }

    pub fn auth(token: &str) -> String {
        json!({ "type": "auth", "access_token": token }).to_string()
    }

    pub fn subscribe_state_changed(id: u64) -> String {
        json!({ "id": id, "type": "subscribe_events", "event_type": "state_changed" }).to_string()
    }

    pub fn ping(id: u64) -> String {
        json!({ "id": id, "type": "ping" }).to_string()
    }

    /// A `state_changed` event's data; None for any other event.
    pub fn state_changed(event: &Value) -> Option<&Value> {
        (event.get("event_type").and_then(Value::as_str) == Some("state_changed"))
            .then(|| event.get("data"))
            .flatten()
    }
}

// ── A minimal WebSocket client codec (RFC 6455) ──────────────────────────────

pub mod ws {
    //! Just what a client needs to talk to Home Assistant: the opening
    //! handshake, masked frames out, unmasked frames in (text, continuation,
    //! ping, pong, close), messages up to `MAX_MESSAGE`.

    use base64::Engine;
    use sha1::{Digest, Sha1};

    use super::HomeUrl;

    const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
    /// A message longer than this ends the connection (Home Assistant's
    /// events are a few kilobytes).
    pub const MAX_MESSAGE: usize = 4 << 20;

    pub const TEXT: u8 = 0x1;
    pub const CLOSE: u8 = 0x8;
    pub const PING: u8 = 0x9;
    pub const PONG: u8 = 0xA;

    /// The `Sec-WebSocket-Key` for 16 random bytes.
    pub fn key(random: [u8; 16]) -> String {
        base64::engine::general_purpose::STANDARD.encode(random)
    }

    /// What the server must answer in `Sec-WebSocket-Accept` for `key`.
    pub fn accept_for(key: &str) -> String {
        let mut h = Sha1::new();
        h.update(key.as_bytes());
        h.update(GUID.as_bytes());
        base64::engine::general_purpose::STANDARD.encode(h.finalize())
    }

    /// The opening request.
    pub fn handshake(url: &HomeUrl, key: &str) -> String {
        format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nUser-Agent: ASTRA\r\n\r\n",
            url.ws_path(),
            url.authority()
        )
    }

    /// The answer's head (up to the blank line) says yes: 101 and the right accept.
    pub fn handshake_ok(head: &str, key: &str) -> bool {
        let mut lines = head.split("\r\n");
        let status_ok = lines
            .next()
            .is_some_and(|l| l.starts_with("HTTP/1.1 101") || l.starts_with("HTTP/1.0 101"));
        let want = accept_for(key);
        status_ok
            && lines.any(|l| {
                l.split_once(':')
                    .is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case("sec-websocket-accept") && v.trim() == want)
            })
    }

    /// The HTTP status of the answer's head (401 when the path asks for a login…).
    pub fn status_of(head: &str) -> Option<u16> {
        head.split_whitespace().nth(1)?.parse().ok()
    }

    /// One final frame from the client: masked, as the protocol asks.
    pub fn encode(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 14);
        out.push(0x80 | (opcode & 0x0f));
        let n = payload.len();
        if n < 126 {
            out.push(0x80 | n as u8);
        } else if n <= u16::MAX as usize {
            out.push(0x80 | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        } else {
            out.push(0x80 | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
        out.extend_from_slice(&mask);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        out
    }

    /// What came in, whole.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Frame {
        Text(String),
        Binary,
        Ping(Vec<u8>),
        Pong,
        Close,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum WsError {
        /// A frame the protocol does not allow (or not UTF-8 text).
        Protocol,
        TooLarge,
    }

    /// Reads frames from the bytes as they come, joining fragments.
    #[derive(Debug, Default)]
    pub struct Decoder {
        buf: Vec<u8>,
        /// A fragmented message being put together: its opcode and bytes.
        partial: Option<(u8, Vec<u8>)>,
    }

    impl Decoder {
        pub fn push(&mut self, bytes: &[u8]) {
            self.buf.extend_from_slice(bytes);
        }

        /// The next whole frame, if the bytes so far hold one.
        pub fn next_frame(&mut self) -> Result<Option<Frame>, WsError> {
            loop {
                let b = &self.buf;
                if b.len() < 2 {
                    return Ok(None);
                }
                let fin = b[0] & 0x80 != 0;
                if b[0] & 0x70 != 0 {
                    return Err(WsError::Protocol);
                }
                let opcode = b[0] & 0x0f;
                let masked = b[1] & 0x80 != 0;
                let (len, mut at) = match b[1] & 0x7f {
                    126 => {
                        if b.len() < 4 {
                            return Ok(None);
                        }
                        (u16::from_be_bytes([b[2], b[3]]) as u64, 4)
                    }
                    127 => {
                        if b.len() < 10 {
                            return Ok(None);
                        }
                        let mut n = [0u8; 8];
                        n.copy_from_slice(&b[2..10]);
                        (u64::from_be_bytes(n), 10)
                    }
                    n => (n as u64, 2),
                };
                if len > MAX_MESSAGE as u64 {
                    return Err(WsError::TooLarge);
                }
                let mask = if masked {
                    if b.len() < at + 4 {
                        return Ok(None);
                    }
                    let m = [b[at], b[at + 1], b[at + 2], b[at + 3]];
                    at += 4;
                    Some(m)
                } else {
                    None
                };
                let end = at + len as usize;
                if b.len() < end {
                    return Ok(None);
                }
                let mut payload = b[at..end].to_vec();
                self.buf.drain(..end);
                if let Some(m) = mask {
                    for (i, x) in payload.iter_mut().enumerate() {
                        *x ^= m[i % 4];
                    }
                }
                let control = opcode & 0x8 != 0;
                if control && (!fin || payload.len() > 125) {
                    return Err(WsError::Protocol);
                }
                match opcode {
                    PING => return Ok(Some(Frame::Ping(payload))),
                    PONG => return Ok(Some(Frame::Pong)),
                    CLOSE => return Ok(Some(Frame::Close)),
                    0x0 => {
                        let Some((op, mut whole)) = self.partial.take() else {
                            return Err(WsError::Protocol);
                        };
                        if whole.len() + payload.len() > MAX_MESSAGE {
                            return Err(WsError::TooLarge);
                        }
                        whole.extend_from_slice(&payload);
                        if fin {
                            return finish(op, whole).map(Some);
                        }
                        self.partial = Some((op, whole));
                    }
                    0x1 | 0x2 => {
                        if self.partial.is_some() {
                            return Err(WsError::Protocol);
                        }
                        if fin {
                            return finish(opcode, payload).map(Some);
                        }
                        self.partial = Some((opcode, payload));
                    }
                    _ => return Err(WsError::Protocol),
                }
            }
        }
    }

    fn finish(opcode: u8, bytes: Vec<u8>) -> Result<Frame, WsError> {
        if opcode == TEXT {
            String::from_utf8(bytes).map(Frame::Text).map_err(|_| WsError::Protocol)
        } else {
            Ok(Frame::Binary)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `GET /api/states` answers, trimmed from a real Home Assistant 2024.x.
    const STATES: &str = r#"[
      {"entity_id":"light.salon","state":"on","attributes":{"supported_color_modes":["color_temp","hs"],"color_mode":"color_temp","brightness":128,"friendly_name":"Luz salón","supported_features":44},"last_changed":"2026-12-05T10:00:00+00:00"},
      {"entity_id":"light.pasillo","state":"off","attributes":{"supported_color_modes":["onoff"],"brightness":null,"friendly_name":"Pasillo"}},
      {"entity_id":"light.vieja","state":"off","attributes":{"supported_features":1}},
      {"entity_id":"switch.enchufe_tele","state":"off","attributes":{"device_class":"outlet","friendly_name":"Enchufe tele"}},
      {"entity_id":"input_boolean.modo_cine","state":"on","attributes":{"friendly_name":"Modo cine"}},
      {"entity_id":"scene.noche","state":"2026-12-04T22:00:00+00:00","attributes":{"friendly_name":"Noche"}},
      {"entity_id":"script.regar","state":"off","attributes":{"friendly_name":"Regar"}},
      {"entity_id":"cover.persiana","state":"open","attributes":{"current_position":62,"device_class":"shutter","friendly_name":"Persiana"}},
      {"entity_id":"climate.termostato","state":"heat","attributes":{"current_temperature":19.5,"temperature":21,"hvac_modes":["off","heat"],"friendly_name":"Termostato"}},
      {"entity_id":"camera.puerta","state":"idle","attributes":{"access_token":"abc","entity_picture":"/api/camera_proxy/camera.puerta?token=abc","friendly_name":"Cámara puerta"}},
      {"entity_id":"binary_sensor.puerta_entrada","state":"off","attributes":{"device_class":"door","friendly_name":"Puerta de entrada"}},
      {"entity_id":"event.timbre","state":"2026-12-05T09:00:00.000+00:00","attributes":{"device_class":"doorbell","event_types":["ring"],"friendly_name":"Timbre"}},
      {"entity_id":"sensor.temperatura","state":"21.3","attributes":{"unit_of_measurement":"°C"}},
      {"entity_id":"fan.ventilador","state":"unavailable","attributes":{"friendly_name":"Ventilador"}},
      {"entity_id":"light.Bad Id","state":"on","attributes":{}}
    ]"#;

    fn states() -> Value {
        serde_json::from_str(STATES).unwrap()
    }

    #[test]
    fn a_spoken_target_finds_its_tile() {
        let states: Value = serde_json::from_str(STATES).unwrap();
        let chosen: Vec<String> = [
            "light.salon",
            "light.pasillo",
            "switch.enchufe_tele",
            "cover.persiana",
            "scene.noche",
        ]
        .map(String::from)
        .to_vec();
        let t = tiles(&states, &chosen);
        let id = |target: &str| tile_for(&t, target).map(|x| x.id.as_str());
        assert_eq!(id("la luz del salón"), Some("light.salon"));
        assert_eq!(id("salon"), Some("light.salon"));
        assert_eq!(id("el pasillo"), Some("light.pasillo"));
        assert_eq!(id("el enchufe de la tele"), Some("switch.enchufe_tele"));
        assert_eq!(id("la persiana"), Some("cover.persiana"));
        assert_eq!(id("la cocina"), None);
        // "Enciende la luz" with two lights: which one is not known.
        assert_eq!(id("la luz"), None);
    }

    #[test]
    fn addresses_are_http_or_https_on_one_host() {
        let u = HomeUrl::parse("http://homeassistant.local:8123").unwrap();
        assert_eq!(
            (u.tls, u.host.as_str(), u.port, u.path.as_str()),
            (false, "homeassistant.local", 8123, "")
        );
        assert_eq!(u.base(), "http://homeassistant.local:8123");
        assert_eq!(u.api("/states"), "http://homeassistant.local:8123/api/states");
        assert_eq!(u.ws_path(), "/api/websocket");
        // No scheme: http; trailing slashes and a pasted /api go.
        assert_eq!(
            HomeUrl::parse(" 192.168.1.10:8123/ ").unwrap().base(),
            "http://192.168.1.10:8123"
        );
        assert_eq!(
            HomeUrl::parse("https://casa.example.org/api/").unwrap().base(),
            "https://casa.example.org"
        );
        // Behind a proxy, under a path; upper case host and scheme.
        let p = HomeUrl::parse("HTTPS://Casa.Example.org:8443/ha").unwrap();
        assert_eq!(p.base(), "https://casa.example.org:8443/ha");
        assert_eq!(p.ws_path(), "/ha/api/websocket");
        assert_eq!(p.authority(), "casa.example.org:8443");
        // Default ports are not written.
        assert_eq!(
            HomeUrl::parse("https://x.ui.nabu.casa:443").unwrap().base(),
            "https://x.ui.nabu.casa"
        );
        // IPv6.
        let v6 = HomeUrl::parse("http://[fd00::1]:8123").unwrap();
        assert_eq!((v6.host.as_str(), v6.authority()), ("fd00::1", "[fd00::1]:8123".to_string()));
        // Refused.
        for (bad, why) in [
            ("", UrlError::Empty),
            ("ftp://casa:21", UrlError::Scheme),
            ("file:///etc/passwd", UrlError::Scheme),
            ("javascript://x", UrlError::Scheme),
            ("http://user:pass@casa:8123", UrlError::Credentials),
            ("http://casa:8123/?next=http://evil", UrlError::Extra),
            ("http://casa:8123#x", UrlError::Extra),
            ("http://casa:8123/../x", UrlError::Extra),
            ("http://casa:99999", UrlError::Host),
            ("http://casa:0", UrlError::Host),
            ("http://:8123", UrlError::Host),
            ("http://ca sa:8123", UrlError::Host),
            ("http://casa%2f.evil", UrlError::Host),
            ("http://[zz::1]", UrlError::Host),
        ] {
            assert_eq!(HomeUrl::parse(bad), Err(why), "{bad}");
        }
    }

    #[test]
    fn entity_ids_are_safe_for_a_path() {
        assert!(valid_entity_id("light.salon") && valid_entity_id("binary_sensor.puerta_1"));
        for bad in [
            "light",
            ".x",
            "light.",
            "Light.salon",
            "light.sa lon",
            "light.a/../b",
            "light.a?b",
            "a.b.c",
        ] {
            assert!(!valid_entity_id(bad), "{bad}");
        }
        let ids: Vec<String> = ["light.a", "light.a", "bad id", "switch.b", "scene.c"]
            .map(String::from)
            .to_vec();
        assert_eq!(clean_ids(&ids, 2), vec!["light.a".to_string(), "switch.b".to_string()]);
    }

    #[test]
    fn states_become_tiles_in_the_users_order() {
        let chosen: Vec<String> = [
            "climate.termostato",
            "light.salon",
            "light.pasillo",
            "switch.enchufe_tele",
            "cover.persiana",
            "scene.noche",
            "camera.puerta",
            "light.borrada",
        ]
        .map(String::from)
        .to_vec();
        let t = tiles(&states(), &chosen);
        assert_eq!(
            t.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            chosen.iter().map(String::as_str).collect::<Vec<_>>()
        );
        let climate = &t[0];
        assert_eq!(
            (climate.kind, climate.on, climate.current_temp, climate.target_temp),
            (TileKind::Climate, Some(true), Some(19.5), Some(21.0))
        );
        let salon = &t[1];
        assert_eq!(salon.name, "Luz salón");
        assert_eq!((salon.on, salon.dimmable, salon.brightness), (Some(true), true, Some(50)));
        let pasillo = &t[2];
        assert_eq!((pasillo.on, pasillo.dimmable, pasillo.brightness), (Some(false), false, None));
        assert!(t[3].plug && t[3].kind == TileKind::Switch && t[3].on == Some(false));
        assert_eq!((t[4].on, t[4].position), (Some(true), Some(62)));
        assert_eq!((t[5].kind, t[5].on), (TileKind::Scene, None));
        assert_eq!(t[6].kind, TileKind::Camera);
        // Gone from Home Assistant: still there, greyed out, under its id.
        let gone = &t[7];
        assert!(!gone.available && gone.on == Some(false) && gone.name == "Borrada");
    }

    #[test]
    fn odd_states_are_read_safely() {
        let fan = tile_of(&states()[13]).unwrap();
        assert!(!fan.available && fan.on == Some(false));
        // An older light with the brightness bit.
        assert!(tile_of(&states()[2]).unwrap().dimmable);
        assert_eq!(tile_of(&states()[2]).unwrap().name, "Vieja");
        // Not a tile: sensors, sensors that alert, bad ids, garbage.
        for i in [10, 11, 12, 14] {
            assert!(tile_of(&states()[i]).is_none(), "{i}");
        }
        assert!(tile_of(&json!(null)).is_none() && tile_of(&json!({"entity_id": 3})).is_none());
        assert!(tiles(&json!({"message": "x"}), &["light.a".to_string()])[0].name == "A");
        // A light on at the lowest brightness is 1 %, not 0.
        let dim = tile_of(
            &json!({"entity_id":"light.x","state":"on","attributes":{"brightness":1,"supported_color_modes":["brightness"]}}),
        )
        .unwrap();
        assert_eq!(dim.brightness, Some(1));
        // A climate off; a temperature that is not a number.
        let off = tile_of(
            &json!({"entity_id":"climate.x","state":"off","attributes":{"temperature":"21","current_temperature":1e300}}),
        )
        .unwrap();
        assert_eq!((off.on, off.target_temp, off.current_temp), (Some(false), None, None));
    }

    #[test]
    fn events_change_only_the_chosen_tiles() {
        let mut t = tiles(&states(), &["light.salon".to_string(), "cover.persiana".to_string()]);
        let off = json!({"entity_id":"light.salon","old_state":states()[0],"new_state":{"entity_id":"light.salon","state":"off","attributes":{"supported_color_modes":["hs"],"friendly_name":"Luz salón"}}});
        assert!(apply_change(&mut t, &off));
        assert_eq!((t[0].on, t[0].brightness), (Some(false), None));
        // The same again: nothing changes.
        assert!(!apply_change(&mut t, &off));
        // Something not chosen.
        assert!(!apply_change(
            &mut t,
            &json!({"entity_id":"light.pasillo","new_state":states()[1]})
        ));
        // Removed: greyed, keeps its name.
        assert!(apply_change(&mut t, &json!({"entity_id":"cover.persiana","new_state":null})));
        assert!(!t[1].available && t[1].name == "Persiana");
        // A service call's answer.
        let mut t = tiles(&states(), &["light.pasillo".to_string()]);
        assert!(apply_states(
            &mut t,
            &json!([{"entity_id":"light.pasillo","state":"on","attributes":{"friendly_name":"Pasillo"}}])
        ));
        assert_eq!(t[0].on, Some(true));
        assert!(!apply_states(&mut t, &json!({"not": "a list"})));
    }

    #[test]
    fn the_picker_lists_what_can_show_or_alert() {
        let l = list_entities(&states());
        let ids: Vec<&str> = l.iter().map(|e| e.id.as_str()).collect();
        assert!(!ids.contains(&"sensor.temperatura") && !ids.contains(&"light.Bad Id"));
        // Tiles first (by name), then sensors.
        let first_sensor = l.iter().position(|e| e.tile.is_none()).unwrap();
        assert!(l[..first_sensor].iter().all(|e| e.tile.is_some()));
        assert_eq!(l[0].name, "Cámara puerta");
        let door = l.iter().find(|e| e.id == "binary_sensor.puerta_entrada").unwrap();
        assert_eq!((door.alert, door.domain.as_str()), (Some(AlertKind::Door), "binary_sensor"));
        assert_eq!(
            l.iter().find(|e| e.id == "event.timbre").unwrap().alert,
            Some(AlertKind::Doorbell)
        );
        assert_eq!(l.len(), 14 - 1);
    }

    #[test]
    fn each_tap_calls_the_right_service() {
        let all = tiles(
            &states(),
            &[
                "light.salon",
                "light.pasillo",
                "switch.enchufe_tele",
                "input_boolean.modo_cine",
                "scene.noche",
                "script.regar",
                "cover.persiana",
                "climate.termostato",
                "camera.puerta",
            ]
            .map(String::from),
        );
        let call = |i: usize, a: Act| service_for(&all[i], a);
        assert_eq!(
            call(0, Act::Toggle),
            Some(("light".into(), "toggle", json!({"entity_id":"light.salon"})))
        );
        assert_eq!(
            call(0, Act::Brightness(30)),
            Some((
                "light".into(),
                "turn_on",
                json!({"entity_id":"light.salon","brightness_pct":30})
            ))
        );
        assert_eq!(call(0, Act::Brightness(0)).unwrap().1, "turn_off");
        // Not dimmable: no brightness.
        assert_eq!(call(1, Act::Brightness(30)), None);
        assert_eq!(
            call(2, Act::On).unwrap(),
            ("switch".into(), "turn_on", json!({"entity_id":"switch.enchufe_tele"}))
        );
        assert_eq!(call(3, Act::Toggle).unwrap().0, "input_boolean");
        assert_eq!(
            call(4, Act::Run).unwrap(),
            ("scene".into(), "turn_on", json!({"entity_id":"scene.noche"}))
        );
        assert_eq!(call(4, Act::Off), None);
        assert_eq!(
            call(5, Act::Toggle).unwrap(),
            ("script".into(), "turn_on", json!({"entity_id":"script.regar"}))
        );
        assert_eq!(call(6, Act::Toggle).unwrap().1, "toggle");
        assert_eq!(call(6, Act::Close).unwrap().1, "close_cover");
        assert_eq!(call(6, Act::Stop).unwrap().1, "stop_cover");
        assert_eq!(
            call(7, Act::Warmer).unwrap(),
            (
                "climate".into(),
                "set_temperature",
                json!({"entity_id":"climate.termostato","temperature":21.5})
            )
        );
        assert_eq!(call(7, Act::Cooler).unwrap().2["temperature"], json!(20.5));
        assert_eq!(call(7, Act::Off).unwrap().1, "turn_off");
        assert_eq!(call(8, Act::Toggle), None);
        // The page's words.
        assert_eq!(Act::parse("brightness", Some(140.0)), Some(Act::Brightness(100)));
        assert_eq!(Act::parse("brightness", None), None);
        assert_eq!(Act::parse("brightness", Some(f64::NAN)), None);
        assert_eq!(Act::parse("rm -rf", None), None);
    }

    #[test]
    fn alerts_come_from_watched_sensors_turning_on() {
        let watched = vec!["binary_sensor.puerta_entrada".to_string(), "event.timbre".to_string()];
        let door = |was: &str, now: &str| {
            json!({"entity_id":"binary_sensor.puerta_entrada",
                "old_state":{"entity_id":"binary_sensor.puerta_entrada","state":was,"attributes":{"device_class":"door"}},
                "new_state":{"entity_id":"binary_sensor.puerta_entrada","state":now,"attributes":{"device_class":"door","friendly_name":"Puerta de entrada"}}})
        };
        assert_eq!(
            alert_of(&door("off", "on"), &watched),
            Some(Alert {
                entity: "binary_sensor.puerta_entrada".into(),
                name: "Puerta de entrada".into(),
                kind: AlertKind::Door
            })
        );
        // Closing, coming back from unavailable, not watched: nothing.
        assert_eq!(alert_of(&door("on", "off"), &watched), None);
        assert_eq!(alert_of(&door("unavailable", "on"), &watched), None);
        assert_eq!(alert_of(&door("off", "on"), &[]), None);
        // At start-up there is no old state.
        assert_eq!(
            alert_of(
                &json!({"entity_id":"binary_sensor.puerta_entrada","old_state":null,"new_state":door("off","on")["new_state"]}),
                &watched
            ),
            None
        );
        // The doorbell: a new time is a press.
        let bell = |was: &str, now: &str| {
            json!({"entity_id":"event.timbre",
                "old_state":{"entity_id":"event.timbre","state":was,"attributes":{"device_class":"doorbell"}},
                "new_state":{"entity_id":"event.timbre","state":now,"attributes":{"device_class":"doorbell","friendly_name":"Timbre"}}})
        };
        assert_eq!(
            alert_of(&bell("2026-12-05T09:00:00Z", "2026-12-05T10:00:00Z"), &watched)
                .unwrap()
                .kind,
            AlertKind::Doorbell
        );
        assert_eq!(alert_of(&bell("unavailable", "2026-12-05T10:00:00Z"), &watched), None);
        assert_eq!(alert_of(&bell("2026-12-05T10:00:00Z", "unavailable"), &watched), None);
        // Kinds by device class.
        let kind = |c: &str| alert_kind("binary_sensor", &json!({"attributes":{"device_class":c}}));
        assert_eq!(kind("window"), Some(AlertKind::Window));
        assert_eq!(kind("garage_door"), Some(AlertKind::Garage));
        assert_eq!(kind("occupancy"), Some(AlertKind::Motion));
        assert_eq!(kind("moisture"), Some(AlertKind::Leak));
        assert_eq!(kind("smoke"), Some(AlertKind::Smoke));
        assert_eq!(kind("plug"), Some(AlertKind::Other));
        assert_eq!(alert_kind("event", &json!({"attributes":{"device_class":"button"}})), None);
        assert_eq!(
            alert_kind(
                "binary_sensor",
                &json!({"entity_id":"binary_sensor.timbre_portal","attributes":{"device_class":"occupancy"}})
            ),
            Some(AlertKind::Doorbell)
        );
    }

    #[test]
    fn a_sensor_alerts_once_in_a_while() {
        let mut g = AlertGate::default();
        assert!(g.allow("binary_sensor.a", 1_000));
        assert!(!g.allow("binary_sensor.a", 20_000));
        assert!(g.allow("binary_sensor.b", 20_000));
        assert!(g.allow("binary_sensor.a", 1_000 + ALERT_EVERY_MS));
    }

    #[test]
    fn websocket_api_messages() {
        assert_eq!(
            ha::parse(r#"{"type":"auth_required","ha_version":"2024.12.1"}"#),
            ha::Msg::AuthRequired
        );
        assert_eq!(
            ha::parse(r#"{"type":"auth_ok","ha_version":"2024.12.1"}"#),
            ha::Msg::AuthOk {
                version: Some("2024.12.1".into())
            }
        );
        assert_eq!(
            ha::parse(r#"{"type":"auth_invalid","message":"Invalid access"}"#),
            ha::Msg::AuthInvalid
        );
        assert_eq!(
            ha::parse(r#"{"id":1,"type":"result","success":true,"result":null}"#),
            ha::Msg::Result { id: 1, success: true }
        );
        assert_eq!(ha::parse(r#"{"id":7,"type":"pong"}"#), ha::Msg::Pong { id: 7 });
        assert_eq!(ha::parse("not json"), ha::Msg::Other);
        let ev = ha::parse(
            r#"{"id":1,"type":"event","event":{"event_type":"state_changed","data":{"entity_id":"light.salon","new_state":null}}}"#,
        );
        let ha::Msg::Event { id, event } = ev else {
            panic!("an event")
        };
        assert_eq!(id, 1);
        assert_eq!(ha::state_changed(&event).unwrap()["entity_id"], "light.salon");
        assert!(ha::state_changed(&json!({"event_type":"call_service","data":{}})).is_none());
        let auth: Value = serde_json::from_str(&ha::auth("tok")).unwrap();
        assert_eq!(auth, json!({"type":"auth","access_token":"tok"}));
        let sub: Value = serde_json::from_str(&ha::subscribe_state_changed(1)).unwrap();
        assert_eq!(sub, json!({"id":1,"type":"subscribe_events","event_type":"state_changed"}));
    }

    #[test]
    fn websocket_handshake() {
        // RFC 6455's own example.
        assert_eq!(ws::accept_for("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        let key = ws::key(*b"the sample nonce");
        assert_eq!(key, "dGhlIHNhbXBsZSBub25jZQ==");
        let url = HomeUrl::parse("http://homeassistant.local:8123/ha").unwrap();
        let req = ws::handshake(&url, &key);
        assert!(req.starts_with("GET /ha/api/websocket HTTP/1.1\r\nHost: homeassistant.local:8123\r\n"));
        assert!(req.ends_with("\r\n\r\n") && !req.contains("Authorization"));
        let ok = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nsec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";
        assert!(ws::handshake_ok(ok, &key));
        assert!(!ws::handshake_ok(&ok.replace("s3pP", "xxxx"), &key));
        assert!(!ws::handshake_ok("HTTP/1.1 401 Unauthorized\r\n", &key));
        assert_eq!(ws::status_of("HTTP/1.1 404 Not Found"), Some(404));
    }

    #[test]
    fn websocket_frames() {
        // Out: masked, with the right lengths.
        let f = ws::encode(ws::TEXT, b"Hello", [0x37, 0xfa, 0x21, 0x3d]);
        assert_eq!(f, vec![0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58]);
        assert_eq!(&ws::encode(ws::TEXT, &[b'a'; 300], [0; 4])[..4], &[0x81, 0xfe, 0x01, 0x2c]);
        assert_eq!(&ws::encode(ws::TEXT, &vec![b'a'; 70_000], [0; 4])[..2], &[0x81, 0xff]);
        // In: whole, split, fragmented, control frames between fragments.
        let mut d = ws::Decoder::default();
        d.push(&[0x81, 0x05, b'H', b'e']);
        assert_eq!(d.next_frame(), Ok(None));
        d.push(b"llo");
        assert_eq!(d.next_frame(), Ok(Some(ws::Frame::Text("Hello".into()))));
        assert_eq!(d.next_frame(), Ok(None));
        d.push(&[0x01, 0x03, b'H', b'e', b'l', 0x89, 0x01, b'x', 0x80, 0x02, b'l', b'o']);
        assert_eq!(d.next_frame(), Ok(Some(ws::Frame::Ping(vec![b'x']))));
        assert_eq!(d.next_frame(), Ok(Some(ws::Frame::Text("Hello".into()))));
        // A 16-bit length, and a masked one (servers should not, but it reads).
        let mut long = vec![0x81, 0x7e, 0x01, 0x2c];
        long.extend(vec![b'z'; 300]);
        d.push(&long);
        assert!(matches!(d.next_frame(), Ok(Some(ws::Frame::Text(t))) if t.len() == 300));
        let masked = ws::encode(ws::TEXT, b"{}", [1, 2, 3, 4]);
        d.push(&masked);
        assert_eq!(d.next_frame(), Ok(Some(ws::Frame::Text("{}".into()))));
        d.push(&[0x88, 0x00]);
        assert_eq!(d.next_frame(), Ok(Some(ws::Frame::Close)));
        // Refused: a continuation with nothing to continue, reserved bits, bad
        // UTF-8, a huge length.
        for bad in [
            vec![0x80, 0x00],
            vec![0xc1, 0x00],
            vec![0x81, 0x02, 0xff, 0xfe],
            vec![0x81, 0x7f, 0, 0, 0, 1, 0, 0, 0, 0],
        ] {
            let mut d = ws::Decoder::default();
            d.push(&bad);
            assert!(d.next_frame().is_err(), "{bad:?}");
        }
    }
}
