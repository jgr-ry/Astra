//! Bluetooth devices low on battery (round M, M-5): which of the levels
//! Windows keeps are worth a word in the closed drop. Pure: the app reads the
//! levels (`astra_platform::bluetooth::batteries`) at most every 10 minutes.

use serde::Serialize;

/// Under this a device's battery shows (percent).
pub const LOW: u8 = 20;

/// One device low on battery, as the drop shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LowDevice {
    pub name: String,
    pub percent: u8,
}

/// The parts Windows adds to one device's nodes ("WH-1000XM4 Hands-Free AG",
/// "… Avrcp Transport"): one device, one name.
const NODE_SUFFIXES: &[&str] = &[
    " hands-free ag audio",
    " hands-free ag",
    " hands-free",
    " avrcp transport",
    " stereo",
    " a2dp sink",
];

/// The device's name without the profile Windows names the node after.
pub fn device_name(node: &str) -> String {
    let mut name = node.trim().to_string();
    loop {
        let lower = name.to_ascii_lowercase();
        match NODE_SUFFIXES.iter().find(|s| lower.ends_with(*s) && lower.len() > s.len()) {
            Some(s) => name.truncate(name.len() - s.len()),
            None => break,
        }
        name = name.trim_end().to_string();
    }
    name
}

/// The devices under [`LOW`] (one entry per device, its lowest node), lowest
/// first; nameless nodes left out.
pub fn low_devices(levels: impl IntoIterator<Item = (String, u8)>) -> Vec<LowDevice> {
    let mut out: Vec<LowDevice> = Vec::new();
    for (node, percent) in levels {
        let name = device_name(&node);
        if name.is_empty() || percent > 100 {
            continue;
        }
        match out.iter_mut().find(|d| d.name == name) {
            Some(d) => d.percent = d.percent.min(percent),
            None => out.push(LowDevice { name, percent }),
        }
    }
    out.retain(|d| d.percent < LOW);
    out.sort_by(|a, b| a.percent.cmp(&b.percent).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_name_per_device() {
        assert_eq!(device_name("WH-1000XM4 Hands-Free AG"), "WH-1000XM4");
        assert_eq!(device_name("WH-1000XM4 Avrcp Transport"), "WH-1000XM4");
        assert_eq!(device_name("Xbox Wireless Controller"), "Xbox Wireless Controller");
        assert_eq!(device_name("  Hands-Free  "), "Hands-Free");
    }

    #[test]
    fn only_devices_under_twenty_percent_lowest_first() {
        let low = low_devices([
            ("WH-1000XM4 Hands-Free AG".to_string(), 18),
            ("WH-1000XM4 Avrcp Transport".to_string(), 15),
            ("Mando".to_string(), 9),
            ("Ratón".to_string(), 20),
            ("Teclado".to_string(), 80),
            (String::new(), 3),
            ("Raro".to_string(), 200),
        ]);
        assert_eq!(
            low,
            vec![
                LowDevice {
                    name: "Mando".into(),
                    percent: 9
                },
                LowDevice {
                    name: "WH-1000XM4".into(),
                    percent: 15
                },
            ]
        );
        // No device reporting a level: nothing, ever.
        assert!(low_devices(Vec::<(String, u8)>::new()).is_empty());
    }
}
