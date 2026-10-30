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
}
