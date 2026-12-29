//! How a test that frde-lang compiled and `far` in a program of its own talk to each other.
use std::io::{Read, Result, Write};

pub const NEW: u8 = 0;
pub const STEP: u8 = 1;
pub const DROP: u8 = 2;
pub const AUTHORITY: u8 = 3;

pub fn send(to: &mut impl Write, parts: &[&[u8]]) -> Result<()> {
    let mut m = vec![0; 4];
    for p in parts {
        m.extend((p.len() as u32).to_le_bytes());
        m.extend(*p);
    }
    let n = m.len() as u32 - 4;
    m[..4].copy_from_slice(&n.to_le_bytes());
    to.write_all(&m)
}

pub fn receive(from: &mut impl Read) -> Result<Vec<Vec<u8>>> {
    let mut n = [0; 4];
    from.read_exact(&mut n)?;
    let mut m = vec![0; u32::from_le_bytes(n) as usize];
    from.read_exact(&mut m)?;
    let (mut parts, mut rest) = (vec![], &m[..]);
    while let Some((n, more)) = rest.split_first_chunk() {
        let (part, more) = more.split_at(u32::from_le_bytes(*n) as usize);
        parts.push(part.to_vec());
        rest = more;
    }
    Ok(parts)
}

pub fn number(part: &[u8]) -> u64 {
    u64::from_le_bytes(part.try_into().expect("it's eight bytes"))
}
