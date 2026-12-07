//! AirPods and Beats as the iPhone shows them: which model, the battery of
//! each bud and of the case, what is charging, whether the lid is open — read
//! from the "Proximity Pairing" message they broadcast over Bluetooth LE.
//! Pure: the platform hands over the manufacturer data of Apple's
//! advertisements (`astra_platform::ble`), the app decides when to show it.
//!
//! # The message
//!
//! Apple's manufacturer data (company id 0x004C) is a list of
//! type-length-value messages; type 0x07 is Proximity Pairing. Its layout is
//! not published by Apple; it is the one reverse-engineered by the community:
//!
//! - Celosia & Cunche, "Discontinued Privacy: Personal Data Leaks in Apple
//!   Bluetooth-Low-Energy Continuity Protocols", PoPETs 2020 (1), and the
//!   furiousMAC / rspaulino "continuity" notes
//!   (github.com/furiousMAC/continuity, `messages/proximity_pairing.md`);
//! - OpenPods (github.com/adolfintel/OpenPods): the battery nibbles, the
//!   charging bits and the "flipped" bit;
//! - AirPodsDesktop (github.com/SpriteOvO/AirPodsDesktop,
//!   `Source/Core/AppleCP.h`/`.cpp`): the status and lid bit fields and the
//!   model ids; LibrePods and MagicPods read the same fields;
//! - CAPod (github.com/d4rken-org/capod, `pods/core/apple/ble/devices/
//!   DualApplePods.kt` and its tests `DualApplePodsTest.kt`,
//!   `AirPodsPro2UsbcTest.kt`, `AirPodsMaxTest.kt`): real captures, the
//!   in-ear bits swapping again for a bud broadcasting from inside the case
//!   (bit 6), the lid byte only to be believed from a bud in the case (its
//!   issue #598: a phantom "open" from the bud outside), and the connection
//!   state in the suffix byte. The tests below use its captures.
//!
//! After the type (0x07) and length (25 today) bytes:
//!
//! | byte | what |
//! |------|------|
//! | 0    | prefix (0x01) |
//! | 1–2  | model id, little-endian (0x200E = AirPods Pro) |
//! | 3    | status: bit 1 this bud in ear, bit 2 both in the case, bit 3 the other bud in ear, bit 4 one bud in the case, bit 5 the left bud is the primary, bit 6 this bud is in the case |
//! | 4    | low nibble the primary bud's battery, high nibble the other's (0–10 → ×10 %, more = full, 15 = unknown) |
//! | 5    | low nibble the case's battery; bit 4 the primary charging, bit 5 the other charging, bit 6 the case charging |
//! | 6    | lid: bits 0–2 a counter of openings, bit 3 closed |
//! | 7    | colour |
//! | 8    | AirPods: connection state (0 none, 4 idle, 5 music, 6 call, 7 ringing, 9 hanging up) |
//! | 9–24 | encrypted (battery to the owner's iPhone; not used) |
//!
//! The batteries and charging bits are the primary bud's first: the right
//! one unless bit 5 says left (the "flipped" case of OpenPods). The in-ear
//! bits follow the same bud, except from a bud inside the case (bit 6),
//! where they swap once more (CAPod). The lid bit is only right from a bud
//! in the case (bit 6) or with both in it (bit 2); from the bud outside it
//! is stale. Headphones (AirPods Max, most Beats) have one battery: the
//! low nibble.
//!
//! Nothing here identifies a person: the address rotates and the encrypted
//! part is never read. ASTRA keeps only the last reading in memory.

use serde::Serialize;

/// Apple's Bluetooth SIG company identifier.
pub const APPLE: u16 = 0x004C;
/// The Proximity Pairing message type.
pub const PROXIMITY_PAIRING: u8 = 0x07;
/// The weakest signal taken: about a metre or two away, so the AirPods on the
/// table, not a stranger's on the train.
pub const MIN_RSSI: i16 = -60;

/// What the island draws for a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// Buds with a long stem in a short wide case (AirPods 1–4).
    AirPods,
    /// Buds with a short stem and ear tips in a wide case (AirPods Pro).
    AirPodsPro,
    /// Over-ear headphones (AirPods Max, Beats Solo/Studio).
    Headphones,
    /// Round buds in a pill-shaped case (Beats Studio Buds, Fit Pro, Powerbeats Pro…).
    Beats,
    /// A neckband or buds on a cable: one battery, no case (BeatsX, Flex, Powerbeats 3/4).
    Neckband,
}

impl Shape {
    /// Whether it has two buds and a case (else one battery).
    pub fn has_case(self) -> bool {
        matches!(self, Shape::AirPods | Shape::AirPodsPro | Shape::Beats)
    }
}

/// A known model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: u16,
    /// Its name as Apple writes it (product names, not translated).
    pub name: &'static str,
    pub shape: Shape,
    /// The words a paired device's name has for this model ("AirPods Pro"
    /// in "AirPods Pro de Jose"): to tell the user's own from others.
    #[serde(skip)]
    pub family: &'static str,
}

const fn m(id: u16, name: &'static str, shape: Shape, family: &'static str) -> Model {
    Model { id, name, shape, family }
}

