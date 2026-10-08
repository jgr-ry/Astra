//! The battery of Bluetooth devices (headphones, controllers, mice) for the
//! System page (ADR 0015).
//!
//! - **Windows** has no public API for it. Windows' own Settings shows the level
//!   it keeps on the device's nodes as the property
//!   `{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2` (a byte, 0–100): not documented,
//!   read the way known open-source monitors do (`PnpObject` with that key as an
//!   extra property). Devices that do not report it are simply not listed.
//! - **Linux**: BlueZ's documented `org.bluez.Battery1` interface (D-Bus).

use serde::Serialize;

/// A device and its battery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    /// Stable for the device (container id on Windows, object path on Linux).
    pub id: String,
    pub name: String,
    pub percent: u8,
}

/// Bluetooth batteries can be looked for here.
pub fn available() -> bool {
    cfg!(any(windows, target_os = "linux"))
}

/// The paired devices that report a battery level.
pub fn batteries() -> Result<Vec<Battery>, String> {
    imp::batteries()
}

/// Every device node that carries a battery level, as found (for the probe).
pub fn raw() -> Result<Vec<String>, String> {
    imp::raw()
}

#[cfg(windows)]
mod imp {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use windows::core::{Interface, GUID, HSTRING};
    use windows::Devices::Enumeration::Pnp::{PnpObject, PnpObjectType};
    use windows::Foundation::{IPropertyValue, IReference, PropertyType};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows_collections::IIterable;

    use super::Battery;
    use crate::winrt::join_within;

    const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
    const CONTAINER: &str = "System.Devices.ContainerId";
    const NAME: &str = "System.ItemNameDisplay";
    const INSTANCE: &str = "System.Devices.DeviceInstanceId";
    const LIMIT: Duration = Duration::from_secs(8);

    struct Node {
        instance: String,
        name: String,
        container: Option<String>,
        percent: Option<u8>,
    }

    fn com() {
        // SAFETY: per-thread initialisation; "already initialised" is harmless.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn props(list: &[&str]) -> IIterable<HSTRING> {
        IIterable::from(list.iter().map(|s| HSTRING::from(*s)).collect::<Vec<_>>())
    }

    fn text(v: &windows::core::IInspectable) -> Option<String> {
        let p = v.cast::<IPropertyValue>().ok()?;
        match p.Type().ok()? {
            PropertyType::String => p.GetString().ok().map(|s| s.to_string()),
            // Device containers are named "{GUID}".
            PropertyType::Guid => p.GetGuid().ok().map(|g: GUID| format!("{{{g:?}}}")),
            _ => None,
        }
    }

    fn byte(v: &windows::core::IInspectable) -> Option<u8> {
        if let Ok(r) = v.cast::<IReference<u8>>() {
            return r.Value().ok();
        }
        let p = v.cast::<IPropertyValue>().ok()?;
        match p.Type().ok()? {
            PropertyType::UInt8 => p.GetUInt8().ok(),
            PropertyType::UInt32 => p.GetUInt32().ok().map(|x| x.min(255) as u8),
            PropertyType::Int32 => p.GetInt32().ok().map(|x| x.clamp(0, 255) as u8),
            _ => None,
        }
    }

    /// The Bluetooth device nodes (classic and LE) with what we read of them.
    fn nodes() -> Result<Vec<Node>, String> {
        com();
        let filter = HSTRING::from(format!("{INSTANCE}:~<\"BTH\""));
        let found =
            PnpObject::FindAllAsyncAqsFilter(PnpObjectType::Device, &props(&[BATTERY, CONTAINER, NAME, INSTANCE]), &filter)
                .and_then(|op| join_within(op, LIMIT))
                .map_err(|e| format!("bluetooth: {e}"))?;
        let mut out = Vec::new();
        for o in found {
            let Ok(map) = o.Properties() else { continue };
            let get = |k: &str| map.Lookup(&HSTRING::from(k)).ok();
            out.push(Node {
                instance: get(INSTANCE)
                    .as_ref()
                    .and_then(text)
                    .or_else(|| o.Id().ok().map(|s| s.to_string()))
                    .unwrap_or_default(),
                name: get(NAME).as_ref().and_then(text).unwrap_or_default(),
                container: get(CONTAINER).as_ref().and_then(text),
                percent: get(BATTERY).as_ref().and_then(byte),
            });
        }
        Ok(out)
    }

