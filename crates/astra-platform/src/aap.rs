//! The link to AirPods for AAP (`astra_core::aap`): a Bluetooth Classic
//! L2CAP channel on PSM 0x1001 to the AirPods connected to this computer.
//!
//! **Linux** (BlueZ): an `AF_BLUETOOTH`/`BTPROTO_L2CAP` `SOCK_SEQPACKET`
//! socket, as LibrePods' Linux app opens it (Qt's `QBluetoothSocket` with
//! `L2capProtocol` over the same BlueZ socket); the AirPods are the device
//! BlueZ says is connected and offers Apple's AAP service
//! (`74ec2172-0bad-4d01-8f77-997b2be0722a`, LibrePods' `BluetoothMonitor`).
//!
//! **Windows**: not possible from an app. Windows gives user mode RFCOMM
//! only — Winsock's Bluetooth sockets take `BTPROTO_RFCOMM` alone
//! (learn.microsoft.com, "Bluetooth and socket"), WinRT has
//! `Windows.Devices.Bluetooth.Rfcomm` and GATT but no L2CAP for Classic —
//! and an L2CAP channel is opened only by a kernel-mode profile driver with
//! Bluetooth Request Blocks (`BRB_L2CA_OPEN_CHANNEL`, bthddi.h; "These BRBs
//! are not accessible to user mode", OSR community). That is why MagicPods
//! needs its own "MagicAAP" driver (unsigned: Windows in test mode, Windows
//! Central) and WPods ships its own drivers too. ASTRA installs no driver:
//! on Windows `open` answers `Unsupported` and the feature is not offered.

use std::time::Duration;

/// Apple's AAP service, as BlueZ lists it among a device's UUIDs.
pub const AAP_UUID: &str = "74ec2172-0bad-4d01-8f77-997b2be0722a";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AapError {
    /// No L2CAP for apps here (Windows, macOS).
    Unsupported,
    /// No AirPods connected.
    NotFound,
    /// The channel could not be opened, or broke.
    Link(String),
}

impl std::fmt::Display for AapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AapError::Unsupported => f.write_str("unsupported"),
            AapError::NotFound => f.write_str("not found"),
            AapError::Link(e) => write!(f, "link: {e}"),
        }
    }
}

/// AirPods connected to this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AapTarget {
    pub address: u64,
    pub name: String,
}

/// Whether this system can open the link at all (Linux).
pub fn supported() -> bool {
    cfg!(target_os = "linux")
}

/// One Bluetooth device as the system lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub address: String,
    pub name: String,
    pub connected: bool,
    pub uuids: Vec<String>,
}

/// Of the devices listed, the AirPods to talk to: connected, and offering
/// the AAP service (or, where the UUIDs are not listed, named as AirPods or
/// Beats).
pub fn pick(devices: &[Listed]) -> Option<AapTarget> {
    devices
        .iter()
        .filter(|d| d.connected)
        .find(|d| {
            d.uuids.iter().any(|u| u.eq_ignore_ascii_case(AAP_UUID))
                || (d.uuids.is_empty() && astra_core::airpods::is_apple_audio_name(&d.name))
        })
        .and_then(|d| {
            let hex: String = d.address.chars().filter(|c| *c != ':').collect();
            astra_core::proximity::parse_address(&hex).map(|address| AapTarget {
                address,
                name: d.name.clone(),
            })
        })
}

/// The AirPods connected now, if any (Linux: BlueZ; elsewhere none).
pub fn connected_airpods() -> Option<AapTarget> {
    pick(&imp::devices())
}

/// An open AAP channel; closed when dropped.
pub struct AapLink {
    inner: imp::Link,
}

impl AapLink {
    /// Opens the channel to `address` (blocks for up to a few seconds).
    pub fn open(address: u64) -> Result<Self, AapError> {
        imp::Link::open(address).map(|inner| AapLink { inner })
    }

    pub fn send(&self, bytes: &[u8]) -> Result<(), AapError> {
        self.inner.send(bytes)
    }