/// The models known (AirPodsDesktop's and CAPod's tables, and the Beats ids
/// the community lists: Apple's Bluetooth product ids).
pub const MODELS: &[Model] = &[
    m(0x2002, "AirPods", Shape::AirPods, "AirPods"),
    m(0x200F, "AirPods (2.ª gen.)", Shape::AirPods, "AirPods"),
    m(0x2013, "AirPods (3.ª gen.)", Shape::AirPods, "AirPods"),
    m(0x2019, "AirPods 4", Shape::AirPods, "AirPods"),
    m(0x201B, "AirPods 4", Shape::AirPods, "AirPods"),
    m(0x200E, "AirPods Pro", Shape::AirPodsPro, "AirPods Pro"),
    m(0x2014, "AirPods Pro 2", Shape::AirPodsPro, "AirPods Pro"),
    m(0x2024, "AirPods Pro 2", Shape::AirPodsPro, "AirPods Pro"),
    m(0x2027, "AirPods Pro 3", Shape::AirPodsPro, "AirPods Pro"),
    m(0x200A, "AirPods Max", Shape::Headphones, "AirPods Max"),
    m(0x201F, "AirPods Max", Shape::Headphones, "AirPods Max"),
    m(0x2003, "Powerbeats3", Shape::Neckband, "Powerbeats"),
    m(0x2005, "BeatsX", Shape::Neckband, "BeatsX"),
    m(0x2006, "Beats Solo3", Shape::Headphones, "Solo"),
    m(0x2009, "Beats Studio3", Shape::Headphones, "Studio3"),
    m(0x200B, "Powerbeats Pro", Shape::Beats, "Powerbeats Pro"),
    m(0x200C, "Beats Solo Pro", Shape::Headphones, "Solo Pro"),
    m(0x200D, "Powerbeats", Shape::Neckband, "Powerbeats"),
    m(0x2010, "Beats Flex", Shape::Neckband, "Flex"),
    m(0x2011, "Beats Studio Buds", Shape::Beats, "Studio Buds"),
    m(0x2012, "Beats Fit Pro", Shape::Beats, "Fit Pro"),
    m(0x2016, "Beats Studio Buds +", Shape::Beats, "Studio Buds"),
    m(0x2017, "Beats Studio Pro", Shape::Headphones, "Studio Pro"),
    m(0x201D, "Powerbeats Pro 2", Shape::Beats, "Powerbeats Pro"),
    m(0x2025, "Beats Solo 4", Shape::Headphones, "Solo 4"),
    m(0x2026, "Beats Solo Buds", Shape::Beats, "Solo Buds"),
];

/// The model with this id; an unknown one (a newer model) is drawn as
/// AirPods, named generically by the page.
pub fn model(id: u16) -> Model {
    MODELS.iter().copied().find(|m| m.id == id).unwrap_or(Model {
        id,
        name: "",
        shape: Shape::AirPods,
        family: "AirPods",
    })
}

/// The listening modes a model has (Settings and the Sound page offer only
/// these): every one with noise cancellation also has Off and Transparency
/// but the Beats Studio3; Adaptive is AirPods Pro 2 and 3's and AirPods 4
/// with noise cancellation's (CAPod's `PodModel` features, Apple's pages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoiseSupport {
    pub anc: bool,
    pub transparency: bool,
    pub adaptive: bool,
}

impl Model {
    /// What noise control this model has (none: no listening modes).
    pub fn noise(&self) -> NoiseSupport {
        let (anc, transparency, adaptive) = match self.id {
            // AirPods Pro 2 (Lightning, USB-C), Pro 3, AirPods 4 with ANC.
            0x2014 | 0x2024 | 0x2027 | 0x201B => (true, true, true),
            // AirPods Pro, AirPods Max, Beats with ANC and Transparency.
            0x200E | 0x200A | 0x201F | 0x200C | 0x2011 | 0x2012 | 0x2016 | 0x2017 | 0x201D => (true, true, false),
            // Beats Studio3: noise cancellation on or off.
            0x2009 => (true, false, false),
            _ => (false, false, false),
        };
        NoiseSupport {
            anc,
            transparency,
            adaptive,
        }
    }
}

/// One battery: its level and whether it charges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    /// 0–100, in steps of 10 (what the message has).
    pub percent: u8,
    pub charging: bool,
}

/// One bud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bud {
    /// None: not known (out of reach of the case, or not said).
    pub level: Option<Level>,
    pub in_ear: bool,
}

/// What one Proximity Pairing message says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub model: Model,
    /// Buds (with a case) only.
    pub left: Option<Bud>,
    pub right: Option<Bud>,
    pub case: Option<Level>,
    /// Headphones and neckbands: their one battery.
    pub single: Option<Level>,
    /// The lid open; false also when not known (`lid_known`).
    pub lid_open: bool,
    /// Whether this message can say the lid's state (CAPod #598: a bud
    /// outside the case broadcasts a stale lid byte).
    #[serde(skip)]
    pub lid_known: bool,
    pub both_in_case: bool,
    pub color: u8,
    /// AirPods: connected to a phone or a PC now (the suffix byte says idle,
    /// music, a call…), which a neighbour's in their case usually is not.
    #[serde(skip)]
    pub linked: bool,
}

impl Reading {
    /// Both buds in the ears (a card for opening the case does not apply).
    pub fn both_in_ears(&self) -> bool {
        matches!((self.left, self.right), (Some(l), Some(r)) if l.in_ear && r.in_ear)
    }
}

/// A battery nibble: 0–10 is tens of percent (a few devices say a little
/// more: full), 15 is "not known".
fn level(nibble: u8, charging: bool) -> Option<Level> {
    match nibble {
        0..=10 => Some(Level {
            percent: nibble * 10,
            charging,
        }),
        11..=14 => Some(Level { percent: 100, charging }),
        _ => None,
    }
}

/// The Proximity Pairing message in Apple's manufacturer data (what follows
/// the company id), if there is one.
fn message(data: &[u8]) -> Option<&[u8]> {
    let mut rest = data;
    // At most a handful of messages in one advertisement.
    for _ in 0..8 {
        let (&kind, after) = rest.split_first()?;
        let (&len, after) = after.split_first()?;
        let len = len as usize;
        if after.len() < len {
            return None;
        }
        let (body, next) = after.split_at(len);
        if kind == PROXIMITY_PAIRING {
            return Some(body);
        }
        rest = next;
    }
    None
}

