//! AAP, the Apple Accessory Protocol AirPods speak to an iPhone or a Mac over
//! Bluetooth Classic L2CAP (PSM 0x1001): here only what the listening mode
//! needs — the handshake, asking for notifications, setting the mode and
//! reading it back — and the ear-detection and battery notifications that
//! come with them. Pure: bytes in, bytes out; the link itself is the
//! platform's (`astra_platform::aap`, BlueZ on Linux; Windows offers no
//! L2CAP to apps, see there).
//!
//! Apple does not publish it. The packets are the community's captures:
//! - LibrePods (github.com/kavishdevar/librepods, `docs/AAP Definitions.md`,
//!   AirPods Pro 2 USB-C firmware 7A305): handshake, features, notifications,
//!   noise control (`04 00 04 00 09 00 0D <mode> 00 00 00`), ear detection,
//!   battery;
//! - CAPod (github.com/d4rken-org/capod, `pods/core/apple/aap/`, tests
//!   `AirPodsProAapSessionTest.kt`): real captures of the same, the
//!   handshake's answer, and ear state 3 ("disconnected");
//! - MagicPods (magicpods.app) and AirPodsDesktop read the same protocol.
//!
//! Every message after the handshake starts `04 00 04 00`, then a 16-bit
//! little-endian opcode, then its data.

use serde::{Deserialize, Serialize};

/// The L2CAP channel AirPods listen on for AAP.
pub const PSM: u16 = 0x1001;

/// Opens the conversation: without it the AirPods answer nothing.
pub const HANDSHAKE: [u8; 16] = [
    0x00, 0x00, 0x04, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Turns on what a recent Apple device gets (Adaptive among them: without it
/// AirPods Pro 2 answer a request for Adaptive with another mode).
pub const SET_FEATURES: [u8; 14] = [
    0x04, 0x00, 0x04, 0x00, 0x4D, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];
/// Asks for notifications: the mode now, ear detection, battery…
pub const REQUEST_NOTIFICATIONS: [u8; 10] = [0x04, 0x00, 0x04, 0x00, 0x0F, 0x00, 0xFF, 0xFF, 0xFF, 0xFF];

/// What ASTRA sends first, in order, once the link is up.
pub const OPENING: [&[u8]; 3] = [&HANDSHAKE, &SET_FEATURES, &REQUEST_NOTIFICATIONS];

const HEADER: [u8; 4] = [0x04, 0x00, 0x04, 0x00];
const OP_CONTROL: u16 = 0x0009;
const OP_EAR: u16 = 0x0006;
const OP_BATTERY: u16 = 0x0004;
/// The control command that is the listening mode.
const CONTROL_LISTENING_MODE: u8 = 0x0D;

/// The listening mode (Settings › Bluetooth › AirPods on an iPhone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoiseMode {
    /// «Desactivado».
    Off,
    /// «Cancelación de ruido».
    Anc,
    /// «Transparencia».
    Transparency,
    /// «Adaptativo» (Adaptive Audio).
    Adaptive,
}

impl NoiseMode {
    pub const ALL: [NoiseMode; 4] = [NoiseMode::Off, NoiseMode::Anc, NoiseMode::Transparency, NoiseMode::Adaptive];

    fn byte(self) -> u8 {
        match self {
            NoiseMode::Off => 0x01,
            NoiseMode::Anc => 0x02,
            NoiseMode::Transparency => 0x03,
            NoiseMode::Adaptive => 0x04,
        }
    }

    fn from_byte(b: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.byte() == b)
    }

    /// Its name in the palette and the logs (`anc`, `transparency`…).
    pub fn id(self) -> &'static str {
        match self {
            NoiseMode::Off => "off",
            NoiseMode::Anc => "anc",
            NoiseMode::Transparency => "transparency",
            NoiseMode::Adaptive => "adaptive",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == s)
    }

    /// Whether a model with `support` has this mode.
    pub fn supported(self, support: crate::airpods::NoiseSupport) -> bool {
        match self {
            NoiseMode::Off => support.anc || support.transparency,
            NoiseMode::Anc => support.anc,
            NoiseMode::Transparency => support.transparency,
            NoiseMode::Adaptive => support.adaptive,
        }
    }
}

