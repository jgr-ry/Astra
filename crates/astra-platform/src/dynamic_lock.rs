//! Windows' Dynamic Lock ("Bloqueo dinámico"): Windows locks the PC a little
//! after the phone paired with it over Bluetooth goes out of range. This
//! module only reads and switches Windows' own setting. ASTRA's own
//! «Bloquear al alejarte» (`phone_presence`, astra-core `proximity`) does
//! the locking itself and does not depend on it; Settings shows whether
//! Windows' is on too (harmless: either locks).
//!
//! The setting is the per-user DWORD `EnableGoodbye` under
//! `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon` (1 on, 0
//! off) — the value Settings › Accounts › Sign-in options › Dynamic lock
//! writes. An administrator can force it with the policy "Configure dynamic
//! lock factors" (Windows Hello for Business), kept under
//! `HKLM\SOFTWARE\Policies\Microsoft\PassportForWork\DynamicLock`
//! (`DynamicLock`, 0 = off and greyed out); then ASTRA leaves it alone.
//!
//! Windows may only take the change into account at the next sign-in; its
//! own page (`ms-settings:signinoptions-dynamiclock`) applies it at once.
//!
//! Why neither works with an unpaired iPhone or an Apple Watch: an iPhone's
//! Bluetooth LE advertisements ("Nearby Info") carry no stable identifier —
//! the address rotates every few minutes and the rest is encrypted or
//! changes — so ASTRA cannot tell the user's iPhone from another one. A Watch pairs
//! only with its iPhone, never with a PC. Unlocking with the Watch would
//! need a credential provider in the sign-in screen: not done, on purpose.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicLock {
    /// This system has it (Windows 10 1703 and later).
    pub supported: bool,
    pub enabled: bool,
    /// An administrator's policy decides: ASTRA cannot change it.
    pub managed: bool,
}

/// How Dynamic Lock stands now.
pub fn status() -> DynamicLock {
    imp::status()
}

/// Turns Dynamic Lock on or off (Windows' own setting). Fails where a policy
/// decides, or off Windows.
pub fn set(on: bool) -> Result<(), String> {
    imp::set(on)
}

#[cfg(windows)]
mod imp {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_DWORD,
    };

    use super::DynamicLock;

    const KEY: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
    const VALUE: &str = "EnableGoodbye";
    const POLICY: &str = r"SOFTWARE\Policies\Microsoft\PassportForWork\DynamicLock";
    const POLICY_VALUE: &str = "DynamicLock";

    fn dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
        let (k, v) = (HSTRING::from(key), HSTRING::from(value));
        let mut data = 0u32;
        let mut size = 4u32;
        // SAFETY: a DWORD into a 4-byte buffer we own, its size passed.
        let r = unsafe {
            RegGetValueW(
                root,
                &k,
                &v,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut data as *mut u32).cast()),
                Some(&mut size),
            )
        };
        (r == ERROR_SUCCESS).then_some(data)
    }

    pub fn status() -> DynamicLock {
        let policy = dword(HKEY_LOCAL_MACHINE, POLICY, POLICY_VALUE);
        let enabled = match policy {
            Some(0) => false,
            _ => dword(HKEY_CURRENT_USER, KEY, VALUE) == Some(1),
        };
        DynamicLock {
            supported: true,
            enabled,
            managed: policy.is_some(),
        }
    }

    pub fn set(on: bool) -> Result<(), String> {
        if dword(HKEY_LOCAL_MACHINE, POLICY, POLICY_VALUE).is_some() {
            return Err("managed".into());
        }
        let (k, v) = (HSTRING::from(KEY), HSTRING::from(VALUE));
        let data: u32 = on.into();
        // SAFETY: a DWORD from a local we own, its size passed.
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &k, &v, REG_DWORD.0, Some((&data as *const u32).cast()), 4) };
        if r == ERROR_SUCCESS {
            tracing::info!(target: "core", on, "Windows Dynamic Lock switched");
            Ok(())
        } else {
            Err("system".into())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::DynamicLock;

    pub fn status() -> DynamicLock {
        DynamicLock {
            supported: false,
            enabled: false,
            managed: false,
        }
    }

    pub fn set(_on: bool) -> Result<(), String> {
        Err("unsupported".into())
    }
}