/// Reads Apple's manufacturer data (without the company id); None when it
/// holds no Proximity Pairing message, or one too short, or not of a headset
/// (the model ids of AirPods and Beats all start with 0x20).
pub fn decode(data: &[u8]) -> Option<Reading> {
    let msg = message(data)?;
    // Up to the colour; the rest is not needed.
    if msg.len() < 8 {
        return None;
    }
    let id = u16::from_le_bytes([msg[1], msg[2]]);
    if id >> 8 != 0x20 {
        return None;
    }
    let model = model(id);
    let status = msg[3];
    // The primary bud's values come first: the left one's when bit 5 says so.
    let left_primary = status & 0x20 != 0;
    let (primary_nibble, other_nibble) = (msg[4] & 0x0F, msg[4] >> 4);
    let flags = msg[5];
    let case_nibble = flags & 0x0F;
    let (primary_charging, other_charging, case_charging) = (flags & 0x10 != 0, flags & 0x20 != 0, flags & 0x40 != 0);
    let this_in_case = status & 0x40 != 0;
    let both_in_case = status & 0x04 != 0;
    // From a bud inside the case the two in-ear bits swap once more (CAPod).
    let (this_ear, other_ear) = (status & 0x02 != 0, status & 0x08 != 0);
    let (left_ear, right_ear) = if left_primary != this_in_case {
        (this_ear, other_ear)
    } else {
        (other_ear, this_ear)
    };
    // The lid byte is right only from a bud in the case, or with both in it.
    let lid_known = this_in_case || both_in_case;
    let lid_open = lid_known && msg[6] & 0x08 == 0;
    let color = msg[7];
    let linked = msg.get(8).is_some_and(|b| matches!(b, 0x04..=0x07 | 0x09));

    if !model.shape.has_case() {
        return Some(Reading {
            model,
            left: None,
            right: None,
            case: None,
            single: level(primary_nibble, primary_charging),
            lid_open: false,
            lid_known: false,
            both_in_case: false,
            color,
            linked,
        });
    }
    let (left_nibble, right_nibble) = if left_primary {
        (primary_nibble, other_nibble)
    } else {
        (other_nibble, primary_nibble)
    };
    let (left_charging, right_charging) = if left_primary {
        (primary_charging, other_charging)
    } else {
        (other_charging, primary_charging)
    };
    // A bud charging is in the case: its in-ear bit is not to be believed
    // (AirPodsDesktop's note); with both in the case neither is in an ear.
    let left = Bud {
        level: level(left_nibble, left_charging),
        in_ear: left_ear && !left_charging && !both_in_case,
    };
    let right = Bud {
        level: level(right_nibble, right_charging),
        in_ear: right_ear && !right_charging && !both_in_case,
    };
    Some(Reading {
        model,
        left: Some(left),
        right: Some(right),
        case: level(case_nibble, case_charging),
        single: None,
        lid_open,
        lid_known,
        both_in_case,
        color,
        linked,
    })
}

/// Whether a paired device's name is of this model's family ("AirPods Pro
/// de Jose" for AirPods Pro 2; "AirPods de Jose" is not AirPods Pro).
pub fn name_matches(model: &Model, name: &str) -> bool {
    let name = name.to_lowercase();
    let family = model.family.to_lowercase();
    if !name.contains(&family) {
        return false;
    }
    // Plain "AirPods" in a name that says Pro or Max is another family.
    if family == "airpods" {
        return !name.contains("airpods pro") && !name.contains("airpods max");
    }
    true
}

/// A Bluetooth device's name that is of AirPods or Beats.
pub fn is_apple_audio_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("airpods") || n.contains("beats")
}

/// How long a battery not heard again stays on show, saying how long ago it
/// was heard («hace 5 min»): the case says its battery only now and then (a
/// bud in it, the lid open), a bud out of the other's reach says nothing of
/// it. Older than this it is not shown at all.
pub const KEEP_MS: u64 = 30 * 60_000;
/// A battery heard less than this long ago counts as heard now.
const NOW_MS: u64 = 60_000;

/// How long ago each battery on show was heard, in whole minutes; None: in
/// this very message, or less than a minute ago.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ages {
    pub left: Option<u32>,
    pub right: Option<u32>,
    pub case: Option<u32>,
    pub single: Option<u32>,
}

/// A reading with what it left out ("not known") filled in from before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    #[serde(flatten)]
    pub reading: Reading,
    pub ages: Ages,
}

/// The last battery heard of each part of one device (its model and colour:
/// the address rotates every few minutes), and when.
#[derive(Debug, Default, Clone)]
pub struct Batteries {
    device: Option<(u16, u8)>,
    left: Option<(Level, u64)>,
    right: Option<(Level, u64)>,
    case: Option<(Level, u64)>,
    single: Option<(Level, u64)>,
}

/// One part: what was heard now, else what was heard last (not charging
/// any more as far as anyone knows, once older than a minute), with its age.
fn remembered(slot: &mut Option<(Level, u64)>, now: u64, heard: Option<Level>) -> (Option<Level>, Option<u32>) {
    if let Some(l) = heard {
        *slot = Some((l, now));
        return (Some(l), None);
    }
    match *slot {
        Some((l, at)) if now.saturating_sub(at) <= KEEP_MS => {
            let age = now.saturating_sub(at);
            if age < NOW_MS {
                (Some(l), None)
            } else {
                (Some(Level { charging: false, ..l }), Some((age / 60_000) as u32))
            }
        }
        _ => {
            *slot = None;
            (None, None)
        }
    }
}

impl Batteries {
    /// `r` heard at `now`, with the batteries it does not say taken from
    /// before (another device: nothing from before).
    pub fn merge(&mut self, now: u64, r: Reading) -> Seen {
        let device = (r.model.id, r.color);
        if self.device != Some(device) {
            *self = Batteries {
                device: Some(device),
                ..Batteries::default()
            };
        }
        let mut out = r;
        let mut ages = Ages::default();
        if let Some(b) = out.left.as_mut() {
            (b.level, ages.left) = remembered(&mut self.left, now, b.level);
        }
        if let Some(b) = out.right.as_mut() {
            (b.level, ages.right) = remembered(&mut self.right, now, b.level);
        }
        if r.model.shape.has_case() {
            (out.case, ages.case) = remembered(&mut self.case, now, r.case);
        } else {
            (out.single, ages.single) = remembered(&mut self.single, now, r.single);
        }
        Seen { reading: out, ages }
    }
}

/// One advertisement, as the platform hears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    /// Milliseconds on a monotonic clock.
    pub at_ms: u64,
    pub rssi: i16,
    /// The (rotating) Bluetooth address: the same device for a few minutes.
    pub address: u64,
    pub reading: Reading,
}