/// The packet that sets the listening mode (the AirPods answer with the same).
pub fn set_noise_mode(mode: NoiseMode) -> [u8; 11] {
    [
        0x04,
        0x00,
        0x04,
        0x00,
        0x09,
        0x00,
        CONTROL_LISTENING_MODE,
        mode.byte(),
        0x00,
        0x00,
        0x00,
    ]
}

/// Where a bud is, as AAP's ear detection says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    InEar,
    OutOfEar,
    InCase,
    /// Out of the other's reach (CAPod's captures: 3).
    Gone,
}

impl Placement {
    fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            0x00 => Placement::InEar,
            0x01 => Placement::OutOfEar,
            0x02 => Placement::InCase,
            0x03 => Placement::Gone,
            _ => return None,
        })
    }
}

/// One battery in AAP's battery notification: exact percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub part: Part,
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Left,
    Right,
    Case,
}

/// What the AirPods said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    /// The answer to the handshake (`01 00 04 00 …`).
    Connected,
    /// The listening mode now (after a change, from the stem or from here).
    NoiseMode(NoiseMode),
    /// Ear detection: the primary bud, then the other.
    Ears {
        primary: Placement,
        secondary: Placement,
    },
    Batteries(Vec<Battery>),
    /// Anything else (other settings, the device's names…): not used.
    Other(u16),
}

/// Reads one packet (one L2CAP frame); None for what is not AAP.
pub fn parse(bytes: &[u8]) -> Option<Packet> {
    if bytes.starts_with(&[0x01, 0x00, 0x04, 0x00]) {
        return Some(Packet::Connected);
    }
    let rest = bytes.strip_prefix(&HEADER)?;
    let (op, data) = rest.split_first_chunk::<2>()?;
    let op = u16::from_le_bytes(*op);
    Some(match op {
        OP_CONTROL => match data {
            [CONTROL_LISTENING_MODE, mode, ..] => match NoiseMode::from_byte(*mode) {
                Some(m) => Packet::NoiseMode(m),
                None => Packet::Other(op),
            },
            _ => Packet::Other(op),
        },
        OP_EAR => match data {
            [p, s, ..] => match (Placement::from_byte(*p), Placement::from_byte(*s)) {
                (Some(primary), Some(secondary)) => Packet::Ears { primary, secondary },
                _ => Packet::Other(op),
            },
            _ => Packet::Other(op),
        },
        OP_BATTERY => {
            let (&count, mut items) = data.split_first()?;
            let mut out = Vec::new();
            for _ in 0..count.min(4) {
                // [part] 01 [level] [status] 01
                let Some((item, next)) = items.split_first_chunk::<5>() else {
                    break;
                };
                items = next;
                let part = match item[0] {
                    0x02 => Part::Right,
                    0x04 => Part::Left,
                    0x08 => Part::Case,
                    _ => continue,
                };
                // Status 4: not connected (the case with no bud in it).
                if item[3] == 0x04 || item[2] > 100 {
                    continue;
                }
                out.push(Battery {
                    part,
                    percent: item[2],
                    charging: item[3] == 0x01,
                });
            }
            Packet::Batteries(out)
        }
        other => Packet::Other(other),
    })
}

/// The conversation with one pair of AirPods: what to send, what they say.
#[derive(Debug, Clone, Default)]
pub struct Session {
    /// The mode they last said.
    pub mode: Option<NoiseMode>,
    /// A mode asked for, not yet confirmed (with when, ms).
    pub asked: Option<(NoiseMode, u64)>,
    /// The handshake was answered.
    pub connected: bool,
}

