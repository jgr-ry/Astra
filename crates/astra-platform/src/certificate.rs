//! A self-signed certificate for the phone feature (LocalSend, ADR 0015):
//! LocalSend devices speak HTTPS with self-signed certificates and know each
//! other by the SHA-256 of the certificate. RSA-2048 with SHA-256, as
//! LocalSend makes its own; valid from 2020 to 2070 (it never needs renewing).
//!
//! The certificate is written by hand (`astra_core::x509`) and signed with the
//! system's crypto: CNG on Windows (a key with no name, so nothing is kept in
//! the user's key store and no provider is ever asked for a container — which
//! `CertCreateSelfSignCertificate` does, and on some PCs that asks for a smart
//! card), OpenSSL on Linux. The private key comes back as PKCS#8 for the app
//! to keep in the system's secret store.

/// A certificate (DER) and its private key (PKCS#8 DER).
pub struct SelfSigned {
    pub cert_der: Vec<u8>,
    pub key_pkcs8_der: Vec<u8>,
}

/// Makes a new certificate named `common_name`.
pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
    imp::self_signed(common_name)
}

/// The serial: the start of the public key's SHA-256 (unique per key, as
/// rcgen does; no random source needed).
#[cfg(any(windows, target_os = "linux"))]
fn serial(modulus: &[u8]) -> [u8; 16] {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(modulus);
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

#[cfg(windows)]
mod imp {
    use super::SelfSigned;
    use sha2::Digest;
    use windows::Win32::Security::Cryptography::{
        NCryptCreatePersistedKey, NCryptExportKey, NCryptFinalizeKey, NCryptFreeObject, NCryptOpenStorageProvider,
        NCryptSetProperty, NCryptSignHash, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_RSAPUBLIC_BLOB, BCRYPT_RSA_ALGORITHM,
        BCRYPT_SHA256_ALGORITHM, CERT_KEY_SPEC, MS_KEY_STORAGE_PROVIDER, NCRYPT_ALLOW_EXPORT_FLAG,
        NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG, NCRYPT_EXPORT_POLICY_PROPERTY, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
        NCRYPT_LENGTH_PROPERTY, NCRYPT_PAD_PKCS1_FLAG, NCRYPT_PKCS8_PRIVATE_KEY_BLOB, NCRYPT_PROV_HANDLE, NCRYPT_SILENT_FLAG,
    };

    /// Frees a CNG handle when it goes out of scope.
    struct Handle(usize);
    impl Drop for Handle {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: a handle CNG gave us, freed once.
                let _ = unsafe { NCryptFreeObject(NCRYPT_HANDLE(self.0)) };
            }
        }
    }

    fn err(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
        move |e| format!("{what}: {}", e.message())
    }

    /// Exports a blob of the key (asking its size first).
    fn export(key: NCRYPT_KEY_HANDLE, kind: windows::core::PCWSTR, what: &str) -> Result<Vec<u8>, String> {
        let mut len = 0u32;
        // SAFETY: the size query, then a buffer of that size.
        unsafe {
            NCryptExportKey(key, None, kind, None, None, &mut len, NCRYPT_SILENT_FLAG).map_err(err(what))?;
            let mut out = vec![0u8; len as usize];
            NCryptExportKey(key, None, kind, None, Some(&mut out), &mut len, NCRYPT_SILENT_FLAG).map_err(err(what))?;
            out.truncate(len as usize);
            Ok(out)
        }
    }

    pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
        // SAFETY: plain CNG calls; every buffer outlives the call that reads
        // it and every handle is freed by its guard.
        unsafe {
            let mut prov = NCRYPT_PROV_HANDLE::default();
            NCryptOpenStorageProvider(&mut prov, MS_KEY_STORAGE_PROVIDER, 0).map_err(err("provider"))?;
            let _prov = Handle(prov.0);

            // No name: an ephemeral key, never written to the user's key store.
            let mut key = NCRYPT_KEY_HANDLE::default();
            NCryptCreatePersistedKey(prov, &mut key, BCRYPT_RSA_ALGORITHM, None, CERT_KEY_SPEC(0), NCRYPT_FLAGS(0))
                .map_err(err("key"))?;
            let _key = Handle(key.0);
            let handle = NCRYPT_HANDLE(key.0);
            NCryptSetProperty(handle, NCRYPT_LENGTH_PROPERTY, &2048u32.to_le_bytes(), NCRYPT_FLAGS(0)).map_err(err("length"))?;
            let policy = NCRYPT_ALLOW_EXPORT_FLAG | NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG;
            NCryptSetProperty(handle, NCRYPT_EXPORT_POLICY_PROPERTY, &policy.to_le_bytes(), NCRYPT_FLAGS(0))
                .map_err(err("policy"))?;
            NCryptFinalizeKey(key, NCRYPT_SILENT_FLAG).map_err(err("finalize"))?;

            // The public key: BCRYPT_RSAKEY_BLOB (six u32), the exponent, the modulus.
            let public = export(key, BCRYPT_RSAPUBLIC_BLOB, "public key")?;
            let field = |i: usize| {
                public
                    .get(i * 4..i * 4 + 4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            };
            let (exp_len, mod_len) = (field(2).ok_or("public key")?, field(3).ok_or("public key")?);
            let exponent = public.get(24..24 + exp_len).ok_or("public key")?;
            let modulus = public.get(24 + exp_len..24 + exp_len + mod_len).ok_or("public key")?;

            let tbs = astra_core::x509::to_be_signed(&super::serial(modulus), common_name, modulus, exponent);
            let hash = sha2::Sha256::digest(&tbs);
            let padding = BCRYPT_PKCS1_PADDING_INFO {
                pszAlgId: BCRYPT_SHA256_ALGORITHM,
            };
            let info = Some(&padding as *const BCRYPT_PKCS1_PADDING_INFO as *const core::ffi::c_void);
            let flags = NCRYPT_PAD_PKCS1_FLAG | NCRYPT_SILENT_FLAG;
            let mut len = 0u32;
            NCryptSignHash(key, info, &hash, None, &mut len, flags).map_err(err("sign"))?;
            let mut signature = vec![0u8; len as usize];
            NCryptSignHash(key, info, &hash, Some(&mut signature), &mut len, flags).map_err(err("sign"))?;
            signature.truncate(len as usize);

            Ok(SelfSigned {
                cert_der: astra_core::x509::certificate(&tbs, &signature),
                key_pkcs8_der: export(key, NCRYPT_PKCS8_PRIVATE_KEY_BLOB, "export")?,
            })
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::SelfSigned;
    use openssl::hash::MessageDigest;
    use openssl::pkey::PKey;
    use openssl::rsa::Rsa;
    use openssl::sign::Signer;

    pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
        let e = |what: &'static str| move |err: openssl::error::ErrorStack| format!("{what}: {err}");
        let rsa = Rsa::generate(2048).map_err(e("key"))?;
        let (modulus, exponent) = (rsa.n().to_vec(), rsa.e().to_vec());
        let key = PKey::from_rsa(rsa).map_err(e("key"))?;
        let tbs = astra_core::x509::to_be_signed(&super::serial(&modulus), common_name, &modulus, &exponent);
        let mut signer = Signer::new(MessageDigest::sha256(), &key).map_err(e("sign"))?;
        signer.update(&tbs).map_err(e("sign"))?;
        let signature = signer.sign_to_vec().map_err(e("sign"))?;
        Ok(SelfSigned {
            cert_der: astra_core::x509::certificate(&tbs, &signature),
            key_pkcs8_der: key.private_key_to_pkcs8().map_err(e("encode"))?,
        })
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::SelfSigned;

    pub fn self_signed(_common_name: &str) -> Result<SelfSigned, String> {
        Err("unsupported".into())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn a_certificate_and_its_key_are_made() {
        let c = super::self_signed("ASTRA").unwrap();
        let x = openssl::x509::X509::from_der(&c.cert_der).unwrap();
        let key = openssl::pkey::PKey::private_key_from_pkcs8(&c.key_pkcs8_der).unwrap();
        assert!(x.verify(&key).unwrap(), "self-signed with its own key");
        assert!(x.public_key().unwrap().public_eq(&key));
        assert_eq!(key.bits(), 2048);
        assert_eq!(x.version(), 2, "v3");
        let cn = x.subject_name().entries_by_nid(openssl::nid::Nid::COMMONNAME).next().unwrap();
        assert_eq!(cn.data().as_slice(), b"ASTRA");
        let now = openssl::asn1::Asn1Time::days_from_now(0).unwrap();
        assert!(x.not_before() < now && x.not_after() > now, "valid now");
        assert_eq!(
            x.signature_algorithm().object().nid(),
            openssl::nid::Nid::SHA256WITHRSAENCRYPTION
        );
    }
}