/// What to do with what was heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tell {
    /// A new card (the lid just opened, or the AirPods just connected).
    Show(Seen),
    /// The card on show, with newer numbers.
    Update(Seen),
}

/// A device out of sight this long counts as gone: seen again with the lid
/// open is a new opening.
const ABSENT_MS: u64 = 60_000;
/// One card per opening: not another one this soon.
const COOLDOWN_MS: u64 = 15_000;
/// How long a card is on show (and so updated in place).
const SHOWN_MS: u64 = 8_000;
/// Within this long, the strongest device wins (several around).
const WINDOW_MS: u64 = 2_500;
/// Another device must be this much stronger to take over.
const STRONGER_DB: i16 = 6;
/// A reading this recent stands for the AirPods that just connected.
const FRESH_MS: u64 = 15_000;
/// Updates of the card on show, at most this often.
const UPDATE_MS: u64 = 1_000;

/// Decides when a card shows: once per opening of the lid (or connection),
/// for the device followed — the user's paired model before any other, one
/// connected to something (idle, music, a call) before one that is not, and
/// else the strongest — never for one farther than `MIN_RSSI`. Keeps the
/// last battery of each part of it (`Batteries`).
#[derive(Debug, Default, Clone)]
pub struct Tracker {
    /// The device followed now: its address, signal, when, what it said.
    best: Option<Heard>,
    /// Whether that device is one of the paired models.
    best_paired: bool,
    /// Its lid as last known, and when (None: not known since it was gone).
    lid: Option<(bool, u64)>,
    last_seen_ms: Option<u64>,
    shown_ms: Option<u64>,
    updated_ms: Option<u64>,
    shown: Option<Seen>,
    batteries: Batteries,
    /// The followed device's latest reading, its batteries filled in.
    latest: Option<Seen>,
}

