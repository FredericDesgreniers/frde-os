use p256::{
    ecdsa::{signature::Verifier, Signature, VerifyingKey},
    pkcs8::DecodePublicKey,
};
use sha2::{Digest, Sha256};

pub fn hash(of: &[u8]) -> [u8; 32] {
    Sha256::digest(of).into()
}

pub fn is_key(from_browser: &[u8]) -> bool {
    VerifyingKey::from_public_key_der(from_browser).is_ok()
}

// WHY: this knows only ES256, because every passkey does. How long it takes may depend on what it's given, since
// nothing here is secret.
pub fn signed(by_owner_of: &[u8], what: &[u8], signature: &[u8]) -> bool {
    match (VerifyingKey::from_public_key_der(by_owner_of), Signature::from_der(signature)) {
        (Ok(key), Ok(signature)) => key.verify(what, &signature).is_ok(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;
    use p256::{
        ecdsa::{signature::Signer, SigningKey},
        pkcs8::EncodePublicKey,
    };

    fn pair(n: u8) -> (SigningKey, Vec<u8>) {
        let key = SigningKey::from_slice(&[n; 32]).unwrap();
        let public = key.verifying_key().to_public_key_der().unwrap().to_vec();
        (key, public)
    }

    #[test]
    fn only_the_owner_of_a_key_can_sign() {
        let ((key, public), (_, other)) = (pair(1), pair(2));
        let made: Signature = key.sign(b"yes");
        let der = made.to_der();
        assert!(is_key(&public) && signed(&public, b"yes", der.as_bytes()));
        assert!(!signed(&public, b"yes!", der.as_bytes()), "something else");
        assert!(!signed(&other, b"yes", der.as_bytes()), "someone else");
        for i in 0..der.as_bytes().len() {
            let mut bad = der.as_bytes().to_vec();
            bad[i] ^= 1;
            assert!(!signed(&public, b"yes", &bad), "changed at {i}");
            assert!(!signed(&public, b"yes", &der.as_bytes()[..i]), "cut at {i}");
        }
        for i in 0..public.len() {
            assert!(!is_key(&public[..i]) && !signed(&public[..i], b"yes", der.as_bytes()));
        }
        let mut not_on_the_curve = public.clone();
        *not_on_the_curve.last_mut().unwrap() ^= 1;
        assert!(!is_key(&not_on_the_curve));
    }

    #[test]
    fn a_signature_of_zeros_is_not_good_for_every_key() {
        let (_, public) = pair(1);
        assert!(!signed(&public, b"yes", &[0x30, 6, 2, 1, 0, 2, 1, 0]));
    }

    #[test]
    fn the_hash_is_sha_256() {
        assert_eq!(hash(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
        assert_eq!(hash(b"")[..4], [0xe3, 0xb0, 0xc4, 0x42]);
    }
}
