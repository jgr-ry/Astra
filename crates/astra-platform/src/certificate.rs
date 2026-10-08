//! A self-signed certificate for the phone feature (LocalSend, ADR 0015):
//! LocalSend devices speak HTTPS with self-signed certificates and know each
//! other by the SHA-256 of the certificate. RSA-2048 with SHA-256, as
//! LocalSend makes its own; valid from 2020 to 2070 (it never needs renewing).
//!
//! Windows makes it with CNG and CryptoAPI (`NCryptCreatePersistedKey` without
//! a name, so nothing is kept in the user's key store, then
//! `CertCreateSelfSignCertificate`); Linux with OpenSSL. The private key comes
//! back as PKCS#8 for the app to keep in the system's secret store.

/// A certificate (DER) and its private key (PKCS#8 DER).
pub struct SelfSigned {
    pub cert_der: Vec<u8>,
    pub key_pkcs8_der: Vec<u8>,
}

/// Makes a new certificate named `common_name`.
pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
    imp::self_signed(common_name)
}

#[cfg(windows)]
mod imp {
    use super::SelfSigned;
    use windows::core::{HSTRING, PSTR};
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::Security::Cryptography::{
        szOID_RSA_SHA256RSA, CertCreateSelfSignCertificate, CertFreeCertificateContext, CertStrToNameW, NCryptCreatePersistedKey,
        NCryptExportKey, NCryptFinalizeKey, NCryptFreeObject, NCryptOpenStorageProvider, NCryptSetProperty, BCRYPT_RSA_ALGORITHM,
        CERT_CREATE_SELFSIGN_FLAGS, CERT_KEY_SPEC, CERT_X500_NAME_STR, CRYPT_ALGORITHM_IDENTIFIER, CRYPT_INTEGER_BLOB,
        HCRYPTPROV_OR_NCRYPT_KEY_HANDLE, MS_KEY_STORAGE_PROVIDER, NCRYPT_ALLOW_EXPORT_FLAG, NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG,
        NCRYPT_EXPORT_POLICY_PROPERTY, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE, NCRYPT_LENGTH_PROPERTY,
        NCRYPT_PKCS8_PRIVATE_KEY_BLOB, NCRYPT_PROV_HANDLE, NCRYPT_SILENT_FLAG, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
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

    fn day(year: u16) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: year,
            wMonth: 1,
            wDay: 1,
            ..Default::default()
        }
    }

    pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
        // SAFETY: plain CNG / CryptoAPI calls; every buffer outlives the call
        // that reads it and every handle is freed by its guard.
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

            // The subject (and issuer): "CN=<name>".
            let x500 = HSTRING::from(format!("CN=\"{}\"", common_name.replace('"', "")));
            let encoding = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
            let mut len = 0u32;
            CertStrToNameW(encoding, &x500, CERT_X500_NAME_STR, None, None, &mut len, None).map_err(err("name"))?;
            let mut name = vec![0u8; len as usize];
            CertStrToNameW(
                encoding,
                &x500,
                CERT_X500_NAME_STR,
                None,
                Some(name.as_mut_ptr()),
                &mut len,
                None,
            )
            .map_err(err("name"))?;
            name.truncate(len as usize);
            let subject = CRYPT_INTEGER_BLOB {
                cbData: len,
                pbData: name.as_mut_ptr(),
            };

            let algorithm = CRYPT_ALGORITHM_IDENTIFIER {
                pszObjId: PSTR(szOID_RSA_SHA256RSA.0 as *mut u8),
                Parameters: CRYPT_INTEGER_BLOB::default(),
            };
            let (start, end) = (day(2020), day(2070));
            let cert = CertCreateSelfSignCertificate(
                Some(HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(key.0)),
                &subject,
                CERT_CREATE_SELFSIGN_FLAGS(0),
                None,
                Some(&algorithm),
                Some(&start),
                Some(&end),
                None,
            );
            if cert.is_null() {
                return Err(format!("certificate: {}", windows::core::Error::from_thread().message()));
            }
            let c = &*cert;
            let cert_der = std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize).to_vec();
            let _ = CertFreeCertificateContext(Some(cert));

            let mut len = 0u32;
            NCryptExportKey(
                key,
                None,
                NCRYPT_PKCS8_PRIVATE_KEY_BLOB,
                None,
                None,
                &mut len,
                NCRYPT_SILENT_FLAG,
            )
            .map_err(err("export"))?;
            let mut pkcs8 = vec![0u8; len as usize];
            NCryptExportKey(
                key,
                None,
                NCRYPT_PKCS8_PRIVATE_KEY_BLOB,
                None,
                Some(&mut pkcs8),
                &mut len,
                NCRYPT_SILENT_FLAG,
            )
            .map_err(err("export"))?;
            pkcs8.truncate(len as usize);
            Ok(SelfSigned {
                cert_der,
                key_pkcs8_der: pkcs8,
            })
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::SelfSigned;
    use openssl::asn1::Asn1Time;
    use openssl::bn::{BigNum, MsbOption};
    use openssl::hash::MessageDigest;
    use openssl::nid::Nid;
    use openssl::pkey::PKey;
    use openssl::rsa::Rsa;
    use openssl::x509::{X509Builder, X509NameBuilder};

    pub fn self_signed(common_name: &str) -> Result<SelfSigned, String> {
        let e = |what: &'static str| move |err: openssl::error::ErrorStack| format!("{what}: {err}");
        let key = PKey::from_rsa(Rsa::generate(2048).map_err(e("key"))?).map_err(e("key"))?;
        let mut name = X509NameBuilder::new().map_err(e("name"))?;
        name.append_entry_by_nid(Nid::COMMONNAME, common_name).map_err(e("name"))?;
        let name = name.build();
        let mut serial = BigNum::new().map_err(e("serial"))?;
        serial.rand(127, MsbOption::MAYBE_ZERO, false).map_err(e("serial"))?;
        let mut b = X509Builder::new().map_err(e("certificate"))?;
        b.set_version(2).map_err(e("certificate"))?;
        let serial = serial.to_asn1_integer().map_err(e("serial"))?;
        b.set_serial_number(&serial).map_err(e("certificate"))?;
        b.set_subject_name(&name).map_err(e("certificate"))?;
        b.set_issuer_name(&name).map_err(e("certificate"))?;
        b.set_pubkey(&key).map_err(e("certificate"))?;
        // 2020-01-01 and 2070-01-01.
        let (from, until) = (
            Asn1Time::from_unix(1_577_836_800).map_err(e("time"))?,
            Asn1Time::from_unix(3_155_760_000).map_err(e("time"))?,
        );
        b.set_not_before(&from).map_err(e("time"))?;
        b.set_not_after(&until).map_err(e("time"))?;
        b.sign(&key, MessageDigest::sha256()).map_err(e("sign"))?;
        let cert = b.build();
        Ok(SelfSigned {
            cert_der: cert.to_der().map_err(e("encode"))?,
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
    }
}
