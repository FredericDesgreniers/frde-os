// WHY: the key has 256 bits, which is also enough against a quantum computer. Every write needs a new nonce, and
// one of this cipher is long enough to be random. So a block that is written again shows nothing about what was
// there, and the disk needs no room for a count.
use chacha20poly1305::{aead::AeadInOut, KeyInit, Tag, XChaCha20Poly1305, XNonce};

pub const BLOCK: usize = 4096;
const NONCE: usize = 24;
const TAG: usize = 16;
const KEY: usize = 32;
const SECTOR: usize = 512;
pub const RECORD: usize = (NONCE + BLOCK + TAG).next_multiple_of(SECTOR);
pub const KEY_RECORD: usize = NONCE + KEY + TAG;
const PLACE_PAST_THE_END_OF_ANY_DISK: u32 = u32::MAX;
const DAMAGED: u8 = 0xa5;

fn parts(record: &mut [u8], inside: usize) -> (XNonce, &mut [u8], &mut [u8]) {
    let (nonce, rest) = record.split_at_mut(NONCE);
    let (block, rest) = rest.split_at_mut(inside);
    let tag = &mut rest[..TAG];
    (XNonce::try_from(&*nonce).expect("as long as a nonce"), block, tag)
}

pub fn seal(key: &[u8; KEY], place: u32, record_with_random_nonce: &mut [u8; RECORD]) {
    enclose(key, place, parts(record_with_random_nonce, BLOCK));
}

fn enclose(key: &[u8; KEY], place: u32, (nonce, block, tag): (XNonce, &mut [u8], &mut [u8])) {
    let made = XChaCha20Poly1305::new(key.into()).encrypt_inout_detached(&nonce, &place.to_le_bytes(), block.into());
    tag.copy_from_slice(&made.expect("a block is short enough"));
}

// WHY: what was never written is only zeros, and has to open as that. So whoever can write to the disk can also
// empty a part of it.
pub fn open(key: &[u8; KEY], place: u32, record: &mut [u8; RECORD]) -> bool {
    record.iter().all(|b| *b == 0) || unseal(key, place, parts(record, BLOCK))
}

pub fn seal_key(key: &[u8; KEY], record_with_random_nonce: &mut [u8; KEY_RECORD]) {
    enclose(key, PLACE_PAST_THE_END_OF_ANY_DISK, parts(record_with_random_nonce, KEY));
}
pub fn open_key(key: &[u8; KEY], record: &mut [u8; KEY_RECORD]) -> bool {
    unseal(key, PLACE_PAST_THE_END_OF_ANY_DISK, parts(record, KEY))
}

fn unseal(key: &[u8; KEY], place: u32, (nonce, block, tag): (XNonce, &mut [u8], &mut [u8])) -> bool {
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

    const SECRET: [u8; KEY] = [7; 32];

    fn sealed(place: u32) -> [u8; RECORD] {
        let mut r = [0; RECORD];
        r[..NONCE].fill(9);
        r[NONCE..NONCE + BLOCK].iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
        seal(&SECRET, place, &mut r);
        r
    }

    #[test]
    fn a_block_comes_back_as_it_was() {
        let mut r = sealed(3);
        assert!(!r[NONCE..].windows(4).any(|w| w == [1, 2, 3, 4]), "it's still readable");
        assert!(open(&SECRET, 3, &mut r));
        assert!(r[NONCE..NONCE + BLOCK].iter().enumerate().all(|(i, b)| *b == i as u8));
    }

    #[test]
    fn only_what_was_sealed_there_opens() {
        let refused = |key: &[u8; KEY], place, r: &mut [u8; RECORD]| {
            assert!(!open(key, place, r));
            assert!(r[NONCE..NONCE + BLOCK].iter().all(|b| *b == DAMAGED), "something of it is left");
        };
        refused(&[8; 32], 3, &mut sealed(3));
        refused(&SECRET, 4, &mut sealed(3));
        for at in (0..NONCE + BLOCK + TAG).step_by(97).chain([NONCE - 1, NONCE, NONCE + BLOCK, NONCE + BLOCK + TAG - 1]) {
            let mut r = sealed(3);
            r[at] ^= 1;
            refused(&SECRET, 3, &mut r);
        }
    }

    #[test]
    fn a_half_written_block_is_damaged_and_not_empty() {
        let mut half = sealed(3);
        half[RECORD / 2..].fill(0);
        assert!(!open(&SECRET, 3, &mut half));
        assert!(half[NONCE..NONCE + BLOCK].iter().all(|b| *b == DAMAGED && *b != 0));
        let what_the_database_takes_for_damaged = "EVERY_BYTE_OF_A_BLOCK_THAT_CANT_BE_DECRYPTED: u8 = 0xa5;";
        assert!(DAMAGED == 0xa5 && include_str!("../../../frde-db/disk/src/torn.frde").contains(what_the_database_takes_for_damaged));
    }

    #[test]
    fn a_write_that_breaks_off_damages_no_block_but_its_own() {
        assert!(RECORD.is_multiple_of(SECTOR));
    }

    #[test]
    fn an_empty_record_is_no_key() {
        let mut r = [9; KEY_RECORD];
        seal_key(&SECRET, &mut r);
        assert!(r[NONCE..NONCE + 32] != [9; 32], "it's still readable");
        for at in 0..KEY_RECORD {
            let mut bad = r;
            bad[at] ^= 1;
            assert!(!open_key(&SECRET, &mut bad) && bad[NONCE..NONCE + 32] == [DAMAGED; 32], "a changed one opens");
        }
        let mut sealed_as_a_block = [9; KEY_RECORD];
        enclose(&SECRET, 3, parts(&mut sealed_as_a_block, KEY));
        assert!(!open_key(&SECRET, &mut sealed_as_a_block), "a block passes for a key");
        assert!(!open_key(&SECRET, &mut [0; KEY_RECORD]), "a disk that opens with a key that everyone knows keeps nothing from anyone");
        assert!(!open_key(&[8; 32], &mut r.clone()));
        assert!(open_key(&SECRET, &mut r) && r[NONCE..NONCE + 32] == [9; 32]);
    }

    #[test]
    fn what_was_never_written_is_empty() {
        let mut r = [0; RECORD];
        assert!(open(&SECRET, 3, &mut r) && r == [0; RECORD]);
    }

    #[test]
    fn it_is_the_cipher_of_draft_irtf_cfrg_xchacha_03_a_3_1() {
        let key: [u8; KEY] = core::array::from_fn(|i| 0x80 + i as u8);
        let nonce: [u8; 24] = core::array::from_fn(|i| 0x40 + i as u8);
        let aad = [0x50, 0x51, 0x52, 0x53, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7];
        let mut text = *b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let tag = XChaCha20Poly1305::new(&key.into()).encrypt_inout_detached(&nonce.into(), &aad, (&mut text[..]).into()).unwrap();
        assert_eq!(text[..8], [0xbd, 0x6d, 0x17, 0x9d, 0x3e, 0x83, 0xd4, 0x3b]);
        assert_eq!(tag[..], [0xc0, 0x87, 0x59, 0x24, 0xc1, 0xc7, 0x98, 0x79, 0x47, 0xde, 0xaf, 0xd8, 0x78, 0x0a, 0xcf, 0x49]);
    }
}
