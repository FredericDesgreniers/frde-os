fn u32_at(b: &[u8], i: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)) }
#[inline(never)]
fn f(m: &[u8]) -> Option<(u8, Option<u32>)> {
    let mut kind = 0; let mut life = None;
    let mut o = &m[2..];
    while let Some(&tag) = o.first() {
        if tag == 0 { o = &o[1..]; continue; }
        if tag == 255 { break; }
        let len = *o.get(1)? as usize;
        let v = o.get(2..2 + len)?;
        match tag { 53 => kind = *v.first()?, 51 => life = u32_at(v, 0), _ => {} }
        o = &o[2 + len..];
    }
    Some((kind, life))
}
fn main() { println!("{:?}", f(&[1, 2, 53, 1, 2, 54, 4, 1, 2, 3, 4, 0, 0, 51, 4, 0, 0, 1, 1, 255, 0, 0])); }
