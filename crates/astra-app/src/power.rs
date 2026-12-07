//! Battery saver: on a laptop, ASTRA does less while battery matters.
//!
//! Only portable PCs have it (`astra_platform::power::device_kind`); on a
//! desktop the setting is hidden and never applies. While saving: no spring
//! bounce (fewer frames), no looping animations, integrations polled four
//! times less often, the System view sampled every 3 s instead of every second.
//! Driven by Windows' power notifications, never polled.

use std::sync::atomic::{AtomicBool, Ordering};

use astra_core::config::BatterySaver;
use astra_core::Source;
use astra_platform::power::{DeviceKind, PowerState};
use serde::Serialize;
use serde_json::json;
use tauri::AppHandle;

use crate::AppCore;

/// "Auto" also saves below this level on battery.
const LOW_BATTERY: u8 = 20;

static SAVING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    pub kind: DeviceKind,
    pub power: PowerState,
    /// ASTRA is saving battery right now.
    pub saving: bool,
}

/// Whether ASTRA is saving battery now (cheap: read by pollers).
pub fn saving() -> bool {
    SAVING.load(Ordering::Relaxed)
}

fn decide(kind: DeviceKind, mode: BatterySaver, p: PowerState) -> bool {
    if kind != DeviceKind::Portable {
        return false;
    }
    match mode {
        BatterySaver::Off => false,
        BatterySaver::OnBattery => p.on_battery,
        BatterySaver::Auto => p.saver || (p.on_battery && p.battery.is_some_and(|b| b <= LOW_BATTERY)),
    }
}

pub fn status(core: &AppCore) -> DeviceStatus {
    let kind = astra_platform::power::device_kind();
    let power = astra_platform::power::power_state();
    let mode = core.general.lock().battery_saver;
    DeviceStatus {
        kind,
        power,
        saving: decide(kind, mode, power),
    }
}

/// Re-decides after a power change or a settings change; tells everyone when
/// it flips.
pub fn update(app: &AppHandle, core: &AppCore) {
    let st = status(core);
    // «Avisos del PC en el iPhone»: the battery that just went low.
    crate::push::power_changed(core, st.power);
    let now = st.saving;
    let was = SAVING.swap(now, Ordering::Relaxed);
    if now != was {
        tracing::info!(target: "windows", saving = now, "battery saver");
        core.bus.publish("power.saver", Source::Core, json!({ "saving": now }));
    }
    // Battery level and plug state show in Settings: always redraw.
    crate::settings::broadcast(app, core);
}

/// First decision at start.
pub fn init(core: &AppCore) {
    SAVING.store(status(core).saving, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(battery: Option<u8>, on_battery: bool, saver: bool) -> PowerState {
        PowerState {
            battery,
            on_battery,
            charging: false,
            saver,
        }
    }

    #[test]
    fn a_desktop_never_saves() {
        for mode in [BatterySaver::Auto, BatterySaver::OnBattery] {
            assert!(!decide(DeviceKind::Desktop, mode, p(Some(5), true, true)));
        }
    }

    #[test]
    fn auto_follows_windows_and_low_battery() {
        let auto = |s| decide(DeviceKind::Portable, BatterySaver::Auto, s);
        assert!(auto(p(Some(80), false, true)), "Windows energy saver on");
        assert!(auto(p(Some(20), true, false)), "low on battery");
        assert!(!auto(p(Some(21), true, false)));
        assert!(!auto(p(Some(10), false, false)), "plugged in");
    }

    #[test]
    fn on_battery_and_off() {
        assert!(decide(
            DeviceKind::Portable,
            BatterySaver::OnBattery,
            p(Some(90), true, false)
        ));
        assert!(!decide(
            DeviceKind::Portable,
            BatterySaver::OnBattery,
            p(Some(90), false, false)
        ));
        assert!(!decide(DeviceKind::Portable, BatterySaver::Off, p(Some(5), true, true)));
    }
}
