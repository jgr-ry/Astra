//! The battery of Bluetooth devices, where Windows knows it (round K; ADR 0021).
//!
//! Windows has no public API for it. It keeps the level as a device property
//! — `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2`, one byte, percent — on the
//! device node of headsets that report it over Hands-Free (and some others);
//! it is what Settings › Bluetooth shows for them. The key is not in the SDK
//! (so not in the `windows` crate): it is the one the community reads, with
//! the same documented SetupAPI calls used here. A device without it is not
//! listed. Read-only: nothing is asked of the device itself.
//!
//! Elsewhere (Linux) nothing yet.

/// One device with its battery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceBattery {
    /// Its friendly name ("WH-1000XM4 Hands-Free AG").
    pub name: String,
    pub percent: u8,
    /// The device instance (to tell two nodes of one device apart).
    pub instance_id: String,
}

/// The present devices that report a battery level, as Windows has it now.
pub fn batteries() -> Vec<DeviceBattery> {
    imp::batteries()
}

/// The names of the Bluetooth devices paired with this PC (connected or
/// not): "AirPods Pro de Jose", "iPhone de Jose". Read-only, from Windows'
/// device list (the device nodes `BTHENUM\DEV_…` and `BTHLE\DEV_…`).
pub fn paired_names() -> Vec<String> {
    let mut names = imp::paired_names();
    names.sort();
    names.dedup();
    names
}

/// A paired classic (BR/EDR) Bluetooth device: what «Bloquear al alejarte»
/// can look for (a phone paired in Settings › Bluetooth).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub name: String,
    /// Its Bluetooth address (stable for a paired device).
    pub address: u64,
}

/// The classic Bluetooth devices paired with this PC (connected or not), by
/// name. Read-only, like `paired_names`.
pub fn paired_classic() -> Vec<PairedDevice> {
    let mut out: Vec<PairedDevice> = imp::paired_nodes()
        .into_iter()
        .filter_map(|(id, name)| classic_address(&id).map(|address| PairedDevice { name, address }))
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.address.cmp(&b.address)));
    out.dedup_by_key(|d| d.address);
    out
}

/// The address of a classic device node (`BTHENUM\DEV_D0D2B0123456\…`).
pub fn classic_address(instance_id: &str) -> Option<u64> {
    let id = instance_id.to_ascii_uppercase();
    let rest = id.strip_prefix("BTHENUM\\DEV_")?;
    let hex = rest.split('\\').next()?;
    astra_core::proximity::parse_address(hex)
}

/// Whether a device instance id is a paired Bluetooth device itself (not one
/// of its services, not the adapter).
pub fn is_device_node(instance_id: &str) -> bool {
    let id = instance_id.to_ascii_uppercase();
    id.starts_with("BTHENUM\\DEV_") || id.starts_with("BTHLE\\DEV_")
}

#[cfg(windows)]
mod imp {
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES,
        DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::Properties::{
        DEVPKEY_Device_FriendlyName, DEVPKEY_Device_InstanceId, DEVPKEY_NAME, DEVPROPTYPE, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
    };
    use windows::Win32::Foundation::DEVPROPKEY;

    use super::DeviceBattery;

    /// Not in the SDK: the battery level Windows keeps on the device node.
    const BATTERY: DEVPROPKEY = DEVPROPKEY {
        fmtid: GUID::from_u128(0x104e_a319_6ee2_4701_bd47_8ddb_f425_bbe5),
        pid: 2,
    };
    /// Enough for any PC; a runaway enumeration stops here.
    const MAX_DEVICES: u32 = 8192;