    /// The next packet, waiting up to `wait`; None when none came.
    pub fn recv(&self, wait: Duration) -> Result<Option<Vec<u8>>, AapError> {
        self.inner.recv(wait)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::time::Duration;

    use dbus::arg::RefArg;
    use dbus::blocking::stdintf::org_freedesktop_dbus::ObjectManager;
    use dbus::blocking::Connection;

    use super::{AapError, Listed};

    /// BlueZ's devices (org.bluez Device1), as listed now.
    pub fn devices() -> Vec<Listed> {
        let Ok(conn) = Connection::new_system() else {
            return Vec::new();
        };
        let proxy = conn.with_proxy("org.bluez", "/", Duration::from_secs(2));
        let Ok(objects) = proxy.get_managed_objects() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (_, ifaces) in objects {
            let Some(dev) = ifaces.get("org.bluez.Device1") else {
                continue;
            };
            let text = |k: &str| dev.get(k).and_then(|v| v.0.as_str()).map(str::to_string);
            let Some(address) = text("Address") else { continue };
            let name = text("Alias").or_else(|| text("Name")).unwrap_or_default();
            let connected = dev.get("Connected").and_then(|v| v.0.as_u64()).unwrap_or(0) != 0;
            let uuids = dev
                .get("UUIDs")
                .and_then(|v| v.0.as_iter())
                .map(|it| it.filter_map(|u| u.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            out.push(Listed {
                address,
                name,
                connected,
                uuids,
            });
        }
        out
    }

    const BTPROTO_L2CAP: libc::c_int = 0;

    /// `struct sockaddr_l2` (bluetooth/l2cap.h).
    #[repr(C)]
    struct SockaddrL2 {
        l2_family: libc::sa_family_t,
        l2_psm: u16,
        /// `bdaddr_t`: the address, least significant byte first.
        l2_bdaddr: [u8; 6],
        l2_cid: u16,
        l2_bdaddr_type: u8,
    }

    pub struct Link {
        fd: libc::c_int,
    }

    fn last_error() -> AapError {
        AapError::Link(std::io::Error::last_os_error().to_string())
    }

    impl Link {
        pub fn open(address: u64) -> Result<Self, AapError> {
            // SAFETY: plain socket calls; the fd is owned by `Link` and closed on drop.
            let fd = unsafe { libc::socket(libc::AF_BLUETOOTH, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, BTPROTO_L2CAP) };
            if fd < 0 {
                return Err(last_error());
            }
            let link = Link { fd };
            let bytes = address.to_le_bytes();
            let addr = SockaddrL2 {
                l2_family: libc::AF_BLUETOOTH as libc::sa_family_t,
                l2_psm: astra_core::aap::PSM.to_le(),
                l2_bdaddr: [bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]],
                l2_cid: 0,
                // BDADDR_BREDR: a Classic address.
                l2_bdaddr_type: 0,
            };
            // SAFETY: `addr` lives for the call and its size is passed.
            let r = unsafe {
                libc::connect(
                    fd,
                    (&addr as *const SockaddrL2).cast::<libc::sockaddr>(),
                    std::mem::size_of::<SockaddrL2>() as libc::socklen_t,
                )
            };
            if r < 0 {
                return Err(last_error());
            }
            Ok(link)
        }

        pub fn send(&self, bytes: &[u8]) -> Result<(), AapError> {
            // SAFETY: `bytes` is valid for its length.
            let n = unsafe { libc::send(self.fd, bytes.as_ptr().cast(), bytes.len(), libc::MSG_NOSIGNAL) };
            if n < 0 {
                return Err(last_error());
            }
            Ok(())
        }

        pub fn recv(&self, wait: Duration) -> Result<Option<Vec<u8>>, AapError> {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let ms = wait.as_millis().min(i32::MAX as u128) as libc::c_int;
            // SAFETY: one valid pollfd.
            let r = unsafe { libc::poll(&mut pfd, 1, ms) };
            if r < 0 {
                return Err(last_error());
            }
            if r == 0 {
                return Ok(None);
            }
            if pfd.revents & (libc::POLLHUP | libc::POLLERR) != 0 && pfd.revents & libc::POLLIN == 0 {
                return Err(AapError::Link("closed".into()));
            }
            let mut buf = vec![0u8; 1024];
            // SAFETY: `buf` is valid for its length.
            let n = unsafe { libc::recv(self.fd, buf.as_mut_ptr().cast(), buf.len(), 0) };
            if n < 0 {
                return Err(last_error());
            }
            if n == 0 {
                return Err(AapError::Link("closed".into()));
            }
            buf.truncate(n as usize);
            Ok(Some(buf))
        }
    }

    impl Drop for Link {
        fn drop(&mut self) {
            // SAFETY: the fd is ours and closed once.
            unsafe { libc::close(self.fd) };
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use std::time::Duration;

    use super::{AapError, Listed};

    pub fn devices() -> Vec<Listed> {
        Vec::new()
    }

    /// See the module's notes: Windows opens no L2CAP channel for an app.
    pub struct Link;

    impl Link {
        pub fn open(_address: u64) -> Result<Self, AapError> {
            Err(AapError::Unsupported)
        }

        pub fn send(&self, _bytes: &[u8]) -> Result<(), AapError> {
            Err(AapError::Unsupported)
        }

        pub fn recv(&self, _wait: Duration) -> Result<Option<Vec<u8>>, AapError> {
            Err(AapError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(address: &str, name: &str, connected: bool, uuids: &[&str]) -> Listed {
        Listed {
            address: address.into(),
            name: name.into(),
            connected,
            uuids: uuids.iter().map(|u| u.to_string()).collect(),
        }
    }

    #[test]
    fn picks_the_connected_airpods() {
        let list = [
            dev("AA:BB:CC:DD:EE:01", "AirPods Pro de Sylvia", false, &[AAP_UUID]),
            dev(
                "AA:BB:CC:DD:EE:02",
                "WH-1000XM4",
                true,
                &["0000110b-0000-1000-8000-00805f9b34fb"],
            ),
            dev(
                "AA:BB:CC:DD:EE:03",
                "Auriculares",
                true,
                &["74EC2172-0BAD-4D01-8F77-997B2BE0722A"],
            ),
        ];
        assert_eq!(
            pick(&list),
            Some(AapTarget {
                address: 0xAABB_CCDD_EE03,
                name: "Auriculares".into()
            })
        );
        // Without UUIDs listed, the name says it.
        assert_eq!(
            pick(&[dev("AA:BB:CC:DD:EE:04", "AirPods Pro de Jose", true, &[])]).map(|t| t.address),
            Some(0xAABB_CCDD_EE04)
        );
        assert_eq!(pick(&[dev("AA:BB:CC:DD:EE:04", "JBL Flip 6", true, &[])]), None);
        assert_eq!(pick(&[dev("nonsense", "AirPods", true, &[AAP_UUID])]), None);
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn windows_has_no_link() {
        if !supported() {
            assert_eq!(AapLink::open(1).err(), Some(AapError::Unsupported));
        }
    }
}
