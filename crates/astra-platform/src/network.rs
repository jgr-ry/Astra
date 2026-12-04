//! The internet going and coming back, and a VPN coming up or going down
//! (the quick alerts "Sin conexión a internet", "Vuelve a haber internet ·
//! Casa", "VPN activada · Trabajo"). Only whether there is internet, the
//! Wi-Fi's name and the VPN's name are read: never any traffic.
//!
//! - **Windows**: `NetworkInformation.NetworkStatusChanged` (WinRT) wakes a
//!   thread of its own, which reads, after `SETTLE` for the change to
//!   finish: `GetInternetConnectionProfile` and its connectivity level
//!   (internet, or a captive portal that is still a connection: counted as
//!   online rather than say "no internet" falsely), the Wi-Fi's SSID (or the
//!   profile's name, which is the SSID unless renamed: Windows 11 24H2 hides
//!   the SSID from apps without location access), and the VPN from
//!   `GetAdaptersAddresses` — an adapter that is up and is a VPN by its
//!   type or its driver (`is_vpn_adapter`). It also reads every
//!   `POLL_EVERY`, in case a change sends no event (some VPN clients).
//! - **Linux**: NetworkManager over the system D-Bus, read every
//!   `POLL_EVERY` on the same thread: its `State` (connected globally),
//!   the primary connection's name when it is Wi-Fi, and an active VPN or
//!   WireGuard connection. Without NetworkManager: no alerts.
//!
//! What is said (`NetTracker`): the first reading is where things are, never
//! an alert; "no internet" only once it has lasted `OFFLINE_AFTER` (a Wi-Fi
//! roaming between access points, a VPN reconnecting, says nothing); "back"
//! only after "no internet" was said, once; the VPN only while online (the
//! VPN dropping with the internet is the internet's news).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the internet must be gone before it is said.
pub const OFFLINE_AFTER: Duration = Duration::from_secs(3);
/// Read again this often, events or not.
pub const POLL_EVERY: Duration = Duration::from_secs(5);
/// After an event, how long to let the change finish before reading.
pub const SETTLE: Duration = Duration::from_millis(600);

/// The network as read once.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetState {
    /// There is internet (or at least a connection that should have it).
    pub online: bool,
    /// The Wi-Fi's name, when the connection to the internet is a Wi-Fi.
    pub wifi: Option<String>,
    /// The VPN that is up (its name), if any.
    pub vpn: Option<String>,
}

/// What changed, to be said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetChange {
    Offline,
    /// The internet is back (through this Wi-Fi, when it is one).
    Online {
        wifi: Option<String>,
    },
    /// A VPN came up (`on`) or went down; its name when known.
    Vpn {
        on: bool,
        name: Option<String>,
    },
}

/// Turns readings into what is worth saying (see the module's notes).
#[derive(Debug, Default)]
pub struct NetTracker {
    /// Whether "online" is what was last said (or found at the start).
    said_online: Option<bool>,
    /// Since when the internet has been gone, while that is not said yet.
    offline_since: Option<Instant>,
    /// The VPN last seen (while online), with its name.
    vpn: Option<Option<String>>,
}

impl NetTracker {
    /// A reading at `now`: what to say. `None` (nothing could be read) says
    /// nothing and changes nothing.
    pub fn read(&mut self, state: Option<&NetState>, now: Instant) -> Vec<NetChange> {
        let Some(s) = state else { return Vec::new() };
        let mut out = Vec::new();
        let Some(said) = self.said_online else {
            // The start: where things are.
            self.said_online = Some(s.online);
            self.vpn = s.online.then(|| s.vpn.clone());
            return out;
        };
        if s.online {
            self.offline_since = None;
            if !said {
                self.said_online = Some(true);
                out.push(NetChange::Online { wifi: s.wifi.clone() });
            }
            let before = self.vpn.replace(s.vpn.clone());
            // Not known before (came back online): the VPN is where it is.
            if let Some(before) = before {
                match (&before, &s.vpn) {
                    (None, Some(name)) => out.push(NetChange::Vpn {
                        on: true,
                        name: Some(name.clone()).filter(|n| !n.is_empty()),
                    }),
                    (Some(name), None) => out.push(NetChange::Vpn {
                        on: false,
                        name: Some(name.clone()).filter(|n| !n.is_empty()),
                    }),
                    _ => {}
                }
            }
        } else {
            // Offline: what the VPN does meanwhile is not news.
            self.vpn = None;
            if said {
                let since = *self.offline_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= OFFLINE_AFTER {
                    self.said_online = Some(false);
                    self.offline_since = None;
                    out.push(NetChange::Offline);
                }
            }
        }
        out
    }

