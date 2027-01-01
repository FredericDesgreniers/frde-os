//! Packs a picture as one block of LZ4, which the page unpacks while it draws.

const SHORTEST: usize = 4;
const FARTHEST: usize = 0xffff;
// WHY: LZ4 says so, and the page may copy more than it needs because of it.
const THE_LAST_ARE_NEVER_A_COPY: usize = 5;
const NO_COPY_STARTS_THIS_CLOSE_TO_THE_END: usize = 12;
const PLACES: usize = 1 << 12;

fn four(of: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([of[at], of[at + 1], of[at + 2], of[at + 3]])
}

fn same_bytes(all: &[u8], from: usize, at: usize) -> usize {
    let most = all.len() - THE_LAST_ARE_NEVER_A_COPY - at;
    let (old, new) = (&all[from..][..most], &all[at..][..most]);
    let eights = old.as_chunks::<8>().0.iter().zip(new.as_chunks::<8>().0).take_while(|(a, b)| a == b).count() * 8;
    eights + old[eights..].iter().zip(&new[eights..]).take_while(|(a, b)| a == b).count()
}

fn put_what_is_left_of_a_length(out: &mut Vec<u8>, len: usize) {
    if let Some(mut more) = len.checked_sub(15) {
        while more >= 255 {
            out.push(255);
            more -= 255;
        }
        out.push(more as u8);
    }
}

fn put(out: &mut Vec<u8>, as_they_are: &[u8], copy: Option<(usize, usize)>) {
    let beyond_the_shortest = copy.map_or(0, |(_, len)| len - SHORTEST);
    out.push((as_they_are.len().min(15) << 4 | beyond_the_shortest.min(15)) as u8);
    put_what_is_left_of_a_length(out, as_they_are.len());
    out.extend_from_slice(as_they_are);
    if let Some((back, _)) = copy {
        out.extend_from_slice(&(back as u16).to_le_bytes());
        put_what_is_left_of_a_length(out, beyond_the_shortest);
    }
}

pub fn pack(all: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(all.len() / 4 + 16);
    let mut seen_at = vec![0u32; PLACES];
    let (mut at, mut not_yet_out, mut tries) = (1, 0, 0);
    while at + NO_COPY_STARTS_THIS_CLOSE_TO_THE_END <= all.len() {
        let now = four(all, at);
        let place = (now.wrapping_mul(2_654_435_761) >> 20) as usize;
        let from = seen_at[place] as usize;
        seen_at[place] = at as u32;
        if at - from > FARTHEST || four(all, from) != now {
            tries += 1;
            let faster_where_nothing_repeats = 1 + tries / 64;
            at += faster_where_nothing_repeats;
            continue;
        }
        let len = same_bytes(all, from, at);
        put(&mut out, &all[not_yet_out..at], Some((at - from, len)));
        at += len;
        (not_yet_out, tries) = (at, 0);
    }
    put(&mut out, &all[not_yet_out..], None);
    out
}

#[cfg(test)]
pub fn unpack(packed: &[u8]) -> Vec<u8> {
    fn length(short: usize, rest: &mut &[u8]) -> usize {
        let mut len = short;
        let mut more_follows = short == 15;
        while more_follows {
            len += rest[0] as usize;
            more_follows = rest[0] == 255;
            *rest = &rest[1..];
        }
        len
    }
    let (mut out, mut rest) = (vec![], packed);
    loop {
        let sizes = rest[0] as usize;
        rest = &rest[1..];
        let len = length(sizes >> 4, &mut rest);
        let (as_they_are, after) = rest.split_at(len);
        out.extend_from_slice(as_they_are);
        rest = after;
        if rest.is_empty() {
            return out;
        }
        let from = out.len() - u16::from_le_bytes([rest[0], rest[1]]) as usize;
        rest = &rest[2..];
        let len = length(sizes & 15, &mut rest) + SHORTEST;
        (from..from + len).for_each(|i| out.push(out[i]));
    }
}

#[cfg(test)]
#[test]
fn whatever_is_packed_comes_out_the_same() {
    let mut rng = fos_sim::Rng::new(5);
    for len in (0..400).chain([65_535, 65_536, 70_000, 300_000]) {
        for kinds in [1, 2, 200] {
            let mut all: Vec<u8> = vec![];
            while all.len() < len {
                let run = 1 + rng.below(40) as usize;
                match all.len() {
                    so_far if so_far > 0 && rng.below(3) > 0 => {
                        let from = rng.below(so_far as u64) as usize;
                        (from..from + run).for_each(|i| all.push(all[i]));
                    }
                    _ => (0..run).for_each(|_| all.push(rng.below(kinds) as u8)),
                }
            }
            all.truncate(len);
            let packed = pack(&all);
            assert!(unpack(&packed) == all, "{len} bytes of {kinds} kinds");
            assert!(packed.len() <= len + len / 255 + 16);
        }
    }
}

#[cfg(test)]
#[test]
fn what_repeats_takes_little_room() {
    assert!(pack(&[7; 1 << 20]).len() < 5000);
    let row: Vec<u8> = (0..5000u32).map(|n| (n * n / 8) as u8).collect();
    assert!(pack(&row.repeat(20)).len() < 7000);
}
