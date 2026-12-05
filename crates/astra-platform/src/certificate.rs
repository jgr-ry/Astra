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

/// The island on the phone's authority (`astra_core::x509::AUTHORITY_NAME`),
/// valid from `now` (Unix seconds) for ten years: the iPhone trusts it once.
pub fn authority(now: i64) -> Result<SelfSigned, String> {
    use astra_core::x509;
    let key = imp::new_key()?;
    let id = x509::key_id(&key.modulus);
    let tbs = x509::to_be_signed_with(&x509::Spec {
        serial: &serial(&key.modulus),
        issuer: x509::AUTHORITY_NAME,
        subject: x509::AUTHORITY_NAME,
        // A day back: a phone whose clock runs a little behind still takes it.
        not_before: now - 86_400,
        not_after: now + x509::AUTHORITY_DAYS * 86_400,
        modulus: &key.modulus,
        exponent: &key.exponent,
        extensions: vec![x509::ext_authority(), x509::ext_key_usage(true), x509::ext_key_id(&id)],
    });
    let signature = imp::sign(&key.pkcs8, &tbs)?;
    Ok(SelfSigned {
        cert_der: x509::certificate(&tbs, &signature),
        key_pkcs8_der: key.pkcs8,
    })
}

/// A server certificate for `ips`, signed by the authority (its certificate,
/// for its key id, and its PKCS#8 key), valid from `now` for 397 days.
pub fn server_for(authority_cert: &[u8], authority_key: &[u8], ips: &[std::net::IpAddr], now: i64) -> Result<SelfSigned, String> {
    use astra_core::x509;
    let issuer_id = x509::key_id_in(authority_cert).ok_or("authority")?;
    let key = imp::new_key()?;
    let tbs = x509::to_be_signed_with(&x509::Spec {
        serial: &serial(&key.modulus),
        issuer: x509::AUTHORITY_NAME,
        subject: x509::SERVER_NAME,
        not_before: now - 86_400,
        not_after: now + x509::SERVER_DAYS * 86_400,
        modulus: &key.modulus,
        exponent: &key.exponent,
        extensions: vec![
            x509::ext_key_usage(false),
            x509::ext_server_auth(),
            x509::ext_addresses(ips, "astra.local"),
            x509::ext_key_id(&x509::key_id(&key.modulus)),
            x509::ext_authority_key_id(&issuer_id),
        ],
    });
    let signature = imp::sign(authority_key, &tbs)?;
    Ok(SelfSigned {
        cert_der: x509::certificate(&tbs, &signature),
        key_pkcs8_der: key.pkcs8,
    })
}

/// A new RSA-2048 key: its public parts and its PKCS#8.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
struct NewKey {
    modulus: Vec<u8>,
    exponent: Vec<u8>,
    pkcs8: Vec<u8>,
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