    /// When to read again for "no internet" to be said on time (the
    /// internet gone, not said yet).
    pub fn due(&self) -> Option<Instant> {
        self.offline_since.map(|t| t + OFFLINE_AFTER)
    }
}

/// IANA interface types (ipifcons.h).
pub const IF_TYPE_ETHERNET: u32 = 6;
pub const IF_TYPE_PPP: u32 = 23;
pub const IF_TYPE_PROP_VIRTUAL: u32 = 53;
pub const IF_TYPE_TUNNEL: u32 = 131;

/// Drivers of VPN clients, as their adapters describe themselves (lower case).
const VPN_DRIVERS: &[&str] = &[
    "wireguard",
    "wintun",
    "tap-windows",
    "tap-win32",
    "openvpn",
    "ovpn-dco",
    "tailscale",
    "zerotier",
    "nordlynx",
    "nordvpn",
    "protonvpn",
    "proton vpn",
    "mullvad",
    "expressvpn",
    "surfshark",
    "cyberghost",
    "pia ",
    "private internet access",
    "windscribe",
    "cloudflare warp",
    "anyconnect",
    "cisco ",
    "globalprotect",
    "pangp",
    "fortinet",
    "fortissl",
    "forticlient",
    "juniper",
    "pulse secure",
    "ivanti",
    "sonicwall",
    "checkpoint",
    "check point",
    "f5 ",
    "hamachi",
    "softether",
    "vpn",
];

/// Tunnels Windows keeps up for IPv6 on its own: never a VPN.
const SYSTEM_TUNNELS: &[&str] = &["teredo", "isatap", "6to4", "ip-https", "iphttps"];

/// Whether an adapter that is up is a VPN: a dial-up (PPP) adapter —
/// Windows' own VPN connections (IKEv2, L2TP, SSTP, PPTP) — or one whose
/// driver is a VPN client's (WireGuard, OpenVPN's TAP, Tailscale…). Windows'
/// own IPv6 tunnels and virtual machines' adapters are not.
pub fn is_vpn_adapter(if_type: u32, description: &str, friendly: &str) -> bool {
    let d = description.to_lowercase();
    let f = friendly.to_lowercase();
    if SYSTEM_TUNNELS.iter().any(|t| d.contains(t) || f.contains(t)) {
        return false;
    }
    if if_type == IF_TYPE_PPP {
        return true;
    }
    if !matches!(if_type, IF_TYPE_ETHERNET | IF_TYPE_PROP_VIRTUAL | IF_TYPE_TUNNEL) {
        return false;
    }
    VPN_DRIVERS.iter().any(|v| d.contains(v))
}

/// Watching the network; dropping it stops (its thread ends within `POLL_EVERY`).
pub struct NetWatch {
    stop: Arc<AtomicBool>,
}