/// How long an asked-for mode waits for its echo before it counts as refused.
pub const ECHO_MS: u64 = 3_000;

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// A packet received; the mode if it is news.
    pub fn received(&mut self, p: &Packet) -> Option<NoiseMode> {
        match p {
            Packet::Connected => {
                self.connected = true;
                None
            }
            Packet::NoiseMode(m) => {
                self.asked = None;
                (self.mode.replace(*m) != Some(*m)).then_some(*m)
            }
            _ => None,
        }
    }

    /// The packet to send to set `mode`, remembered as asked at `now`.
    pub fn ask(&mut self, mode: NoiseMode, now: u64) -> [u8; 11] {
        self.asked = Some((mode, now));
        set_noise_mode(mode)
    }

    /// An asked-for mode never echoed (refused, or not this model's):
    /// forgotten after `ECHO_MS`; that mode when it just was.
    pub fn expire(&mut self, now: u64) -> Option<NoiseMode> {
        match self.asked {
            Some((mode, at)) if now.saturating_sub(at) > ECHO_MS => {
                self.asked = None;
                Some(mode)
            }
            _ => None,
        }
    }
}

/// Ear detection from AAP, as the in-ear state of each bud, given which bud
/// is the primary (from the Proximity Pairing message, or assumed right).
pub fn worn(primary: Placement, secondary: Placement, left_primary: bool) -> crate::airpods_ear::Worn {
    let (p, s) = (primary == Placement::InEar, secondary == Placement::InEar);
    if left_primary {
        crate::airpods_ear::Worn { left: p, right: s }
    } else {
        crate::airpods_ear::Worn { left: s, right: p }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn opening_packets_are_librepods_captures() {
        assert_eq!(HANDSHAKE.to_vec(), hex("00 00 04 00 01 00 02 00 00 00 00 00 00 00 00 00"));
        assert_eq!(SET_FEATURES.to_vec(), hex("04 00 04 00 4d 00 ff 00 00 00 00 00 00 00"));
        assert_eq!(REQUEST_NOTIFICATIONS.to_vec(), hex("04 00 04 00 0F 00 FF FF FF FF"));
        assert_eq!(PSM, 4097);
    }

    #[test]
    fn setting_each_mode() {
        assert_eq!(
            set_noise_mode(NoiseMode::Off).to_vec(),
            hex("04 00 04 00 09 00 0D 01 00 00 00")
        );
        assert_eq!(
            set_noise_mode(NoiseMode::Anc).to_vec(),
            hex("04 00 04 00 09 00 0D 02 00 00 00")
        );
        assert_eq!(
            set_noise_mode(NoiseMode::Transparency).to_vec(),
            hex("04 00 04 00 09 00 0D 03 00 00 00")
        );
        assert_eq!(
            set_noise_mode(NoiseMode::Adaptive).to_vec(),
            hex("04 00 04 00 09 00 0D 04 00 00 00")
        );
        for m in NoiseMode::ALL {
            assert_eq!(NoiseMode::parse(m.id()), Some(m));
            assert_eq!(parse(&set_noise_mode(m)), Some(Packet::NoiseMode(m)), "the echo reads back");
        }
        assert_eq!(NoiseMode::parse("loud"), None);
    }

    #[test]
    fn reads_capod_captures() {
        // CAPod AirPodsProAapSessionTest (AirPods Pro, firmware 51.9.6).
        assert_eq!(
            parse(&hex("01 00 04 00 00 00 01 00 03 00 04 00 B1 E1 04 00 51 E2")),
            Some(Packet::Connected)
        );
        assert_eq!(
            parse(&hex("04 00 04 00 09 00 0D 01 00 00 00")),
            Some(Packet::NoiseMode(NoiseMode::Off))
        );
        assert_eq!(
            parse(&hex("04 00 04 00 09 00 0D 02 00 00 00")),
            Some(Packet::NoiseMode(NoiseMode::Anc))
        );
        assert_eq!(
            parse(&hex("04 00 04 00 09 00 0D 03 00 00 00")),
            Some(Packet::NoiseMode(NoiseMode::Transparency))
        );
        // Other settings (press speed, tone volume): not the mode.
        assert_eq!(parse(&hex("04 00 04 00 09 00 17 00 00 00 00")), Some(Packet::Other(0x0009)));
        assert_eq!(parse(&hex("04 00 04 00 09 00 1F 50 50 00 00")), Some(Packet::Other(0x0009)));
        // Ear detection.
        assert_eq!(
            parse(&hex("04 00 04 00 06 00 00 02")),
            Some(Packet::Ears {
                primary: Placement::InEar,
                secondary: Placement::InCase
            })
        );
        assert_eq!(
            parse(&hex("04 00 04 00 06 00 02 03")),
            Some(Packet::Ears {
                primary: Placement::InCase,
                secondary: Placement::Gone
            })
        );
        // Battery: both buds charging at 100 %, the case at 86 %.
        assert_eq!(
            parse(&hex("04 00 04 00 04 00 03 02 01 64 01 01 04 01 64 01 01 08 01 56 02 01")),
            Some(Packet::Batteries(vec![
                Battery {
                    part: Part::Right,
                    percent: 100,
                    charging: true
                },
                Battery {
                    part: Part::Left,
                    percent: 100,
                    charging: true
                },
                Battery {
                    part: Part::Case,
                    percent: 86,
                    charging: false
                },
            ]))
        );
        // The case not connected (no bud in it): left out.
        let Some(Packet::Batteries(b)) = parse(&hex("04 00 04 00 04 00 03 02 01 63 02 01 04 01 64 02 01 08 01 00 04 01")) else {
            panic!()
        };
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].percent, 99);
    }

    #[test]
    fn rejects_what_is_not_aap() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[0x04, 0x00, 0x04]), None);
        assert_eq!(parse(&hex("05 00 04 00 09 00 0D 02 00 00 00")), None);
        // A mode byte no one knows: not taken for a mode.
        assert_eq!(parse(&hex("04 00 04 00 09 00 0D 09 00 00 00")), Some(Packet::Other(9)));
        // A battery packet that says more than it carries.
        assert_eq!(parse(&hex("04 00 04 00 04 00 03 02 01")), Some(Packet::Batteries(vec![])));
    }

    #[test]
    fn a_session_follows_the_mode_and_drops_unanswered_asks() {
        let mut s = Session::new();
        assert_eq!(s.received(&Packet::Connected), None);
        assert!(s.connected);
        assert_eq!(s.received(&Packet::NoiseMode(NoiseMode::Anc)), Some(NoiseMode::Anc));
        assert_eq!(s.received(&Packet::NoiseMode(NoiseMode::Anc)), None, "not news");
        let p = s.ask(NoiseMode::Transparency, 1_000);
        assert_eq!(p, set_noise_mode(NoiseMode::Transparency));
        assert_eq!(s.expire(2_000), None);
        assert_eq!(
            s.received(&Packet::NoiseMode(NoiseMode::Transparency)),
            Some(NoiseMode::Transparency)
        );
        assert_eq!(s.asked, None);
        s.ask(NoiseMode::Adaptive, 5_000);
        assert_eq!(s.expire(5_000 + ECHO_MS + 1), Some(NoiseMode::Adaptive));
        assert_eq!(s.mode, Some(NoiseMode::Transparency));
    }

    #[test]
    fn modes_by_model_and_ears_by_primary() {
        let pro = crate::airpods::model(0x200E).noise();
        assert!(NoiseMode::Anc.supported(pro) && NoiseMode::Off.supported(pro) && !NoiseMode::Adaptive.supported(pro));
        let plain = crate::airpods::model(0x2013).noise();
        assert!(NoiseMode::ALL.iter().all(|m| !m.supported(plain)));
        let w = worn(Placement::InEar, Placement::InCase, true);
        assert!(w.left && !w.right);
        let w = worn(Placement::InEar, Placement::OutOfEar, false);
        assert!(!w.left && w.right);
    }
}