    /// The name the user sees for a device (its container's).
    fn container_name(id: &str) -> Option<String> {
        let o = PnpObject::CreateFromIdAsync(PnpObjectType::DeviceContainer, &HSTRING::from(id), &props(&[NAME]))
            .and_then(|op| join_within(op, LIMIT))
            .ok()?;
        o.Properties().ok()?.Lookup(&HSTRING::from(NAME)).ok().as_ref().and_then(text)
    }

    pub fn batteries() -> Result<Vec<Battery>, String> {
        let mut by_device: BTreeMap<String, (String, u8)> = BTreeMap::new();
        for n in nodes()? {
            let Some(p) = n.percent.filter(|p| *p <= 100) else { continue };
            let key = n.container.clone().unwrap_or_else(|| n.instance.clone());
            let e = by_device.entry(key).or_insert((n.name.clone(), p));
            // Several nodes of one device can carry it; the newest is not known, keep the lowest.
            e.1 = e.1.min(p);
        }
        Ok(by_device
            .into_iter()
            .map(|(id, (name, percent))| {
                let name = container_name(&id).filter(|s| !s.is_empty()).unwrap_or(name);
                Battery { id, name, percent }
            })
            .collect())
    }

    pub fn raw() -> Result<Vec<String>, String> {
        Ok(nodes()?
            .into_iter()
            .map(|n| {
                format!(
                    "{} | {} | container={} | battery={}",
                    n.instance,
                    n.name,
                    n.container.unwrap_or_default(),
                    n.percent.map_or("-".to_string(), |p| p.to_string())
                )
            })
            .collect())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::time::Duration;

    use dbus::arg::{PropMap, RefArg};
    use dbus::blocking::stdintf::org_freedesktop_dbus::ObjectManager;
    use dbus::blocking::Connection;

    use super::Battery;

    /// A BlueZ object: its path, the device's name and its battery.
    type Object = (String, Option<String>, Option<u8>);

    fn objects() -> Result<Vec<Object>, String> {
        let conn = Connection::new_system().map_err(|_| "noBluetooth".to_string())?;
        let proxy = conn.with_proxy("org.bluez", "/", Duration::from_secs(3));
        let managed = proxy.get_managed_objects().map_err(|_| "noBluetooth".to_string())?;
        let mut out = Vec::new();
        for (path, ifaces) in managed {
            let name = ifaces.get("org.bluez.Device1").and_then(|p: &PropMap| {
                p.get("Alias")
                    .or_else(|| p.get("Name"))
                    .and_then(|v| v.0.as_str().map(str::to_string))
            });
            let percent = ifaces
                .get("org.bluez.Battery1")
                .and_then(|p| p.get("Percentage"))
                .and_then(|v| v.0.as_u64())
                .map(|x| x.min(100) as u8);
            out.push((path.to_string(), name, percent));
        }
        Ok(out)
    }

    pub fn batteries() -> Result<Vec<Battery>, String> {
        Ok(objects()?
            .into_iter()
            .filter_map(|(id, name, p)| {
                Some(Battery {
                    name: name.unwrap_or_else(|| id.rsplit('/').next().unwrap_or("").to_string()),
                    id,
                    percent: p?,
                })
            })
            .collect())
    }

    pub fn raw() -> Result<Vec<String>, String> {
        Ok(objects()?
            .into_iter()
            .map(|(id, n, p)| {
                format!(
                    "{id} | {} | battery={}",
                    n.unwrap_or_default(),
                    p.map_or("-".into(), |p| p.to_string())
                )
            })
            .collect())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::Battery;

    pub fn batteries() -> Result<Vec<Battery>, String> {
        Err("unsupported".into())
    }
    pub fn raw() -> Result<Vec<String>, String> {
        Err("unsupported".into())
    }
}
