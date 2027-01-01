use crate::{link::{Out, Place, MAY_READ, MAY_READ_AND_RUN}, util::sha256};

// WHY: with Apple's own processors, each page that a program can protect by itself has 16 kB.
pub const PAGE: u64 = 1 << 14;
pub const BASE: u64 = 1 << 32;
const PAGE_THAT_IS_SIGNED: usize = 1 << 12;
const AFTER_THE_COMMANDS_A_SIGNATURE_CAN_ADD_ONE: u64 = 64;

pub struct FromALibrary {
    pub name: String,
    pub is_written_at: u64,
}
pub struct Program {
    pub image: Vec<u8>,
    pub places: Vec<Place>,
    pub start: u64,
    pub own_addresses_are_at: Vec<u32>,
    pub from_libraries: Vec<FromALibrary>,
    pub libraries: Vec<String>,
}

fn leb(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn whole(out: &mut Vec<u8>, to: usize) {
    out.resize(out.len().next_multiple_of(to), 0);
}
fn segment_of(places: &[Place], at: u64) -> (u8, u64) {
    let k = places.iter().position(|p| p.first <= at && at < p.end).expect("it's in the program");
    // WHY: the first segment is the one where nothing is.
    (k as u8 + 1, at - places[k].first)
}
// WHY: the system puts a program anywhere, and has to be told where in it there are addresses. This is a small program for that, of its own.
fn say_where_own_addresses_are(p: &Program) -> Vec<u8> {
    const KIND_ADDRESS: u8 = 0x11;
    const GO_TO_SEGMENT: u8 = 0x20;
    const SKIP: u8 = 0x30;
    const CHANGE_ONE: u8 = 0x51;
    let mut all = p.own_addresses_are_at.clone();
    all.sort_unstable();
    let mut out = vec![];
    let mut now = None;
    for at in all {
        let (segment, off) = segment_of(&p.places, at as u64);
        match now {
            Some((s, is_at)) if s == segment => {
                if off != is_at {
                    out.push(SKIP);
                    leb(&mut out, off - is_at);
                }
            }
            _ => {
                out.extend([KIND_ADDRESS, GO_TO_SEGMENT | segment]);
                leb(&mut out, off);
            }
        }
        out.push(CHANGE_ONE);
        now = Some((segment, off + 8));
    }
    out.push(0);
    whole(&mut out, 8);
    out
}
fn say_what_comes_from_libraries(p: &Program) -> Vec<u8> {
    const IN_ANY_LIBRARY: u8 = 0x3e;
    const NAME: u8 = 0x40;
    const KIND_ADDRESS: u8 = 0x51;
    const GO_TO_SEGMENT: u8 = 0x70;
    const WRITE_IT: u8 = 0x90;
    let mut out = vec![IN_ANY_LIBRARY, KIND_ADDRESS];
    for l in &p.from_libraries {
        let (segment, off) = segment_of(&p.places, l.is_written_at);
        out.extend([NAME, b'_']);
        out.extend(l.name.as_bytes());
        out.extend([0, GO_TO_SEGMENT | segment]);
        leb(&mut out, off);
        out.push(WRITE_IT);
    }
    out.push(0);
    whole(&mut out, 8);
    out
}
fn name_of_16(o: &mut Out, name: &str) {
    o.0.extend(name.bytes().chain(std::iter::repeat(0)).take(16));
}
fn command_with_text(o: &mut Out, kind: u64, before: &[u64], text: &str) {
    let first = 12 + before.len() as u64 * 4;
    let size = (first + text.len() as u64 + 1).next_multiple_of(8);
    let end = o.0.len() + size as usize;
    o.n(4, kind);
    o.n(4, size);
    o.n(4, first);
    before.iter().for_each(|n| o.n(4, *n));
    o.0.extend(text.bytes());
    o.0.resize(end, 0);
}

pub fn write(mut p: Program) -> Vec<u8> {
    let (own, from_libraries) = (say_where_own_addresses_are(&p), say_what_comes_from_libraries(&p));
    let mut image = std::mem::take(&mut p.image);
    let last = p.places.iter_mut().rfind(|p| p.end > p.first).expect("there is a program");
    image.resize(last.in_the_file_until as usize, 0);
    whole(&mut image, PAGE as usize);
    let (rest_at, rest_in_memory) = (image.len() as u64, last.end.next_multiple_of(PAGE).max(image.len() as u64));
    image.extend(&own);
    let from_libraries_at = image.len() as u64;
    image.extend(&from_libraries);
    whole(&mut image, 16);
    let signature_at = image.len() as u64;
    let signature_size = size_of_signature(image.len());
    let mut commands = Out(vec![]);
    let o = &mut commands;
    let mut how_many = 0;
    let mut segment = |o: &mut Out, name: &str, first: u64, size: u64, at: u64, in_file: u64, may: u64, how: u64, section: Option<(u64, u64)>| {
        how_many += 1;
        o.n(4, 0x19);
        o.n(4, 72 + section.is_some() as u64 * 80);
        name_of_16(o, name);
        [first, size, at, in_file].iter().for_each(|n| o.n(8, *n));
        o.n(4, may);
        o.n(4, may);
        o.n(4, section.is_some() as u64);
        o.n(4, how);
        if let Some((from, size)) = section {
            name_of_16(o, "__text");
            name_of_16(o, name);
            o.n(8, BASE + from);
            o.n(8, size);
            o.n(4, from);
            o.n(4, 4);
            o.n(8, 0);
            const ONLY_INSTRUCTIONS: u64 = 0x8000_0400;
            o.n(4, ONLY_INSTRUCTIONS);
            o.n(8, 0);
            o.n(4, 0);
        }
    };
    segment(o, "__PAGEZERO", 0, BASE, 0, 0, 0, 0, None);
    for q in &p.places {
        let in_file = (q.in_the_file_until - q.first).next_multiple_of(PAGE);
        let size = (q.end - q.first).next_multiple_of(PAGE);
        match q.may {
            // WHY: the head of the file is in the first one.
            MAY_READ_AND_RUN => segment(o, "__TEXT", BASE, q.end.next_multiple_of(PAGE), 0, q.end.next_multiple_of(PAGE), 5, 0, Some((q.first, q.end - q.first))),
            // WHY: the system writes addresses there first, and then lets nobody write any more.
            MAY_READ => segment(o, "__DATA_CONST", BASE + q.first, size, q.first, in_file, 3, 0x10, None),
            _ => segment(o, "__DATA", BASE + q.first, size, q.first, in_file, 3, 0, None),
        }
    }
    segment(o, "__LINKEDIT", BASE + rest_in_memory, (signature_at + signature_size - rest_at).next_multiple_of(PAGE), rest_at, signature_at + signature_size - rest_at, 1, 0, None);
    o.n(4, 0x8000_0022);
    o.n(4, 48);
    for (at, size) in [(rest_at, own.len()), (from_libraries_at, from_libraries.len()), (0, 0), (0, 0), (0, 0)] {
        o.n(4, at);
        o.n(4, size as u64);
    }
    // WHY: nobody needs the names of what is in it, but the system wants to be told where they would be.
    o.n(4, 2);
    o.n(4, 24);
    o.n(8, 0);
    o.n(8, 0);
    o.n(4, 0xb);
    o.n(4, 80);
    (0..9).for_each(|_| o.n(8, 0));
    command_with_text(o, 0xe, &[], "/usr/lib/dyld");
    o.n(4, 0x1b);
    o.n(4, 24);
    let number_at = o.0.len();
    o.n(8, 0);
    o.n(8, 0);
    // WHY: from macOS 14.4 on, a thread can wait for a number in memory without asking for anything private.
    const MAC: u64 = 1;
    const FIRST_VERSION: u64 = 14 << 16 | 4 << 8;
    o.n(4, 0x32);
    o.n(4, 24);
    o.n(4, MAC);
    o.n(4, FIRST_VERSION);
    o.n(4, FIRST_VERSION);
    o.n(4, 0);
    const START: u64 = 0x8000_0028;
    const STACK: u64 = 64 << 20;
    o.n(4, START);
    o.n(4, 24);
    o.n(8, p.start);
    o.n(8, STACK);
    for l in &p.libraries {
        command_with_text(o, 0xc, &[2, 1 << 16, 1 << 16], l);
    }
    o.n(4, 0x1d);
    o.n(4, 16);
    o.n(4, signature_at);
    o.n(4, signature_size);
    how_many += 8 + p.libraries.len() as u64;
    let mut head = Out(vec![]);
    head.n(4, 0xfeed_facf);
    head.n(4, 0x0100_000c);
    head.n(4, 0);
    head.n(4, 2);
    head.n(4, how_many);
    head.n(4, commands.0.len() as u64);
    // WHY: it can be anywhere in memory, and names are looked for in all libraries.
    head.n(4, 0x0020_0005);
    head.n(4, 0);
    let number_at = number_at + head.0.len();
    head.0.append(&mut commands.0);
    assert!(head.0.len() as u64 + AFTER_THE_COMMANDS_A_SIGNATURE_CAN_ADD_ONE <= PAGE, "the head of the file has no room for so many libraries");
    image[..head.0.len()].copy_from_slice(&head.0);
    // WHY: the system wants every program to have a number of its own. This one is the same whenever the program is.
    let mut number = sha256(&image);
    number[6] = number[6] & 0xf | 0x50;
    number[8] = number[8] & 0x3f | 0x80;
    image[number_at..number_at + 16].copy_from_slice(&number[..16]);
    let limit = p.places[0].end.next_multiple_of(PAGE);
    let signature = signature(&image, limit);
    assert_eq!(signature.len() as u64, signature_size);
    image.extend(signature);
    image
}

const NAME_IN_THE_SIGNATURE: &[u8] = b"frde\0";
const HEAD_OF_SIGNATURE: usize = 20;
const HEAD_OF_SUMS: usize = 88;
fn size_of_signature(image: usize) -> u64 {
    (HEAD_OF_SIGNATURE + HEAD_OF_SUMS + NAME_IN_THE_SIGNATURE.len() + image.div_ceil(PAGE_THAT_IS_SIGNED) * 32) as u64
}
// WHY: Apple's own processors run nothing that isn't signed. This names nobody, and only says that the file is whole.
fn signature(image: &[u8], limit_of_code: u64) -> Vec<u8> {
    let pages = image.len().div_ceil(PAGE_THAT_IS_SIGNED);
    let all = size_of_signature(image.len()) as u32;
    let mut out = vec![];
    let mut n = |n: u32| out.extend(n.to_be_bytes());
    [0xfade0cc0, all, 1, 0, HEAD_OF_SIGNATURE as u32].into_iter().for_each(&mut n);
    const SIGNED_BY_NOBODY: u32 = 2;
    const BY_WHAT_MADE_IT: u32 = 0x20000;
    let sums_at = HEAD_OF_SUMS + NAME_IN_THE_SIGNATURE.len();
    [0xfade0c02, all - HEAD_OF_SIGNATURE as u32, 0x20400, SIGNED_BY_NOBODY | BY_WHAT_MADE_IT, sums_at as u32, HEAD_OF_SUMS as u32, 0, pages as u32, image.len() as u32].into_iter().for_each(&mut n);
    const SHA256_OF_32_BYTES: u32 = 32 << 24 | 2 << 16;
    n(SHA256_OF_32_BYTES | PAGE_THAT_IS_SIGNED.trailing_zeros());
    (0..4).for_each(|_| n(0));
    [0, 0, 0, 0, 0, limit_of_code as u32, 0, 1].into_iter().for_each(&mut n);
    out.extend(NAME_IN_THE_SIGNATURE);
    image.chunks(PAGE_THAT_IS_SIGNED).for_each(|p| out.extend(sha256(p)));
    out
}
