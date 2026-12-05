//! Certificates written by hand (DER). The phone's (LocalSend): the smallest
//! X.509 v3 certificate LocalSend accepts — RSA key, SHA-256 signature, one
//! common name, valid 2020–2070, no extensions. And the island on the phone's
//! (`remote`, HTTPS): an authority the iPhone trusts once, and a server
//! certificate for the PC's home-network addresses with what iOS asks of one
//! (subjectAltName with the addresses, serverAuth, at most 825 days). The
//! platform signs them with its own crypto; nothing here holds or uses a
//! private key.

fn len(n: usize) -> Vec<u8> {
    if n < 0x80 {
        return vec![n as u8];
    }
    let bytes: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|&b| b == 0).collect();
    let mut out = vec![0x80 | bytes.len() as u8];
    out.extend(bytes);
    out
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(len(content.len()));
    out.extend_from_slice(content);
    out
}

fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}

/// A non-negative INTEGER from big-endian bytes.
fn integer(be: &[u8]) -> Vec<u8> {
    let trimmed: Vec<u8> = be.iter().copied().skip_while(|&b| b == 0).collect();
    let mut v = if trimmed.is_empty() { vec![0] } else { trimmed };
    if v[0] & 0x80 != 0 {
        v.insert(0, 0);
    }
    tlv(0x02, &v)
}

const NULL: [u8; 2] = [0x05, 0x00];
/// sha256WithRSAEncryption (1.2.840.113549.1.1.11)
const SHA256_RSA: [u8; 11] = [0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x0B];
/// rsaEncryption (1.2.840.113549.1.1.1)
const RSA: [u8; 11] = [0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x01];
/// commonName (2.5.4.3)
const CN: [u8; 5] = [0x06, 0x03, 0x55, 0x04, 0x03];

fn algorithm(oid: &[u8]) -> Vec<u8> {
    seq(&[oid.to_vec(), NULL.to_vec()])
}

fn name(common_name: &str) -> Vec<u8> {
    let atv = seq(&[CN.to_vec(), tlv(0x0C, common_name.as_bytes())]);
    seq(&[tlv(0x31, &atv)])
}

/// The part that is signed. `serial`: random bytes (made positive here);
/// `modulus` and `exponent`: the RSA public key, big-endian.
pub fn to_be_signed(serial: &[u8], common_name: &str, modulus: &[u8], exponent: &[u8]) -> Vec<u8> {
    let mut serial = serial.to_vec();
    if let Some(first) = serial.first_mut() {
        *first &= 0x7F;
    }
    let version = tlv(0xA0, &integer(&[2]));
    // Before 2050 a UTCTime, from 2050 a GeneralizedTime (RFC 5280, 4.1.2.5).
    let validity = seq(&[tlv(0x17, b"200101000000Z"), tlv(0x18, b"20700101000000Z")]);
    let public_key = seq(&[integer(modulus), integer(exponent)]);
    let mut bits = vec![0u8];
    bits.extend(public_key);
    let spki = seq(&[algorithm(&RSA), tlv(0x03, &bits)]);
    seq(&[
        version,
        integer(&serial),
        algorithm(&SHA256_RSA),
        name(common_name),
        validity,
        name(common_name),
        spki,
    ])
}

/// The certificate: what was signed, how, and the signature (RSA PKCS#1 v1.5
/// over the SHA-256 of `tbs`).
pub fn certificate(tbs: &[u8], signature: &[u8]) -> Vec<u8> {
    let mut bits = vec![0u8];
    bits.extend_from_slice(signature);
    seq(&[tbs.to_vec(), algorithm(&SHA256_RSA), tlv(0x03, &bits)])
}

// ── Extensions (the island on the phone) ────────────────────────────────────

/// The name of the island's authority: fixed, so a server certificate made
/// later names exactly its issuer.
pub const AUTHORITY_NAME: &str = "ASTRA Local CA";
/// What the server certificate is called.
pub const SERVER_NAME: &str = "ASTRA";
/// How long a server certificate lasts (iOS takes at most 825 days; under
/// 398, as browsers ask of any). A new one is made at each start anyway.
pub const SERVER_DAYS: i64 = 397;
/// How long the authority lasts.
pub const AUTHORITY_DAYS: i64 = 10 * 365;

fn ext(oid: &[u8], critical: bool, value: Vec<u8>) -> Vec<u8> {
    let mut parts = vec![tlv(0x06, oid)];
    if critical {
        parts.push(vec![0x01, 0x01, 0xFF]);
    }
    parts.push(tlv(0x04, &value));
    seq(&parts)
}

/// basicConstraints: an authority (critical).
pub fn ext_authority() -> Vec<u8> {
    ext(&[0x55, 0x1D, 0x13], true, seq(&[vec![0x01, 0x01, 0xFF]]))
}

/// keyUsage: signing certificates and lists (an authority), or signing and
/// key exchange (a server). Critical.
pub fn ext_key_usage(authority: bool) -> Vec<u8> {
    let bits = if authority { vec![0x01, 0x06] } else { vec![0x05, 0xA0] };
    ext(&[0x55, 0x1D, 0x0F], true, tlv(0x03, &bits))
}

/// extKeyUsage: serverAuth.
pub fn ext_server_auth() -> Vec<u8> {
    let server_auth = tlv(0x06, &[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01]);
    ext(&[0x55, 0x1D, 0x25], false, seq(&[server_auth]))
}

