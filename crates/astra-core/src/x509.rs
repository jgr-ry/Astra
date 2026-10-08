//! The phone's self-signed certificate, written by hand (DER): the smallest
//! X.509 v3 certificate LocalSend accepts — RSA key, SHA-256 signature, one
//! common name, valid 2020–2070, no extensions. The platform signs it with its
//! own crypto; nothing here holds or uses a private key.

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
}