    /// Every device node (present or not) with its friendly name, for those
    /// that `keep` says yes to by their instance id.
    fn devices(present_only: bool, keep: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let flags = if present_only {
            DIGCF_PRESENT | DIGCF_ALLCLASSES
        } else {
            DIGCF_ALLCLASSES
        };
        let Ok(set) = (unsafe { SetupDiGetClassDevsW(None, PCWSTR::null(), None, flags) }) else {
            return out;
        };
        for index in 0..MAX_DEVICES {
            let mut data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) }.is_err() {
                break;
            }
            let instance_id = text(set, &data, &DEVPKEY_Device_InstanceId).unwrap_or_default();
            if !keep(&instance_id) {
                continue;
            }
            if let Some(name) = text(set, &data, &DEVPKEY_Device_FriendlyName).or_else(|| text(set, &data, &DEVPKEY_NAME)) {
                out.push((instance_id, name));
            }
        }
        let _ = unsafe { SetupDiDestroyDeviceInfoList(set) };
        out
    }

    pub fn paired_names() -> Vec<String> {
        paired_nodes().into_iter().map(|(_, n)| n).collect()
    }

    /// (instance id, name) of every paired device node.
    pub fn paired_nodes() -> Vec<(String, String)> {
        devices(false, super::is_device_node)
    }

    pub fn batteries() -> Vec<DeviceBattery> {
        let mut out = Vec::new();
        // Every present device of every class.
        let Ok(set) = (unsafe { SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_ALLCLASSES) }) else {
            return out;
        };
        for index in 0..MAX_DEVICES {
            let mut data = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut data) }.is_err() {
                break;
            }
            let mut kind = DEVPROPTYPE::default();
            let mut level = [0u8; 1];
            let read = unsafe { SetupDiGetDevicePropertyW(set, &data, &BATTERY, &mut kind, Some(&mut level), None, 0) };
            if read.is_err() || kind != DEVPROP_TYPE_BYTE || level[0] > 100 {
                continue;
            }
            let name = text(set, &data, &DEVPKEY_Device_FriendlyName)
                .or_else(|| text(set, &data, &DEVPKEY_NAME))
                .unwrap_or_default();
            let instance_id = text(set, &data, &DEVPKEY_Device_InstanceId).unwrap_or_default();
            out.push(DeviceBattery {
                name,
                percent: level[0],
                instance_id,
            });
        }
        let _ = unsafe { SetupDiDestroyDeviceInfoList(set) };
        out
    }

    /// A string property (UTF-16, NUL-terminated).
    fn text(set: HDEVINFO, data: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
        let mut kind = DEVPROPTYPE::default();
        let mut size = 0u32;
        // The first call only says how big it is (and fails for that reason).
        let _ = unsafe { SetupDiGetDevicePropertyW(set, data, key, &mut kind, None, Some(&mut size), 0) };
        if kind != DEVPROP_TYPE_STRING || !(2..=8192).contains(&size) {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        unsafe { SetupDiGetDevicePropertyW(set, data, key, &mut kind, Some(&mut buf), None, 0) }.ok()?;
        let (pairs, _) = buf.as_chunks::<2>();
        let wide: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let s = String::from_utf16_lossy(&wide);
        let s = s.trim_end_matches('\0').trim();
        (!s.is_empty()).then(|| s.to_string())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn batteries() -> Vec<super::DeviceBattery> {
        Vec::new()
    }

    pub fn paired_names() -> Vec<String> {
        Vec::new()
    }

    pub fn paired_nodes() -> Vec<(String, String)> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{classic_address, is_device_node};

    #[test]
    fn classic_addresses_from_device_nodes() {
        assert_eq!(
            classic_address("BTHENUM\\DEV_D0D2B0123456\\7&2B3C&0&BLUETOOTHDEVICE_D0D2B0123456"),
            Some(0xD0D2_B012_3456)
        );
        assert_eq!(classic_address("bthenum\\dev_d0d2b0123456\\7&1"), Some(0xD0D2_B012_3456));
        // Bluetooth LE nodes and services are not what is paged.
        assert_eq!(classic_address("BTHLE\\DEV_D0D2B0123456\\8&1a2b&0&d0d2b0123456"), None);
        assert_eq!(
            classic_address("BTHENUM\\{0000110B-0000-1000-8000-00805F9B34FB}_LOCALMFG&004C\\7&1&0&D0D2B0123456_C00000000"),
            None
        );
        assert_eq!(classic_address("BTHENUM\\DEV_XYZ\\1"), None);
    }

    #[test]
    fn device_nodes_not_their_services() {
        assert!(is_device_node(
            "BTHENUM\\DEV_D0D2B0123456\\7&2B3C&0&BLUETOOTHDEVICE_D0D2B0123456"
        ));
        assert!(is_device_node("BTHLE\\Dev_d0d2b0123456\\8&1a2b&0&d0d2b0123456"));
        assert!(!is_device_node(
            "BTHENUM\\{0000110B-0000-1000-8000-00805F9B34FB}_LOCALMFG&004C\\7&1&0&D0D2B0123456_C00000000"
        ));
        assert!(!is_device_node("USB\\VID_8087&PID_0026\\5&1"));
    }
}