impl Tracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// An advertisement heard. `paired`: the names of the Bluetooth devices
    /// paired with this PC (to prefer the user's own model).
    pub fn feed(&mut self, heard: Heard, paired: &[String]) -> Option<Tell> {
        if heard.rssi < MIN_RSSI {
            return None;
        }
        let now = heard.at_ms;
        let is_paired = paired.iter().any(|n| name_matches(&heard.reading.model, n));
        // Gone for a while: whatever was followed is forgotten.
        if self.last_seen_ms.is_some_and(|t| now.saturating_sub(t) > ABSENT_MS) {
            self.best = None;
            self.lid = None;
        }
        if let Some(best) = self.best {
            if best.address != heard.address {
                // Another device than the one followed (or the same one with a
                // new address): it takes over by being the user's model, then
                // by being connected to something while the followed one is
                // not, then by being much closer while the followed one is
                // still heard. The user's model is never left for a
                // stranger's while it is around (gone for `ABSENT_MS`, it
                // was forgotten above).
                let recent = now.saturating_sub(best.at_ms) <= WINDOW_MS;
                let better = if is_paired != self.best_paired {
                    is_paired
                } else if heard.reading.linked != best.reading.linked {
                    heard.reading.linked || !recent
                } else {
                    !recent || heard.rssi >= best.rssi + STRONGER_DB
                };
                if !better {
                    return None;
                }
                // A different device: its lid is not known yet.
                self.lid = None;
            }
        }
        self.best = Some(heard);
        self.best_paired = is_paired;
        self.last_seen_ms = Some(now);
        let seen = self.batteries.merge(now, heard.reading);
        self.latest = Some(seen);

        // The lid, from a message that can tell it: a new opening is one
        // after it was closed, or the first heard of a device just come.
        let mut opened = false;
        if heard.reading.lid_known {
            let before = self.lid.replace((heard.reading.lid_open, now));
            opened = heard.reading.lid_open && !matches!(before, Some((true, _)));
        }
        let cooling = self.shown_ms.is_some_and(|t| now.saturating_sub(t) < COOLDOWN_MS);
        if heard.reading.model.shape.has_case() && opened && !cooling && !heard.reading.both_in_ears() {
            return Some(self.show(now, seen));
        }
        // The card on show follows the numbers (a bud taken out, the case
        // starting to charge), at most once a second.
        let on_show = self.shown_ms.is_some_and(|t| now.saturating_sub(t) < SHOWN_MS);
        let due = self.updated_ms.is_none_or(|t| now.saturating_sub(t) >= UPDATE_MS);
        if on_show && due && self.shown.is_some_and(|s| s != seen) {
            self.updated_ms = Some(now);
            self.shown = Some(seen);
            return Some(Tell::Update(seen));
        }
        None
    }

    fn show(&mut self, now: u64, s: Seen) -> Tell {
        self.shown_ms = Some(now);
        self.updated_ms = Some(now);
        self.shown = Some(s);
        Tell::Show(s)
    }

    /// A Bluetooth audio device named `name` just connected (Windows' sound
    /// devices). Returns what to do instead of the plain "Connected" alert:
    /// `Some(Some(card))` a card, `Some(None)` nothing (a card said it
    /// already), `None` the plain alert (not AirPods, or none heard).
    pub fn connected(&mut self, now_ms: u64, name: &str) -> Option<Option<Seen>> {
        if !is_apple_audio_name(name) {
            return None;
        }
        if self
            .shown_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < COOLDOWN_MS + SHOWN_MS)
        {
            return Some(None);
        }
        let latest = self.latest(now_ms)?;
        if !name_matches(&latest.reading.model, name) {
            return None;
        }
        Some(Some(match self.show(now_ms, latest) {
            Tell::Show(s) | Tell::Update(s) => s,
        }))
    }

    /// Whether the device at `address` is the one followed.
    pub fn follows(&self, address: u64) -> bool {
        self.best.is_some_and(|b| b.address == address)
    }

    /// The card asked for was not shown after all (its switch is off): a
    /// connection soon after is not taken as said already.
    pub fn not_shown(&mut self) {
        self.shown_ms = None;
        self.shown = None;
    }

    /// The latest reading of the followed device, if recent.
    pub fn latest(&self, now_ms: u64) -> Option<Seen> {
        self.best
            .filter(|b| now_ms.saturating_sub(b.at_ms) <= FRESH_MS)
            .and(self.latest)
    }

    /// The latest reading of the user's own AirPods (the followed device is
    /// of a paired model), if recent.
    pub fn own(&self, now_ms: u64) -> Option<Seen> {
        self.latest(now_ms).filter(|_| self.best_paired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real-looking AirPods Pro message (company id left out): from the
    /// right bud, both in the case, 80 % / 90 %, the case at 50 % and
    /// charging, lid open.
    fn sample(status: u8, battery: u8, flags: u8, lid: u8) -> Vec<u8> {
        let mut v = vec![0x07, 0x19, 0x01, 0x0E, 0x20, status, battery, flags, lid, 0x00, 0x00];
        v.extend([0xAA; 16]);
        v
    }

    #[test]
    fn decodes_the_model_batteries_charging_and_lid() {
        // Right bud sending (bit 5 clear): low nibble right (8), high left (9).
        let r = decode(&sample(0x55 & !0x20, 0x98, 0x40 | 0x05, 0x01)).unwrap();
        assert_eq!(r.model.name, "AirPods Pro");
        assert_eq!(r.model.shape, Shape::AirPodsPro);
        assert_eq!(r.right.unwrap().level.unwrap().percent, 80);
        assert_eq!(r.left.unwrap().level.unwrap().percent, 90);
        assert_eq!(
            r.case.unwrap(),
            Level {
                percent: 50,
                charging: true
            }
        );
        assert!(r.lid_open);
        assert!(r.both_in_case);
        assert!(!r.left.unwrap().in_ear && !r.right.unwrap().in_ear);
    }

    #[test]
    fn the_left_bud_sending_swaps_the_nibbles_and_charging_bits() {
        // From the left (bit 5): low nibble and bit 4 are the left bud's.
        let r = decode(&sample(0x20, 0x37, 0x10 | 0x0F, 0x08)).unwrap();
        assert_eq!(
            r.left.unwrap().level,
            Some(Level {
                percent: 70,
                charging: true
            })
        );
        assert_eq!(
            r.right.unwrap().level,
            Some(Level {
                percent: 30,
                charging: false
            })
        );
        // 15: the case's battery is not known (both buds out of it).
        assert_eq!(r.case, None);
        // Bit 3 of the lid byte: closed.
        assert!(!r.lid_open);
        // Same from the right: the other way round.
        let r = decode(&sample(0x00, 0x37, 0x10 | 0x0F, 0x08)).unwrap();
        assert_eq!(
            r.right.unwrap().level,
            Some(Level {
                percent: 70,
                charging: true
            })
        );
        assert_eq!(
            r.left.unwrap().level,
            Some(Level {
                percent: 30,
                charging: false
            })
        );
    }

    #[test]
    fn in_ear_bits_and_unknown_buds() {
        // From the right, this one (right) in the ear, the other (left) too.
        let r = decode(&sample(0x02 | 0x08, 0xF6, 0x0F, 0x08)).unwrap();
        assert!(r.right.unwrap().in_ear && r.left.unwrap().in_ear);
        assert!(r.both_in_ears());
        assert_eq!(r.right.unwrap().level.unwrap().percent, 60);
        assert_eq!(r.left.unwrap().level, None);
        // A bud charging is in the case, whatever the in-ear bit says.
        let r = decode(&sample(0x02, 0x66, 0x10 | 0x05, 0x00)).unwrap();
        assert!(!r.right.unwrap().in_ear);
    }

    #[test]
    fn headphones_have_one_battery() {
        let mut v = sample(0x00, 0x07, 0x10, 0x00);
        v[3] = 0x0A; // AirPods Max
        let r = decode(&v).unwrap();
        assert_eq!(r.model.shape, Shape::Headphones);
        assert_eq!(
            r.single,
            Some(Level {
                percent: 70,
                charging: true
            })
        );
        assert!(r.left.is_none() && r.case.is_none() && !r.lid_open);
    }

    #[test]
    fn rejects_what_is_not_a_headset_message() {
        assert!(decode(&[]).is_none());
        // Nearby Info (0x10) only: an iPhone, not AirPods.
        assert!(decode(&[0x10, 0x05, 0x01, 0x18, 0x44, 0x00, 0x00]).is_none());
        // Truncated.
        assert!(decode(&[0x07, 0x19, 0x01, 0x0E, 0x20]).is_none());
        assert!(decode(&[0x07, 0x05, 0x01, 0x0E, 0x20, 0x00, 0x00]).is_none());
        // A model id outside 0x20xx.
        let mut v = sample(0, 0, 0, 0);
        v[4] = 0x10;
        assert!(decode(&v).is_none());
    }

    #[test]
    fn finds_the_message_after_another_one() {
        let mut v = vec![0x10, 0x02, 0xAB, 0xCD];
        v.extend(sample(0x00, 0xAA, 0x0A, 0x00));
        let r = decode(&v).unwrap();
        assert_eq!(r.case.unwrap().percent, 100);
        assert_eq!(r.left.unwrap().level.unwrap().percent, 100);
    }

    #[test]
    fn unknown_models_are_still_drawn() {
        let mut v = sample(0x00, 0x55, 0x05, 0x00);
        v[3] = 0x99;
        let r = decode(&v).unwrap();
        assert_eq!(r.model.id, 0x2099);
        assert_eq!(r.model.name, "");
        assert_eq!(r.model.shape, Shape::AirPods);
    }

    #[test]
    fn paired_names_are_matched_to_families() {
        let pro = model(0x2014);
        assert!(name_matches(&pro, "AirPods Pro de Jose"));
        assert!(!name_matches(&pro, "AirPods de Jose"));
        let plain = model(0x2013);
        assert!(name_matches(&plain, "AirPods de Sylvia"));
        assert!(!name_matches(&plain, "AirPods Pro de Jose"));
        assert!(!name_matches(&plain, "WH-1000XM4"));
        assert!(is_apple_audio_name("Beats Fit Pro"));
        assert!(!is_apple_audio_name("JBL Flip 6"));
    }

    fn heard(at_ms: u64, rssi: i16, address: u64, lid_open: bool) -> Heard {
        let lid = if lid_open { 0x01 } else { 0x09 };
        Heard {
            at_ms,
            rssi,
            address,
            reading: decode(&sample(0x04 | 0x40 | 0x10, 0x99, 0x45, lid)).unwrap(),
        }
    }

    #[test]
    fn one_card_per_opening_of_the_lid() {
        let mut t = Tracker::new();
        // First heard with the lid open: a card.
        assert!(matches!(t.feed(heard(0, -45, 1, true), &[]), Some(Tell::Show(_))));
        // The same advertisement again and again: nothing more.
        for i in 1..20 {
            assert_eq!(t.feed(heard(i * 100, -45, 1, true), &[]), None);
        }
        // Closed, then opened again after the cooldown: a new card.
        assert_eq!(t.feed(heard(20_000, -45, 1, false), &[]), None);
        assert!(matches!(t.feed(heard(21_000, -45, 1, true), &[]), Some(Tell::Show(_))));
        // Closed and opened at once: the card on show follows; no new one.
        assert!(!matches!(t.feed(heard(22_000, -45, 1, false), &[]), Some(Tell::Show(_))));
        assert!(!matches!(t.feed(heard(23_000, -45, 1, true), &[]), Some(Tell::Show(_))));
    }

    #[test]
    fn far_away_devices_never_show() {
        let mut t = Tracker::new();
        assert_eq!(t.feed(heard(0, -75, 1, true), &[]), None);
        assert_eq!(t.feed(heard(100, -61, 1, true), &[]), None);
        assert!(matches!(t.feed(heard(200, -60, 1, true), &[]), Some(Tell::Show(_))));
    }

    #[test]
    fn the_strongest_or_the_paired_model_wins() {
        let mut t = Tracker::new();
        assert_eq!(t.feed(heard(0, -50, 1, false), &[]), None);
        // Another device a little stronger: ignored.
        assert_eq!(t.feed(heard(100, -47, 2, true), &[]), None);
        // Much stronger: followed (and its lid opening is shown).
        assert!(matches!(t.feed(heard(200, -40, 3, true), &[]), Some(Tell::Show(_))));

        // A paired model takes over from a stronger stranger.
        let mut t = Tracker::new();
        let mut stranger = heard(0, -40, 1, false);
        stranger.reading.model = model(0x2013); // AirPods 3
        assert_eq!(t.feed(stranger, &["AirPods Pro de Jose".into()]), None);
        assert!(matches!(
            t.feed(heard(100, -55, 2, true), &["AirPods Pro de Jose".into()]),
            Some(Tell::Show(_))
        ));
        // And the stranger does not take it back.
        stranger.at_ms = 200;
        stranger.reading.lid_open = true;
        assert_eq!(t.feed(stranger, &["AirPods Pro de Jose".into()]), None);
    }

    #[test]
    fn the_card_on_show_is_updated_in_place() {
        let mut t = Tracker::new();
        assert!(matches!(t.feed(heard(0, -45, 1, true), &[]), Some(Tell::Show(_))));
        let mut h = heard(500, -45, 1, true);
        h.reading.case = Some(Level {
            percent: 60,
            charging: true,
        });
        // Too soon after the last: waits.
        assert_eq!(t.feed(h, &[]), None);
        h.at_ms = 1_200;
        assert!(matches!(t.feed(h, &[]), Some(Tell::Update(_))));
        // Unchanged: nothing.
        h.at_ms = 2_400;
        assert_eq!(t.feed(h, &[]), None);
        // After the card is gone, changes are not sent.
        h.at_ms = 9_000;
        h.reading.case = Some(Level {
            percent: 70,
            charging: true,
        });
        assert_eq!(t.feed(h, &[]), None);
    }

    #[test]
    fn a_connection_shows_the_card_once_instead_of_the_plain_alert() {
        let mut t = Tracker::new();
        // Not AirPods: the plain alert.
        assert_eq!(t.connected(0, "WH-1000XM4"), None);
        // AirPods but nothing heard: the plain alert.
        assert_eq!(t.connected(0, "AirPods Pro de Jose"), None);
        // Heard with the lid closed (no card), then connected: the card.
        assert_eq!(t.feed(heard(1_000, -45, 1, false), &[]), None);
        assert!(matches!(t.connected(2_000, "AirPods Pro de Jose"), Some(Some(_))));
        // Connected again soon (the hands-free profile): nothing at all.
        assert_eq!(t.connected(3_000, "AirPods Pro de Jose"), Some(None));
        // The lid opened just before connecting: the card said it already.
        let mut t = Tracker::new();
        assert!(matches!(t.feed(heard(0, -45, 1, true), &[]), Some(Tell::Show(_))));
        assert_eq!(t.connected(4_000, "AirPods Pro de Jose"), Some(None));
        // Long after, with old readings only: the plain alert.
        assert_eq!(t.connected(100_000, "AirPods Pro de Jose"), None);
        // Someone else's AirPods 3 heard, the user's Pro connected: plain alert.
        let mut t = Tracker::new();
        let mut other = heard(0, -45, 1, false);
        other.reading.model = model(0x2013);
        assert_eq!(t.feed(other, &[]), None);
        assert_eq!(t.connected(500, "AirPods Pro de Jose"), None);
    }

    #[test]
    fn worn_buds_do_not_show_a_card_for_the_lid() {
        let mut t = Tracker::new();
        let mut h = heard(0, -45, 1, true);
        h.reading.both_in_case = false;
        h.reading.left = Some(Bud {
            level: None,
            in_ear: true,
        });
        h.reading.right = Some(Bud {
            level: None,
            in_ear: true,
        });
        assert_eq!(t.feed(h, &[]), None);
    }

    #[test]
    fn gone_for_a_minute_then_opened_is_a_new_opening() {
        let mut t = Tracker::new();
        assert!(matches!(t.feed(heard(0, -45, 1, true), &[]), Some(Tell::Show(_))));
        // Back a while later with the lid open, and a new address.
        assert!(matches!(t.feed(heard(120_000, -45, 9, true), &[]), Some(Tell::Show(_))));
    }

    /// A capture as CAPod's tests write it ("07 19 01 …"): Apple's
    /// manufacturer data without the company id.
    fn capture(hex: &str) -> Vec<u8> {
        hex.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    fn pct(b: Option<Bud>) -> Option<u8> {
        b.and_then(|b| b.level).map(|l| l.percent)
    }

    #[test]
    fn real_captures_airpods_pro_2_usb_c() {
        // CAPod AirPodsPro2UsbcTest: both in the ears, 90 % / 90 %, the case
        // not known, connected (idle).
        let r = decode(&capture(
            "07 19 01 24 20 0B 99 8F 11 00 04 BD A7 3B FF 2D 8A 3C AF 9B 1A 7C 74 B7 A9 D1 C3",
        ))
        .unwrap();
        assert_eq!(r.model.name, "AirPods Pro 2");
        assert!(r.left.unwrap().in_ear && r.right.unwrap().in_ear);
        assert_eq!((pct(r.left), pct(r.right)), (Some(90), Some(90)));
        assert_eq!(r.case, None);
        assert!(!r.left.unwrap().level.unwrap().charging && !r.right.unwrap().level.unwrap().charging);
        // No bud in the case: the lid byte says nothing.
        assert!(!r.lid_known && !r.lid_open);
        assert!(r.linked);

        // The right bud back in the case and charging, the left still worn;
        // sent from the bud in the case (bit 6), so the in-ear bits swap once
        // more: the old reading said neither was in an ear.
        let r = decode(&capture(
            "07 19 01 24 20 53 AA 98 32 00 05 49 0A B8 BF 8E 29 D8 70 12 0D A7 0C CE 77 56 00",
        ))
        .unwrap();
        assert!(r.left.unwrap().in_ear, "left in the ear");
        assert!(!r.right.unwrap().in_ear, "right in the case");
        assert_eq!((pct(r.left), pct(r.right)), (Some(100), Some(100)));
        assert!(r.right.unwrap().level.unwrap().charging && !r.left.unwrap().level.unwrap().charging);
        assert_eq!(
            r.case,
            Some(Level {
                percent: 80,
                charging: false
            })
        );
        assert!(r.lid_known);
    }

    #[test]
    fn real_captures_which_bud_charges() {
        // CAPod DualApplePodsTest "pod charging": the right bud charging, as
        // sent by either bud (the primary flag flips the nibbles and bits).
        for hex in [
            "07 19 01 0E 20 51 89 94 52 00 00 F4 89 82 6D 3E 27 7F 26 62 57 D0 E2 A6 49 E9 35",
            "07 19 01 0E 20 31 98 A4 01 00 00 31 B9 A0 C4 80 CD D1 CF B9 3A 9A 6D 48 31 08 EB",
        ] {
            let r = decode(&capture(hex)).unwrap();
            assert!(r.right.unwrap().level.unwrap().charging, "{hex}");
            assert!(!r.left.unwrap().level.unwrap().charging, "{hex}");
            assert_eq!((pct(r.left), pct(r.right)), (Some(80), Some(90)), "{hex}");
        }
        // The left bud charging.
        for hex in [
            "07 19 01 0E 20 71 98 94 52 00 05 A5 37 31 B2 BD 42 68 0C 64 FD 00 99 4A E5 3E F4",
            "07 19 01 0E 20 11 89 A4 04 00 04 BA 79 1B C0 65 69 C6 9F 19 6E 37 7D 6D 86 8D D9",
        ] {
            let r = decode(&capture(hex)).unwrap();
            assert!(r.left.unwrap().level.unwrap().charging, "{hex}");
            assert!(!r.right.unwrap().level.unwrap().charging, "{hex}");
        }
        // Both, and neither.
        let r = decode(&capture(
            "07 19 01 0E 20 55 88 B4 59 00 05 4B FC DF 68 28 A5 45 52 65 9C FE 51 86 3A B5 DB",
        ))
        .unwrap();
        assert!(r.left.unwrap().level.unwrap().charging && r.right.unwrap().level.unwrap().charging);
        let r = decode(&capture(
            "07 19 01 0E 20 00 F8 8F 03 00 05 4C 0F A0 C4 05 24 DD EB AF 92 99 FD 54 B1 06 48",
        ))
        .unwrap();
        assert!(!r.right.unwrap().level.unwrap().charging);
        // 15: that bud is not known.
        assert_eq!(pct(r.left), None);
        assert_eq!(pct(r.right), Some(80));
    }

    #[test]
    fn real_captures_the_case_and_its_lid() {
        // The case charging (bit 6 of the flags) and not.
        let r = decode(&capture(
            "07 19 01 0E 20 75 A9 F4 51 00 05 A0 37 92 35 49 79 CC DC 27 94 8E FB 72 12 94 52",
        ))
        .unwrap();
        assert_eq!(
            r.case,
            Some(Level {
                percent: 40,
                charging: true
            })
        );
        assert_eq!((pct(r.left), pct(r.right)), (Some(90), Some(100)));
        let r = decode(&capture(
            "07 19 01 0E 20 75 99 B4 31 00 05 77 C8 BA 0C 4E 1F BE AD 70 C5 40 71 D2 E9 17 A2",
        ))
        .unwrap();
        assert!(!r.case.unwrap().charging);
        // Both in the case: open, then just closed.
        let open = decode(&capture(
            "07 19 01 0E 20 55 AA B4 31 00 00 A1 D0 BD 82 D3 52 86 CA FC 11 62 DC 42 C6 92 8E",
        ))
        .unwrap();
        assert!(open.lid_known && open.lid_open && open.both_in_case);
        let closed = decode(&capture(
            "07 19 01 0E 20 55 AA B4 39 00 00 08 A6 DB 99 E0 5E 14 85 E5 C2 0B 68 D7 FF C3 A1",
        ))
        .unwrap();
        assert!(closed.lid_known && !closed.lid_open);
        // One bud in the case, sent by the one outside it (bit 4 only): its
        // lid byte is stale and would say "open" with the case shut
        // (CAPod #598). Not known, and no card from it.
        let phantom = decode(&capture(
            "07 19 01 0E 20 13 AA B5 11 00 00 E0 0C A7 8A 60 4B D3 7D F4 60 4F 2C 73 E9 A7 F4",
        ))
        .unwrap();
        assert!(!phantom.lid_known && !phantom.lid_open);
        let mut t = Tracker::new();
        let h = Heard {
            at_ms: 0,
            rssi: -45,
            address: 1,
            reading: phantom,
        };
        assert_eq!(t.feed(h, &[]), None);
    }

    #[test]
    fn real_captures_airpods_max() {
        // CAPod AirPodsMaxTest: one battery, the low nibble.
        let r = decode(&capture(
            "07 19 01 0A 20 62 04 80 01 0F 40 0D 70 50 16 F2 40 83 16 BF 10 16 34 9B 74 84 E8",
        ))
        .unwrap();
        assert_eq!(r.model.shape, Shape::Headphones);
        assert_eq!(
            r.single,
            Some(Level {
                percent: 40,
                charging: false
            })
        );
        let r = decode(&capture(
            "07 19 01 0A 20 02 05 80 04 0F 44 A7 60 9B F8 3C FD B1 D8 1C 61 EA 82 60 A3 2C 4E",
        ))
        .unwrap();
        assert_eq!(r.single.unwrap().percent, 50);
    }

    #[test]
    fn real_captures_in_ear_for_either_primary() {
        // CAPod DualApplePodsTest "ear status": bit 1 is the primary bud's,
        // bit 3 the other's; bit 5 says which one is the primary.
        let ears = |status: u8| {
            let mut v = capture("07 19 01 0E 20 00 AA B5 31 00 00 E0 0C A7 8A 60 4B D3 7D F4 60 4F 2C 73 E9 A7 F4");
            v[5] = status;
            // Not charging (a bud charging is in the case, never in an ear).
            v[7] = 0x85;
            let r = decode(&v).unwrap();
            (r.left.unwrap().in_ear, r.right.unwrap().in_ear)
        };
        assert!(ears(0x22).0 && !ears(0x20).0);
        assert!(ears(0x09).0);
        assert!(ears(0x29).1 && !ears(0x21).1);
        assert!(ears(0x03).1 && !ears(0x01).1);
    }

    #[test]
    fn batteries_not_heard_again_are_remembered_with_their_age() {
        let mut b = Batteries::default();
        let with_case = decode(&capture(
            "07 19 01 24 20 53 AA 98 32 00 05 49 0A B8 BF 8E 29 D8 70 12 0D A7 0C CE 77 56 00",
        ))
        .unwrap();
        let worn = decode(&capture(
            "07 19 01 24 20 0B 99 8F 11 00 04 BD A7 3B FF 2D 8A 3C AF 9B 1A 7C 74 B7 A9 D1 C3",
        ))
        .unwrap();
        // The case heard (80 %), then only the buds: the case is kept.
        let s = b.merge(0, with_case);
        assert_eq!(s.reading.case.unwrap().percent, 80);
        assert_eq!(s.ages, Ages::default());
        let s = b.merge(30_000, worn);
        assert_eq!(s.reading.case.unwrap().percent, 80);
        assert_eq!(s.ages.case, None, "half a minute: as good as now");
        let s = b.merge(5 * 60_000 + 10, worn);
        assert_eq!(s.reading.case.unwrap().percent, 80);
        assert_eq!(s.ages.case, Some(5));
        // The buds themselves are in the message: their own, now.
        assert_eq!(s.ages.left, None);
        assert_eq!(pct(s.reading.left), Some(90));
        // Too old: not shown at all.
        let s = b.merge(KEEP_MS + 1, worn);
        assert_eq!(s.reading.case, None);
        assert_eq!(s.ages.case, None);
        // A bud not heard is kept like the case, no longer charging once old.
        let mut b = Batteries::default();
        let charging = decode(&sample(0x00, 0x37, 0x10 | 0x05, 0x00)).unwrap();
        assert!(charging.right.unwrap().level.unwrap().charging);
        b.merge(0, charging);
        let unknown = decode(&sample(0x00, 0xFF, 0x0F, 0x00)).unwrap();
        let s = b.merge(2 * 60_000, unknown);
        assert_eq!(s.reading.right.unwrap().level.unwrap().percent, 70);
        assert!(!s.reading.right.unwrap().level.unwrap().charging);
        assert_eq!(s.ages.right, Some(2));
        // Another device (model or colour): nothing from before.
        let mut other = unknown;
        other.model = model(0x2013);
        let s = b.merge(2 * 60_000, other);
        assert_eq!(s.reading.right.unwrap().level, None);
    }

    #[test]
    fn a_device_connected_to_something_is_followed_before_one_that_is_not() {
        // Two AirPods Pro nearby, both of the paired model: the neighbour's in
        // its case (not connected) closer than the user's, which are
        // connected (to this PC).
        let paired = ["AirPods Pro de Jose".to_string()];
        let mut t = Tracker::new();
        let mut neighbour = heard(0, -40, 1, false);
        neighbour.reading.linked = false;
        let mut mine = heard(100, -55, 2, false);
        mine.reading.linked = true;
        assert_eq!(t.feed(neighbour, &paired), None);
        assert_eq!(t.feed(mine, &paired), None);
        assert_eq!(t.own(150).map(|s| s.reading.linked), Some(true));
        // The neighbour's, still closer, does not take it back.
        neighbour.at_ms = 200;
        assert_eq!(t.feed(neighbour, &paired), None);
        assert_eq!(t.own(250).map(|s| s.reading.linked), Some(true));
        // Not the paired model: not "own".
        let mut t = Tracker::new();
        assert_eq!(t.feed(heard(0, -40, 1, false), &[]), None);
        assert!(t.latest(10).is_some() && t.own(10).is_none());
    }

    #[test]
    fn noise_control_by_model() {
        let pro2 = model(0x2024).noise();
        assert!(pro2.anc && pro2.transparency && pro2.adaptive);
        let pro = model(0x200E).noise();
        assert!(pro.anc && pro.transparency && !pro.adaptive);
        assert_eq!(model(0x2013).noise(), NoiseSupport::default());
        assert_eq!(model(0x2099).noise(), NoiseSupport::default());
        assert!(model(0x2009).noise().anc && !model(0x2009).noise().transparency);
    }
}
