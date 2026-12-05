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
//!   model ids; LibrePods and MagicPods read the same fields.
//!
//! After the type (0x07) and length (25 today) bytes:
//!
//! | byte | what |
//! |------|------|
//! | 0    | prefix (0x01) |
//! | 1–2  | model id, little-endian (0x200E = AirPods Pro) |
//! | 3    | status: bit 1 this bud in ear, bit 2 both in the case, bit 3 the other bud in ear, bit 5 the message comes from the left bud |
//! | 4    | low nibble this bud's battery, high nibble the other's (0–10 → ×10 %, 15 = unknown) |
//! | 5    | low nibble the case's battery; bit 4 this bud charging, bit 5 the other charging, bit 6 the case charging |
//! | 6    | lid: bits 0–2 a counter of openings, bit 3 closed |
//! | 7    | colour |
//! | 8    | suffix |
//! | 9–24 | encrypted (battery to the owner's iPhone; not used) |
//!
//! "This bud" is the one sending: the right one unless bit 5 says left (the
//! "flipped" case of OpenPods). Headphones (AirPods Max, most Beats) have one
//! battery: this bud's nibble.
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

/// The models known (AirPodsDesktop's table, and the Beats ids the community
/// lists: Apple's Bluetooth product ids).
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
    pub lid_open: bool,
    pub both_in_case: bool,
    pub color: u8,
}

impl Reading {
    /// Both buds in the ears (a card for opening the case does not apply).
    pub fn both_in_ears(&self) -> bool {
        matches!((self.left, self.right), (Some(l), Some(r)) if l.in_ear && r.in_ear)
    }

    /// The same as `other` but for what changes from one message to the
    /// next without meaning anything (nothing yet: all of it counts).
    fn differs(&self, other: &Reading) -> bool {
        self != other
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
    let (this_nibble, other_nibble) = (msg[4] & 0x0F, msg[4] >> 4);
    let flags = msg[5];
    let case_nibble = flags & 0x0F;
    let (this_charging, other_charging, case_charging) = (flags & 0x10 != 0, flags & 0x20 != 0, flags & 0x40 != 0);
    let this_in_ear = status & 0x02 != 0;
    let other_in_ear = status & 0x08 != 0;
    let both_in_case = status & 0x04 != 0;
    let from_left = status & 0x20 != 0;
    let lid_open = msg[6] & 0x08 == 0;
    let color = msg[7];

    if !model.shape.has_case() {
        return Some(Reading {
            model,
            left: None,
            right: None,
            case: None,
            single: level(this_nibble, this_charging),
            lid_open: false,
            both_in_case: false,
            color,
        });
    }
    // A bud charging is in the case: its in-ear bit is not to be believed
    // (AirPodsDesktop's note).
    let this = Bud {
        level: level(this_nibble, this_charging),
        in_ear: this_in_ear && !this_charging && !both_in_case,
    };
    let other = Bud {
        level: level(other_nibble, other_charging),
        in_ear: other_in_ear && !other_charging && !both_in_case,
    };
    let (left, right) = if from_left { (this, other) } else { (other, this) };
    Some(Reading {
        model,
        left: Some(left),
        right: Some(right),
        case: level(case_nibble, case_charging),
        single: None,
        lid_open,
        both_in_case,
        color,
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
    Show(Reading),
    /// The card on show, with newer numbers.
    Update(Reading),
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
/// for the strongest nearby device, preferring one of the user's paired
/// models; never for one farther than `MIN_RSSI`.
#[derive(Debug, Default, Clone)]
pub struct Tracker {
    /// The device followed now: its address, signal, when, what it said.
    best: Option<Heard>,
    /// Whether that device is one of the paired models.
    best_paired: bool,
    /// Its lid, as last heard (None: not heard since it was gone).
    lid_open: Option<bool>,
    last_seen_ms: Option<u64>,
    shown_ms: Option<u64>,
    updated_ms: Option<u64>,
    shown: Option<Reading>,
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
            self.lid_open = None;
        }
        let mut switched = false;
        if let Some(best) = self.best {
            if best.address != heard.address {
                // Another device than the one followed (or the same one with a
                // new address): it takes over by being the user's model, or by
                // being much closer while the followed one is still heard. The
                // user's model is never left for a stranger's while it is
                // around (gone for `ABSENT_MS`, it was forgotten above).
                let recent = now.saturating_sub(best.at_ms) <= WINDOW_MS;
                let better = match (is_paired, self.best_paired) {
                    (true, false) => true,
                    (false, true) => false,
                    _ => !recent || heard.rssi >= best.rssi + STRONGER_DB,
                };
                if !better {
                    return None;
                }
                // A different device: its lid is not known yet.
                self.lid_open = None;
                switched = true;
            }
        }
        self.best = Some(heard);
        self.best_paired = is_paired;
        let before = self.lid_open.replace(heard.reading.lid_open);
        let was_gone = switched || self.last_seen_ms.is_none_or(|t| now.saturating_sub(t) > ABSENT_MS);
        self.last_seen_ms = Some(now);

        let opened = heard.reading.lid_open && (before == Some(false) || (before.is_none() && was_gone));
        let cooling = self.shown_ms.is_some_and(|t| now.saturating_sub(t) < COOLDOWN_MS);
        if heard.reading.model.shape.has_case() && opened && !cooling && !heard.reading.both_in_ears() {
            return Some(self.show(now, heard.reading));
        }
        // The card on show follows the numbers (a bud taken out, the case
        // starting to charge), at most once a second.
        let on_show = self.shown_ms.is_some_and(|t| now.saturating_sub(t) < SHOWN_MS);
        let due = self.updated_ms.is_none_or(|t| now.saturating_sub(t) >= UPDATE_MS);
        if on_show && due && self.shown.is_some_and(|s| s.differs(&heard.reading)) {
            self.updated_ms = Some(now);
            self.shown = Some(heard.reading);
            return Some(Tell::Update(heard.reading));
        }
        None
    }

    fn show(&mut self, now: u64, r: Reading) -> Tell {
        self.shown_ms = Some(now);
        self.updated_ms = Some(now);
        self.shown = Some(r);
        Tell::Show(r)
    }

    /// A Bluetooth audio device named `name` just connected (Windows' sound
    /// devices). Returns what to do instead of the plain "Connected" alert:
    /// `Some(Some(card))` a card, `Some(None)` nothing (a card said it
    /// already), `None` the plain alert (not AirPods, or none heard).
    pub fn connected(&mut self, now_ms: u64, name: &str) -> Option<Option<Reading>> {
        if !is_apple_audio_name(name) {
            return None;
        }
        if self
            .shown_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < COOLDOWN_MS + SHOWN_MS)
        {
            return Some(None);
        }
        let best = self.best?;
        if now_ms.saturating_sub(best.at_ms) > FRESH_MS || !name_matches(&best.reading.model, name) {
            return None;
        }
        Some(Some(match self.show(now_ms, best.reading) {
            Tell::Show(r) | Tell::Update(r) => r,
        }))
    }

    /// The latest reading of the followed device, if recent.
    pub fn latest(&self, now_ms: u64) -> Option<Reading> {
        self.best
            .filter(|b| now_ms.saturating_sub(b.at_ms) <= FRESH_MS)
            .map(|b| b.reading)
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
}
