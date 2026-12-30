//! Blocks of a disk that only someone with the key can read or make. The cipher is XChaCha20-Poly1305 from
//! RustCrypto. Its key has 256 bits, which is also enough against a quantum computer.
//!
//! Every write takes a new nonce, which is long enough to be random. So a block that is written again shows
//! nothing about what was there, and the disk needs no room for a count.
use chacha20poly1305::{aead::AeadInOut, KeyInit, Tag, XChaCha20Poly1305, XNonce};

pub const BLOCK: usize = 4096;
const NONCE: usize = 24;
const TAG: usize = 16;
/// What a block takes on the disk: its nonce, what is in it, a tag that only the key makes, and nothing up to the end of the sector. So
/// a write that breaks off can't damage the block after it, which may have been saved long ago.
pub const RECORD: usize = (NONCE + BLOCK + TAG).next_multiple_of(512);
/// A key that is itself behind a key: its nonce, the key and a tag.
pub const KEY_RECORD: usize = NONCE + 32 + TAG;
/// Where that goes. No disk is this large, so neither can be taken for the other.
const KEYS: u32 = u32::MAX;
/// What someone reads where a record was changed, or only half of it was written. It looks like a damaged block, and never like an empty one.
const DAMAGED: u8 = 0xa5;

fn parts(record: &mut [u8], inside: usize) -> (XNonce, &mut [u8], &mut [u8]) {
    let (nonce, rest) = record.split_at_mut(NONCE);
    let (block, rest) = rest.split_at_mut(inside);
    let tag = &mut rest[..TAG];
    (XNonce::try_from(&*nonce).expect("as long as a nonce"), block, tag)
}

/// Makes what is in the middle unreadable. The nonce is there already, and has to be random. `place` is where the record
/// goes, so that it's only good there.
pub fn seal(key: &[u8; 32], place: u32, record: &mut [u8; RECORD]) {
    enclose(key, place, parts(record, BLOCK));
}

fn enclose(key: &[u8; 32], place: u32, (nonce, block, tag): (XNonce, &mut [u8], &mut [u8])) {
    let made = XChaCha20Poly1305::new(key.into()).encrypt_inout_detached(&nonce, &place.to_le_bytes(), block.into());
    tag.copy_from_slice(&made.expect("a block is short enough"));
}

/// Makes it readable again, and says whether it's what was sealed for this place. What was never written is only zeros, and
/// stays that. So whoever can write to the disk can also empty a part of it.
pub fn open(key: &[u8; 32], place: u32, record: &mut [u8; RECORD]) -> bool {
    record.iter().all(|b| *b == 0) || unseal(key, place, parts(record, BLOCK))
}

/// The same for a key. This one was always written, so an empty one is refused: a disk
/// that opens with a key that everyone knows would keep nothing from anyone.
pub fn seal_key(key: &[u8; 32], record: &mut [u8; KEY_RECORD]) {
    enclose(key, KEYS, parts(record, 32));
}
pub fn open_key(key: &[u8; 32], record: &mut [u8; KEY_RECORD]) -> bool {
    unseal(key, KEYS, parts(record, 32))
}

fn unseal(key: &[u8; 32], place: u32, (nonce, block, tag): (XNonce, &mut [u8], &mut [u8])) -> bool {
    let tag = Tag::try_from(&*tag).expect("as long as a tag");
    let good = XChaCha20Poly1305::new(key.into()).decrypt_inout_detached(&nonce, &place.to_le_bytes(), (&mut *block).into(), &tag).is_ok();
    if !good {
        block.fill(DAMAGED);
    }
    good
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    fn sealed(place: u32) -> [u8; RECORD] {
        let mut r = [0; RECORD];
        r[..NONCE].fill(9);
        r[NONCE..NONCE + BLOCK].iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
        seal(&KEY, place, &mut r);
        r
    }

    #[test]
    fn a_block_comes_back_as_it_was() {
        let mut r = sealed(3);
        assert!(!r[NONCE..].windows(4).any(|w| w == [1, 2, 3, 4]), "it's still readable");
        assert!(open(&KEY, 3, &mut r));
        assert!(r[NONCE..NONCE + BLOCK].iter().enumerate().all(|(i, b)| *b == i as u8));
    }

    #[test]
    fn only_what_was_sealed_there_opens() {
        let refused = |key: &[u8; 32], place, r: &mut [u8; RECORD]| {
            assert!(!open(key, place, r));
            assert!(r[NONCE..NONCE + BLOCK].iter().all(|b| *b == DAMAGED), "something of it is left");
        };
        refused(&[8; 32], 3, &mut sealed(3));
        refused(&KEY, 4, &mut sealed(3));
        for at in (0..NONCE + BLOCK + TAG).step_by(97).chain([NONCE - 1, NONCE, NONCE + BLOCK, NONCE + BLOCK + TAG - 1]) {
            let mut r = sealed(3);
            r[at] ^= 1;
            refused(&KEY, 3, &mut r);
        }
        // Half of it was written, over nothing or over another one.
        let mut half = sealed(3);
        half[RECORD / 2..].fill(0);
        refused(&KEY, 3, &mut half);
    }

    #[test]
    fn an_empty_record_is_no_key() {
        let mut r = [9; KEY_RECORD];
        seal_key(&KEY, &mut r);
        assert!(r[NONCE..NONCE + 32] != [9; 32], "it's still readable");
        for at in 0..KEY_RECORD {
            let mut bad = r;
            bad[at] ^= 1;
            assert!(!open_key(&KEY, &mut bad) && bad[NONCE..NONCE + 32] == [DAMAGED; 32], "a changed one opens");
        }
        // One that is sealed as a block, with the same nonce and text.
        let mut block = [9; KEY_RECORD];
        enclose(&KEY, 3, parts(&mut block, 32));
        assert!(!open_key(&KEY, &mut block), "a block passes for a key");
        assert!(!open_key(&KEY, &mut [0; KEY_RECORD]) && !open_key(&[8; 32], &mut r.clone()));
        assert!(open_key(&KEY, &mut r) && r[NONCE..NONCE + 32] == [9; 32]);
    }

    #[test]
    fn what_was_never_written_is_empty() {
        let mut r = [0; RECORD];
        assert!(open(&KEY, 3, &mut r) && r == [0; RECORD]);
    }

    /// From the draft that describes the cipher (draft-irtf-cfrg-xchacha-03, A.3.1), so that it's really that one.
    #[test]
    fn it_is_the_cipher_that_everyone_has() {
        let key: [u8; 32] = core::array::from_fn(|i| 0x80 + i as u8);
        let nonce: [u8; 24] = core::array::from_fn(|i| 0x40 + i as u8);
        let aad = [0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7];
        let mut text = *b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let tag = XChaCha20Poly1305::new(&key.into()).encrypt_inout_detached(&nonce.into(), &aad, (&mut text[..]).into()).unwrap();
        assert_eq!(text[..8], [0xbd, 0x6d, 0x17, 0x9d, 0x3e, 0x83, 0xd4, 0x3b]);
        assert_eq!(tag[..], [0xc0, 0x87, 0x59, 0x24, 0xc1, 0xc7, 0x98, 0x79, 0x47, 0xde, 0xaf, 0xd8, 0x78, 0x0a, 0xcf, 0x49]);
    }
}