impl Drop for NetWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts watching; `on` hears each change worth saying (off the caller's
/// thread). Where nothing can be read (no NetworkManager, another system)
/// the thread ends at once and nothing is ever said; `None`: no thread.
pub fn watch(on: impl Fn(NetChange) + Send + 'static) -> Option<NetWatch> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("astra-network".into())
        .spawn(move || {
            // Asked here, not on the caller's thread (D-Bus on Linux).
            if !imp::available() {
                tracing::info!(target: "platform", "no way to read the internet connection here: no network alerts");
                return;
            }
            tracing::info!(target: "platform", "watching the internet connection and VPN");
            let (tx, rx) = mpsc::sync_channel::<()>(1);
            let _events = imp::Events::new(tx);
            let mut tracker = NetTracker::default();
            loop {
                let now = Instant::now();
                for change in tracker.read(imp::read().as_ref(), now) {
                    on(change);
                }
                let wait = tracker.due().map_or(POLL_EVERY, |due| {
                    due.saturating_duration_since(Instant::now()).min(POLL_EVERY)
                });
                match rx.recv_timeout(wait) {
                    // A change: let it finish (and fold the ones it brings).
                    Ok(()) => {
                        std::thread::sleep(SETTLE);
                        while rx.try_recv().is_ok() {}
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => std::thread::sleep(wait),
                }
                if flag.load(Ordering::Relaxed) {
                    break;
                }
            }
        })
        .ok()?;
    Some(NetWatch { stop })
}

#[cfg(windows)]
mod imp {
    use std::sync::mpsc::SyncSender;

    use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST,
        IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;

    use super::NetState;

    pub fn available() -> bool {
        true
    }

    /// The registration of `NetworkStatusChanged`; removed when dropped.
    pub struct Events(Option<i64>);

    impl Events {
        pub fn new(tx: SyncSender<()>) -> Events {
            let handler = NetworkStatusChangedEventHandler::new(move |_| {
                // Full: a reading is already due and will see this too.
                let _ = tx.try_send(());
                Ok(())
            });
            match NetworkInformation::NetworkStatusChanged(&handler) {
                Ok(token) => Events(Some(token)),
                Err(e) => {
                    tracing::warn!(target: "platform", "no network change events ({e}); reading every few seconds");
                    Events(None)
                }
            }
        }
    }

    impl Drop for Events {
        fn drop(&mut self) {
            if let Some(token) = self.0.take() {
                let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
            }
        }
    }

    pub fn read() -> Option<NetState> {
        let profile = NetworkInformation::GetInternetConnectionProfile().ok();
        let online = profile.as_ref().is_some_and(|p| {
            p.GetNetworkConnectivityLevel().is_ok_and(|l| {
                l == NetworkConnectivityLevel::InternetAccess || l == NetworkConnectivityLevel::ConstrainedInternetAccess
            })
        });
        let wifi = profile
            .as_ref()
            .filter(|p| p.IsWlanConnectionProfile().unwrap_or(false))
            .and_then(|p| {
                let ssid = p
                    .WlanConnectionProfileDetails()
                    .and_then(|d| d.GetConnectedSsid())
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let name = if ssid.trim().is_empty() {
                    p.ProfileName().map(|s| s.to_string()).unwrap_or_default()
                } else {
                    ssid
                };
                Some(name.trim().to_string()).filter(|n| !n.is_empty())
            });
        Some(NetState {
            online,
            wifi,
            vpn: vpn_adapter(),
        })
    }

    /// The first VPN adapter that is up (its friendly name: the connection's).
    fn vpn_adapter() -> Option<String> {
        let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut size: u32 = 16 * 1024;
        for _ in 0..3 {
            // u64 words: the list is 8-byte aligned.
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let head = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            // SAFETY: `buf` holds `size` bytes, aligned; Windows writes the
            // list into it and says the size it needs when it is too small.
            let err = unsafe { GetAdaptersAddresses(u32::from(AF_UNSPEC.0), flags, None, Some(head), &mut size) };
            const ERROR_BUFFER_OVERFLOW: u32 = 111;
            if err == ERROR_BUFFER_OVERFLOW {
                continue;
            }
            if err != 0 {
                return None;
            }
            let mut at = head.cast_const();
            while !at.is_null() {
                // SAFETY: a node of the list Windows wrote into `buf`, alive
                // while `buf` is; its strings are in `buf` too.
                let a = unsafe { &*at };
                if a.OperStatus == IfOperStatusUp {
                    let text = |p: windows::core::PWSTR| {
                        if p.is_null() {
                            String::new()
                        } else {
                            unsafe { p.to_string() }.unwrap_or_default()
                        }
                    };
                    let (description, friendly) = (text(a.Description), text(a.FriendlyName));
                    if super::is_vpn_adapter(a.IfType, &description, &friendly) {
                        return Some(friendly);
                    }
                }
                at = a.Next.cast_const();
            }
            return None;
        }
        None
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::sync::mpsc::SyncSender;
    use std::time::Duration;

    use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
    use dbus::blocking::Connection;
    use dbus::Path;

    use super::NetState;

    const NM: &str = "org.freedesktop.NetworkManager";
    const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
    /// NM_STATE_CONNECTED_GLOBAL.
    const CONNECTED_GLOBAL: u32 = 70;
    const TIMEOUT: Duration = Duration::from_millis(500);

    pub fn available() -> bool {
        read().is_some()
    }

    /// NetworkManager is read every few seconds: no events to hold.
    pub struct Events;

    impl Events {
        pub fn new(_tx: SyncSender<()>) -> Events {
            Events
        }
    }

    pub fn read() -> Option<NetState> {
        let conn = Connection::new_system().ok()?;
        let nm = conn.with_proxy(NM, "/org/freedesktop/NetworkManager", TIMEOUT);
        let state: u32 = nm.get(NM, "State").ok()?;
        let primary: Option<Path<'static>> = nm.get(NM, "PrimaryConnection").ok();
        let actives: Vec<Path<'static>> = nm.get(NM, "ActiveConnections").unwrap_or_default();
        let info = |path: &Path<'static>| {
            let p = conn.with_proxy(NM, path.clone(), TIMEOUT);
            let id: String = p.get(ACTIVE, "Id").unwrap_or_default();
            let kind: String = p.get(ACTIVE, "Type").unwrap_or_default();
            let vpn: bool = p.get(ACTIVE, "Vpn").unwrap_or(false);
            (id, kind, vpn)
        };
        let wifi = primary
            .filter(|p| &**p != "/")
            .map(|p| info(&p))
            .filter(|(_, kind, _)| kind == "802-11-wireless")
            .map(|(id, _, _)| id)
            .filter(|id| !id.trim().is_empty());
        let vpn = actives
            .iter()
            .map(info)
            .find(|(_, kind, vpn)| *vpn || kind == "vpn" || kind == "wireguard")
            .map(|(id, _, _)| id);
        Some(NetState {
            online: state == CONNECTED_GLOBAL,
            wifi,
            vpn,
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::sync::mpsc::SyncSender;

    use super::NetState;

    pub fn available() -> bool {
        false
    }

    pub struct Events;

    impl Events {
        pub fn new(_tx: SyncSender<()>) -> Events {
            Events
        }
    }

    pub fn read() -> Option<NetState> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(wifi: Option<&str>, vpn: Option<&str>) -> NetState {
        NetState {
            online: true,
            wifi: wifi.map(str::to_string),
            vpn: vpn.map(str::to_string),
        }
    }

    const OFF: NetState = NetState {
        online: false,
        wifi: None,
        vpn: None,
    };

    #[test]
    fn the_start_is_never_an_alert() {
        let t0 = Instant::now();
        let mut t = NetTracker::default();
        assert!(t.read(Some(&on(Some("Casa"), Some("Trabajo"))), t0).is_empty());
        let mut t = NetTracker::default();
        assert!(t.read(Some(&OFF), t0).is_empty());
        assert!(
            t.read(Some(&OFF), t0 + Duration::from_secs(10)).is_empty(),
            "offline from the start: said nothing"
        );
        // Coming online after starting offline is news.
        assert_eq!(
            t.read(Some(&on(Some("Casa"), None)), t0 + Duration::from_secs(11)),
            vec![NetChange::Online {
                wifi: Some("Casa".into())
            }]
        );
    }

    #[test]
    fn offline_is_said_only_after_three_seconds_and_back_once() {
        let t0 = Instant::now();
        let mut t = NetTracker::default();
        t.read(Some(&on(Some("Casa"), None)), t0);
        // Gone: not yet.
        assert!(t.read(Some(&OFF), t0 + Duration::from_secs(1)).is_empty());
        assert_eq!(t.due(), Some(t0 + Duration::from_secs(1) + OFFLINE_AFTER));
        assert!(t.read(Some(&OFF), t0 + Duration::from_secs(3)).is_empty());
        assert_eq!(t.read(Some(&OFF), t0 + Duration::from_secs(4)), vec![NetChange::Offline]);
        assert_eq!(t.due(), None);
        // Said once.
        assert!(t.read(Some(&OFF), t0 + Duration::from_secs(9)).is_empty());
        let back = t.read(Some(&on(Some("Casa"), None)), t0 + Duration::from_secs(12));
        assert_eq!(
            back,
            vec![NetChange::Online {
                wifi: Some("Casa".into())
            }]
        );
        assert!(t.read(Some(&on(Some("Casa"), None)), t0 + Duration::from_secs(13)).is_empty());
    }

    #[test]
    fn a_flap_says_nothing() {
        let t0 = Instant::now();
        let mut t = NetTracker::default();
        t.read(Some(&on(None, None)), t0);
        assert!(t.read(Some(&OFF), t0 + Duration::from_millis(500)).is_empty());
        assert!(t.read(Some(&on(None, None)), t0 + Duration::from_millis(2500)).is_empty());
        assert_eq!(t.due(), None);
        // Gone again: the three seconds start over.
        assert!(t.read(Some(&OFF), t0 + Duration::from_secs(5)).is_empty());
        assert!(t.read(Some(&OFF), t0 + Duration::from_secs(7)).is_empty());
        // A failed reading changes nothing.
        assert!(t.read(None, t0 + Duration::from_secs(9)).is_empty());
        assert_eq!(t.read(Some(&OFF), t0 + Duration::from_secs(8)), vec![NetChange::Offline]);
    }

    #[test]
    fn the_vpn_is_said_while_online_only() {
        let t0 = Instant::now();
        let mut t = NetTracker::default();
        t.read(Some(&on(Some("Casa"), None)), t0);
        assert_eq!(
            t.read(Some(&on(Some("Casa"), Some("Trabajo"))), t0),
            vec![NetChange::Vpn {
                on: true,
                name: Some("Trabajo".into())
            }]
        );
        assert!(t.read(Some(&on(Some("Casa"), Some("Trabajo"))), t0).is_empty());
        assert_eq!(
            t.read(Some(&on(Some("Casa"), None)), t0),
            vec![NetChange::Vpn {
                on: false,
                name: Some("Trabajo".into())
            }]
        );
        // The VPN comes up, then the internet goes (and the VPN with it), then
        // both come back: only the internet is news.
        t.read(Some(&on(Some("Casa"), Some("Trabajo"))), t0);
        t.read(Some(&OFF), t0 + Duration::from_secs(1));
        t.read(Some(&OFF), t0 + Duration::from_secs(5));
        let back = t.read(Some(&on(Some("Casa"), Some("Trabajo"))), t0 + Duration::from_secs(6));
        assert_eq!(
            back,
            vec![NetChange::Online {
                wifi: Some("Casa".into())
            }]
        );
        // A nameless VPN.
        assert_eq!(
            t.read(Some(&on(None, None)), t0 + Duration::from_secs(7)),
            vec![NetChange::Vpn {
                on: false,
                name: Some("Trabajo".into())
            }]
        );
        assert_eq!(
            t.read(Some(&on(None, Some(""))), t0 + Duration::from_secs(8)),
            vec![NetChange::Vpn { on: true, name: None }]
        );
    }

    #[test]
    fn vpn_adapters_are_told_apart() {
        // Windows' own VPN connections are dial-up adapters.
        assert!(is_vpn_adapter(IF_TYPE_PPP, "WAN Miniport (IKEv2)", "Trabajo"));
        assert!(is_vpn_adapter(IF_TYPE_PROP_VIRTUAL, "WireGuard Tunnel", "casa"));
        assert!(is_vpn_adapter(IF_TYPE_PROP_VIRTUAL, "Tailscale Tunnel", "Tailscale"));
        assert!(is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "TAP-Windows Adapter V9",
            "OpenVPN TAP-Windows6"
        ));
        assert!(is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "Cisco AnyConnect Secure Mobility Client Virtual Miniport Adapter for Windows x64",
            "Ethernet 3"
        ));
        assert!(is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "PANGP Virtual Ethernet Adapter Secure",
            "Ethernet 4"
        ));
        assert!(is_vpn_adapter(IF_TYPE_PROP_VIRTUAL, "NordLynx Tunnel", "NordLynx"));
        // Not VPNs: the network card, Wi-Fi, Windows' IPv6 tunnels, virtual machines.
        assert!(!is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "Realtek PCIe GbE Family Controller",
            "Ethernet"
        ));
        assert!(!is_vpn_adapter(71, "Intel(R) Wi-Fi 6 AX201 160MHz", "Wi-Fi"));
        assert!(!is_vpn_adapter(
            IF_TYPE_TUNNEL,
            "Microsoft Teredo Tunneling Adapter",
            "Teredo Tunneling Pseudo-Interface"
        ));
        assert!(!is_vpn_adapter(
            IF_TYPE_TUNNEL,
            "Microsoft IP-HTTPS Platform Adapter",
            "iphttpsinterface"
        ));
        assert!(!is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "Hyper-V Virtual Ethernet Adapter",
            "vEthernet (Default Switch)"
        ));
        assert!(!is_vpn_adapter(
            IF_TYPE_ETHERNET,
            "VirtualBox Host-Only Ethernet Adapter",
            "Ethernet 2"
        ));
        assert!(!is_vpn_adapter(
            24,
            "Software Loopback Interface 1",
            "Loopback Pseudo-Interface 1"
        ));
    }
}
