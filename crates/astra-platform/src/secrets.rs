//! Secrets (API keys, tokens) — never in a file, never in the UI. Windows:
//! Credential Manager, generic credentials under `ASTRA/<name>`, per user, kept
//! on this machine. Linux: the Secret Service. The app decides which names
//! exist; this layer only stores.

/// Longest secret Credential Manager accepts for a generic credential.
pub const MAX_SECRET_BYTES: usize = 2560;

pub use imp::{delete_all, delete_secret, read_secret, write_secret};

#[cfg(windows)]
fn target(name: &str) -> String {
    format!("ASTRA/{name}")
}

#[cfg(windows)]
mod imp {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    use super::{target, MAX_SECRET_BYTES};

    pub fn read_secret(name: &str) -> Option<String> {
        let target = HSTRING::from(target(name));
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates `cred`; we copy the blob out and free it.
        unsafe {
            CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
            let c = &*cred;
            // An empty credential has no blob (a null pointer): not a slice.
            let bytes = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            CredFree(cred as *const _);
            String::from_utf8(bytes).ok().filter(|s| !s.is_empty())
        }
    }

    pub fn write_secret(name: &str, value: &str) -> Result<(), String> {
        if value.len() > MAX_SECRET_BYTES {
            return Err("too long".into());
        }
        let mut target: Vec<u16> = target(name).encode_utf16().chain(std::iter::once(0)).collect();
        let mut user: Vec<u16> = "ASTRA".encode_utf16().chain(std::iter::once(0)).collect();
        let mut blob = value.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: every pointer in `cred` points into a buffer that outlives the call.
        let result = unsafe { CredWriteW(&cred, 0) }.map_err(|e| e.message());
        // Do not leave the secret lying around in our memory longer than needed.
        blob.iter_mut().for_each(|b| *b = 0);
        result
    }

    pub fn delete_secret(name: &str) -> Result<(), String> {
        let target = HSTRING::from(target(name));
        // SAFETY: plain call with a valid string.
        match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            // Already gone is what we wanted.
            Err(_) if read_secret(name).is_none() => Ok(()),
            Err(e) => Err(e.message()),
        }
    }

    /// Every ASTRA secret (`ASTRA/*` generic credentials), for the uninstaller's
    /// "delete the application data". Returns how many went.
    pub fn delete_all() -> usize {
        let filter = HSTRING::from("ASTRA/*");
        let mut count = 0u32;
        let mut list: *mut *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredEnumerateW allocates `list` (count entries); the names
        // are copied out before it is freed, then each one is deleted.
        let targets: Vec<HSTRING> = unsafe {
            if CredEnumerateW(&filter, None, &mut count, &mut list).is_err() || list.is_null() {
                return 0;
            }
            let found = std::slice::from_raw_parts(list, count as usize)
                .iter()
                .filter_map(|c| c.as_ref())
                .filter(|c| c.Type == CRED_TYPE_GENERIC && !c.TargetName.is_null())
                .filter_map(|c| c.TargetName.to_string().ok())
                .filter(|t| t.starts_with("ASTRA/"))
                .map(|t| HSTRING::from(t.as_str()))
                .collect();
            CredFree(list as *const _);
            found
        };
        targets
            .iter()
            // SAFETY: plain call with a valid string.
            .filter(|t| unsafe { CredDeleteW(*t, CRED_TYPE_GENERIC, None) }.is_ok())
            .count()
    }
}

/// Linux: the Secret Service (GNOME Keyring, KWallet…) over D-Bus, with the
/// session encrypted. Service "ASTRA", one entry per name.
#[cfg(target_os = "linux")]
mod imp {
    use super::MAX_SECRET_BYTES;

    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("ASTRA", name).map_err(|e| e.to_string())
    }

    pub fn read_secret(name: &str) -> Option<String> {
        match entry(name).ok()?.get_password() {
            Ok(s) => Some(s).filter(|s| !s.is_empty()),
            Err(keyring::Error::NoEntry) => None,
            Err(err) => {
                tracing::warn!(target: "secrets", %err, "keyring unavailable");
                None
            }
        }
    }

    pub fn write_secret(name: &str, value: &str) -> Result<(), String> {
        if value.len() > MAX_SECRET_BYTES {
            return Err("too long".into());
        }
        entry(name)?.set_password(value).map_err(|e| e.to_string())
    }

    pub fn delete_secret(name: &str) -> Result<(), String> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }

    /// Only the Windows uninstaller asks for this; Linux packages leave the
    /// user's keyring alone.
    pub fn delete_all() -> usize {
        0
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn read_secret(_name: &str) -> Option<String> {
        let _ = super::target;
        None
    }
    pub fn write_secret(_name: &str, _value: &str) -> Result<(), String> {
        Err("unsupported".into())
    }
    pub fn delete_secret(_name: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn delete_all() -> usize {
        0
    }
}
