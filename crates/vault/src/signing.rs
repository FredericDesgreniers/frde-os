use alloc::vec::Vec;
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    pkcs8::{DecodePrivateKey, EncodePrivateKey},
    SecretKey,
};

pub fn new_key() -> Option<Vec<u8>> {
    let mut bytes = [0; 32];
    // WHY: one in four thousand million isn't a key of this curve.
    for _ in 0..4 {
        if !crate::random(&mut bytes) {
            return None;
        }
        if let Ok(key) = SecretKey::from_slice(&bytes) {
            return Some(key.to_pkcs8_der().ok()?.as_bytes().to_vec());
        }
    }
    None
}

pub fn public_point(key: &[u8]) -> Option<[u8; 65]> {
    let key = SigningKey::from_pkcs8_der(key).ok()?;
    key.verifying_key().to_sec1_point(false).as_bytes().try_into().ok()
}

pub fn sign(key: &[u8], what: &[u8]) -> Option<[u8; 64]> {
    let signature: Signature = SigningKey::from_pkcs8_der(key).ok()?.sign(what);
    Some(signature.to_bytes().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, VerifyingKey};

    #[test]
    fn what_a_key_signs_is_good_for_its_point_alone() {
        let (key, other) = (new_key().unwrap(), new_key().unwrap());
        assert_ne!(key, other);
        let good = |by: &[u8], what: &[u8], s: [u8; 64]| VerifyingKey::from_sec1_bytes(&public_point(by).unwrap()).unwrap().verify(what, &Signature::from_slice(&s).unwrap()).is_ok();
        let signed = sign(&key, b"yes").unwrap();
        assert!(good(&key, b"yes", signed) && !good(&key, b"no", signed) && !good(&other, b"yes", signed));
    }

    #[test]
    fn a_damaged_key_signs_nothing() {
        let key = new_key().unwrap();
        for n in 0..key.len() {
            assert!(sign(&key[..n], b"yes").is_none() && public_point(&key[..n]).is_none());
        }
        assert!(sign(b"", b"").is_none());
    }
}
