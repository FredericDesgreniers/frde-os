//! Whether a passkey signed something. Only the owner of the key can do that, and nothing here is
//! secret. The curve and the hash come from RustCrypto.
use p256::{
    ecdsa::{signature::Verifier, Signature, VerifyingKey},
    pkcs8::DecodePublicKey,
};
use sha2::{Digest, Sha256};

/// SHA-256.
pub fn hash(of: &[u8]) -> [u8; 32] {
    Sha256::digest(of).into()
}

/// Whether this key, as browsers give it, belongs to a passkey that `signed` knows.
pub fn is_key(key: &[u8]) -> bool {
    VerifyingKey::from_public_key_der(key).is_ok()
}

/// Whether the owner of `key` signed `what`. Only ES256, which every passkey knows.
pub fn signed(key: &[u8], what: &[u8], signature: &[u8]) -> bool {
    match (VerifyingKey::from_public_key_der(key), Signature::from_der(signature)) {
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
        // A signature of zeros was once good for every key in some libraries.
        assert!(!signed(&public, b"yes", &[0x30, 6, 2, 1, 0, 2, 1, 0]));
        for i in 0..public.len() {
            assert!(!is_key(&public[..i]) && !signed(&public[..i], b"yes", der.as_bytes()));
        }
        // Any point, also one that isn't on the curve.
        let mut off = public.clone();
        *off.last_mut().unwrap() ^= 1;
        assert!(!is_key(&off));
    }

    #[test]
    fn the_hash_is_sha_256() {
        assert_eq!(hash(b"abc")[..4], [0xba, 0x78, 0x16, 0xbf]);
        assert_eq!(hash(b"")[..4], [0xe3, 0xb0, 0xc4, 0x42]);
    }
}
