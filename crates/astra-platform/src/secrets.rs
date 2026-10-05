//! Secrets (API keys, tokens) in Windows Credential Manager — never in a file,
//! never in the UI. Generic credentials under `ASTRA/<name>`, per user, kept on
//! this machine. The app decides which names exist; this layer only stores.

/// Longest secret Credential Manager accepts for a generic credential.
pub const MAX_SECRET_BYTES: usize = 2560;

pub use imp::{delete_secret, read_secret, write_secret};

fn target(name: &str) -> String {
    format!("ASTRA/{name}")
}

#[cfg(windows)]
mod imp {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    use super::{target, MAX_SECRET_BYTES};

    pub fn read_secret(name: &str) -> Option<String> {
        let target = HSTRING::from(target(name));
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW allocates `cred`; we copy the blob out and free it.
        unsafe {
            CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
            let c = &*cred;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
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
}

#[cfg(not(windows))]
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
}