    /// A new key (CNG, no name: never kept in the user's key store).
    pub(super) fn new_key() -> Result<super::NewKey, String> {
        // SAFETY: as in `self_signed`.
        unsafe {
            let mut prov = NCRYPT_PROV_HANDLE::default();
            NCryptOpenStorageProvider(&mut prov, MS_KEY_STORAGE_PROVIDER, 0).map_err(err("provider"))?;
            let _prov = Handle(prov.0);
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
            let public = export(key, BCRYPT_RSAPUBLIC_BLOB, "public key")?;
            let field = |i: usize| {
                public
                    .get(i * 4..i * 4 + 4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            };
            let (exp_len, mod_len) = (field(2).ok_or("public key")?, field(3).ok_or("public key")?);
            let exponent = public.get(24..24 + exp_len).ok_or("public key")?.to_vec();
            let modulus = public.get(24 + exp_len..24 + exp_len + mod_len).ok_or("public key")?.to_vec();
            Ok(super::NewKey {
                modulus,
                exponent,
                pkcs8: export(key, NCRYPT_PKCS8_PRIVATE_KEY_BLOB, "export")?,
            })
        }
    }

    /// Signs `data` (RSA PKCS#1 v1.5 over its SHA-256) with a PKCS#8 key,
    /// imported for the moment with no name (never kept in the key store).
    pub(super) fn sign(pkcs8: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
        use windows::Win32::Security::Cryptography::NCryptImportKey;
        // SAFETY: as in `self_signed`; the blob outlives the import.
        unsafe {
            let mut prov = NCRYPT_PROV_HANDLE::default();
            NCryptOpenStorageProvider(&mut prov, MS_KEY_STORAGE_PROVIDER, 0).map_err(err("provider"))?;
            let _prov = Handle(prov.0);
            let mut key = NCRYPT_KEY_HANDLE::default();
            NCryptImportKey(
                prov,
                None,
                NCRYPT_PKCS8_PRIVATE_KEY_BLOB,
                None,
                &mut key,
                pkcs8,
                NCRYPT_SILENT_FLAG,
            )
            .map_err(err("import"))?;
            let _key = Handle(key.0);
            let hash = sha2::Sha256::digest(data);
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
            Ok(signature)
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

    fn e(what: &'static str) -> impl Fn(openssl::error::ErrorStack) -> String {
        move |err| format!("{what}: {err}")
    }

    pub(super) fn new_key() -> Result<super::NewKey, String> {
        let rsa = Rsa::generate(2048).map_err(e("key"))?;
        let (modulus, exponent) = (rsa.n().to_vec(), rsa.e().to_vec());
        let key = PKey::from_rsa(rsa).map_err(e("key"))?;
        Ok(super::NewKey {
            modulus,
            exponent,
            pkcs8: key.private_key_to_pkcs8().map_err(e("encode"))?,
        })
    }

    pub(super) fn sign(pkcs8: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
        let key = PKey::private_key_from_pkcs8(pkcs8).map_err(e("import"))?;
        let mut signer = Signer::new(MessageDigest::sha256(), &key).map_err(e("sign"))?;
        signer.update(data).map_err(e("sign"))?;
        signer.sign_to_vec().map_err(e("sign"))
    }

    pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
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
    pub(super) fn new_key() -> Result<super::NewKey, String> {
        Err("unsupported".into())
    }
    pub(super) fn sign(_pkcs8: &[u8], _data: &[u8]) -> Result<Vec<u8>, String> {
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

    #[test]
    fn the_phone_trusts_the_server_through_the_authority() {
        use openssl::stack::Stack;
        use openssl::x509::store::X509StoreBuilder;
        use openssl::x509::verify::X509CheckFlags;
        use openssl::x509::{X509StoreContext, X509VerifyResult, X509};
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let ca = super::authority(now).unwrap();
        let ip: std::net::IpAddr = "192.168.1.20".parse().unwrap();
        let leaf = super::server_for(&ca.cert_der, &ca.key_pkcs8_der, &[ip], now).unwrap();
        let ca_x = X509::from_der(&ca.cert_der).unwrap();
        let leaf_x = X509::from_der(&leaf.cert_der).unwrap();
        // The server's key is its own, and the authority signed it.
        let leaf_key = openssl::pkey::PKey::private_key_from_pkcs8(&leaf.key_pkcs8_der).unwrap();
        assert!(leaf_x.public_key().unwrap().public_eq(&leaf_key));
        assert!(leaf_x.verify(&ca_x.public_key().unwrap()).unwrap());
        // A full check, as a TLS client does: chain, purpose, the address.
        let mut store = X509StoreBuilder::new().unwrap();
        store.add_cert(ca_x.clone()).unwrap();
        let mut params = openssl::x509::verify::X509VerifyParam::new().unwrap();
        params.set_ip(ip).unwrap();
        params.set_purpose(openssl::x509::X509PurposeId::SSL_SERVER).unwrap();
        params.set_hostflags(X509CheckFlags::NO_PARTIAL_WILDCARDS);
        store.set_param(&params).unwrap();
        let store = store.build();
        let mut ctx = X509StoreContext::new().unwrap();
        let ok = ctx
            .init(&store, &leaf_x, &Stack::new().unwrap(), |c| {
                c.verify_cert()?;
                Ok(c.error())
            })
            .unwrap();
        assert_eq!(ok, X509VerifyResult::OK);
        // Another address is not this certificate's.
        let mut store = X509StoreBuilder::new().unwrap();
        store.add_cert(ca_x).unwrap();
        let mut params = openssl::x509::verify::X509VerifyParam::new().unwrap();
        params.set_ip("192.168.1.99".parse().unwrap()).unwrap();
        store.set_param(&params).unwrap();
        let store = store.build();
        let mut ctx = X509StoreContext::new().unwrap();
        let wrong = ctx
            .init(&store, &leaf_x, &Stack::new().unwrap(), |c| c.verify_cert())
            .unwrap();
        assert!(!wrong);
        // What iOS asks of a server certificate: at most 825 days.
        let days = leaf_x.not_before().diff(leaf_x.not_after()).unwrap().days;
        assert!(days <= 825, "{days} days");
    }
}