/// subjectAltName: the addresses (and the name, for tools that want one).
pub fn ext_addresses(ips: &[std::net::IpAddr], dns: &str) -> Vec<u8> {
    let mut names: Vec<Vec<u8>> = ips
        .iter()
        .map(|ip| match ip {
            std::net::IpAddr::V4(v4) => tlv(0x87, &v4.octets()),
            std::net::IpAddr::V6(v6) => tlv(0x87, &v6.octets()),
        })
        .collect();
    if !dns.is_empty() {
        names.push(tlv(0x82, dns.as_bytes()));
    }
    ext(&[0x55, 0x1D, 0x11], false, seq(&names))
}

/// subjectKeyIdentifier.
pub fn ext_key_id(id: &[u8]) -> Vec<u8> {
    ext(&[0x55, 0x1D, 0x0E], false, tlv(0x04, id))
}

/// authorityKeyIdentifier: the issuer's key id.
pub fn ext_authority_key_id(id: &[u8]) -> Vec<u8> {
    ext(&[0x55, 0x1D, 0x23], false, seq(&[tlv(0x80, id)]))
}

/// A key's id: the first 20 bytes of the SHA-256 of its modulus (RFC 7093).
pub fn key_id(modulus: &[u8]) -> [u8; 20] {
    use sha2::Digest;
    let d = sha2::Sha256::digest(modulus);
    let mut out = [0u8; 20];
    out.copy_from_slice(&d[..20]);
    out
}

/// The subjectKeyIdentifier written by `ext_key_id` in a certificate made
/// here (none in one made elsewhere).
pub fn key_id_in(cert: &[u8]) -> Option<[u8; 20]> {
    const HEAD: [u8; 9] = [0x06, 0x03, 0x55, 0x1D, 0x0E, 0x04, 0x16, 0x04, 0x14];
    let at = cert.windows(HEAD.len()).position(|w| w == HEAD)? + HEAD.len();
    cert.get(at..at + 20)?.try_into().ok()
}

/// A time as a certificate writes it: UTCTime before 2050, GeneralizedTime from it.
fn time(unix_secs: i64) -> Vec<u8> {
    let t = chrono::DateTime::from_timestamp(unix_secs, 0).unwrap_or_default();
    if t.format("%Y").to_string().parse::<i32>().unwrap_or(0) < 2050 {
        tlv(0x17, t.format("%y%m%d%H%M%SZ").to_string().as_bytes())
    } else {
        tlv(0x18, t.format("%Y%m%d%H%M%SZ").to_string().as_bytes())
    }
}

/// What is signed of a certificate with extensions: its issuer and subject
/// (common names), when it starts and ends (Unix seconds), the RSA public
/// key and the extensions.
pub struct Spec<'a> {
    pub serial: &'a [u8],
    pub issuer: &'a str,
    pub subject: &'a str,
    pub not_before: i64,
    pub not_after: i64,
    pub modulus: &'a [u8],
    pub exponent: &'a [u8],
    pub extensions: Vec<Vec<u8>>,
}

pub fn to_be_signed_with(spec: &Spec) -> Vec<u8> {
    let mut serial = spec.serial.to_vec();
    if let Some(first) = serial.first_mut() {
        *first &= 0x7F;
    }
    let version = tlv(0xA0, &integer(&[2]));
    let validity = seq(&[time(spec.not_before), time(spec.not_after)]);
    let public_key = seq(&[integer(spec.modulus), integer(spec.exponent)]);
    let mut bits = vec![0u8];
    bits.extend(public_key);
    let spki = seq(&[algorithm(&RSA), tlv(0x03, &bits)]);
    let mut parts = vec![
        version,
        integer(&serial),
        algorithm(&SHA256_RSA),
        name(spec.issuer),
        validity,
        name(spec.subject),
        spki,
    ];
    if !spec.extensions.is_empty() {
        parts.push(tlv(0xA3, &seq(&spec.extensions)));
    }
    seq(&parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_lengths_and_integers() {
        assert_eq!(len(5), [5]);
        assert_eq!(len(0x80), [0x81, 0x80]);
        assert_eq!(len(300), [0x82, 0x01, 0x2C]);
        assert_eq!(integer(&[0x00, 0x00, 0x05]), [0x02, 0x01, 0x05]);
        assert_eq!(integer(&[0x80]), [0x02, 0x02, 0x00, 0x80]);
        assert_eq!(integer(&[]), [0x02, 0x01, 0x00]);
        assert_eq!(
            name("ASTRA"),
            [0x30, 0x10, 0x31, 0x0E, 0x30, 0x0C, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0C, 0x05, b'A', b'S', b'T', b'R', b'A']
        );
        let tbs = to_be_signed(&[0xFF; 16], "ASTRA", &[0xC0; 256], &[1, 0, 1]);
        assert_eq!(tbs[0], 0x30);
        // The serial is positive: its first byte lost the top bit.
        assert!(tbs.windows(3).any(|w| w == [0x02, 0x10, 0x7F]));
    }

    #[test]
    fn times_and_key_ids() {
        // 2026-12-05 12:00:00 UTC.
        assert_eq!(time(1_796_472_000), tlv(0x17, b"261205120000Z"));
        // 2050 and later: GeneralizedTime.
        assert_eq!(time(2_524_608_000), tlv(0x18, b"20500101000000Z"));
        let id = key_id(&[1, 2, 3]);
        let cert = seq(&[ext_key_id(&id)]);
        assert_eq!(key_id_in(&cert), Some(id));
        assert_eq!(key_id_in(&[0x30, 0x00]), None);
    }
}
