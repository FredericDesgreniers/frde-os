pub trait Hasher {
    fn finish(&self) -> u64;
    fn write(&mut self, b: &[u8]);
    #[inline] fn write_u8(&mut self, v: u8) { self.write(&[v]) }
    #[inline] fn write_u16(&mut self, v: u16) { self.write_u64(v as u64) }
    #[inline] fn write_u32(&mut self, v: u32) { self.write_u64(v as u64) }
    #[inline] fn write_u64(&mut self, v: u64) { self.write(&v.to_le_bytes()) }
    #[inline] fn write_u128(&mut self, v: u128) { self.write(&v.to_le_bytes()) }
    #[inline] fn write_usize(&mut self, v: usize) { self.write_u64(v as u64) }
    #[inline] fn write_i32(&mut self, v: i32) { self.write_u64(v as u64) }
    #[inline] fn write_i64(&mut self, v: i64) { self.write_u64(v as u64) }
    #[inline] fn write_isize(&mut self, v: isize) { self.write_u64(v as u64) }
}
impl<H: Hasher + ?Sized> Hasher for &mut H { fn finish(&self) -> u64 { (**self).finish() } #[inline] fn write(&mut self, b: &[u8]) { (**self).write(b) } #[inline] fn write_u64(&mut self, v: u64) { (**self).write_u64(v) } }
pub trait Hash { fn hash<H: Hasher>(&self, h: &mut H); fn hash_slice<H: Hasher>(all: &[Self], h: &mut H) where Self: Sized { for v in all { v.hash(h) } } }
macro_rules! ints { ($($t:ty)*) => { $(impl Hash for $t { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { h.write_u64(*self as u64) } })* } }
ints!(u16 u32 u64 usize i8 i16 i32 i64 isize bool char);
impl Hash for u8 { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { h.write_u8(*self) } }
impl Hash for u128 { fn hash<H: Hasher>(&self, h: &mut H) { h.write_u128(*self) } }
impl Hash for i128 { fn hash<H: Hasher>(&self, h: &mut H) { h.write_u128(*self as u128) } }
impl Hash for str { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { h.write(self.as_bytes()); h.write_u8(255) } }
impl<T: Hash> Hash for [T] { fn hash<H: Hasher>(&self, h: &mut H) { h.write_usize(self.len()); for v in self { v.hash(h) } } }
impl<T: Hash + ?Sized> Hash for &T { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { (**self).hash(h) } }
impl<T: Hash + ?Sized> Hash for &mut T { #[inline] fn hash<H: Hasher>(&self, h: &mut H) { (**self).hash(h) } }
impl Hash for () { fn hash<H: Hasher>(&self, _: &mut H) {} }
impl<T> Hash for *const T { fn hash<H: Hasher>(&self, h: &mut H) { h.write_usize(self.addr()) } }
impl<T> Hash for *mut T { fn hash<H: Hasher>(&self, h: &mut H) { h.write_usize(self.addr()) } }
macro_rules! tuple { ($($t:ident $i:tt)*) => { impl<$($t: Hash),*> Hash for ($($t,)*) { fn hash<HH: Hasher>(&self, h: &mut HH) { $(self.$i.hash(h);)* } } } }
tuple!(A 0);
tuple!(A 0 B 1);
tuple!(A 0 B 1 C 2);
tuple!(A 0 B 1 C 2 D 3);
tuple!(A 0 B 1 C 2 D 3 E 4);
tuple!(A 0 B 1 C 2 D 3 E 4 F 5);

pub trait BuildHasher { type Hasher: Hasher; fn build_hasher(&self) -> Self::Hasher; #[inline] fn hash_one<T: Hash>(&self, v: T) -> u64 where Self: Sized { let mut h = self.build_hasher(); v.hash(&mut h); h.finish() } }
pub struct BuildHasherDefault<H> { of: crate::marker::PhantomData<H> }
impl<H> BuildHasherDefault<H> { pub const fn new() -> Self { BuildHasherDefault { of: crate::marker::PhantomData } } }
impl<H> Default for BuildHasherDefault<H> { fn default() -> Self { Self::new() } }
impl<H> Clone for BuildHasherDefault<H> { fn clone(&self) -> Self { Self::new() } }
impl<H: Hasher + Default> BuildHasher for BuildHasherDefault<H> { type Hasher = H; #[inline] fn build_hasher(&self) -> H { H::default() } }

/// SipHash 1-3, which keys that were made to collide can't slow down, as long as its own key is secret.
#[derive(Clone)]
pub struct DefaultHasher { v0: u64, v1: u64, v2: u64, v3: u64, tail: u64, filled: u32, len: u64 }
impl DefaultHasher {
    pub const fn new() -> Self { Self::with_keys(0, 0) }
    pub const fn with_keys(a: u64, b: u64) -> Self { DefaultHasher { v0: a ^ 0x736f6d6570736575, v1: b ^ 0x646f72616e646f6d, v2: a ^ 0x6c7967656e657261, v3: b ^ 0x7465646279746573, tail: 0, filled: 0, len: 0 } }
    #[inline]
    fn round(&mut self) {
        self.v0 = self.v0.wrapping_add(self.v1); self.v2 = self.v2.wrapping_add(self.v3);
        self.v1 = self.v1.rotate_left(13) ^ self.v0; self.v3 = self.v3.rotate_left(16) ^ self.v2;
        self.v0 = self.v0.rotate_left(32);
        self.v2 = self.v2.wrapping_add(self.v1); self.v0 = self.v0.wrapping_add(self.v3);
        self.v1 = self.v1.rotate_left(17) ^ self.v2; self.v3 = self.v3.rotate_left(21) ^ self.v0;
        self.v2 = self.v2.rotate_left(32);
    }
    #[inline]
    fn word(&mut self, m: u64) { self.v3 ^= m; self.round(); self.v0 ^= m; }
    #[inline]
    fn short(&mut self, v: u64, n: u32) {
        self.len = self.len.wrapping_add(n as u64);
        self.tail |= v << (8 * self.filled);
        let left = 8 - self.filled;
        if n < left { self.filled += n; return }
        let t = self.tail;
        self.word(t);
        self.filled = n - left;
        self.tail = if left < 8 { v >> (8 * left) } else { 0 };
    }
}
impl Default for DefaultHasher { fn default() -> Self { Self::new() } }
impl Hasher for DefaultHasher {
    fn write(&mut self, b: &[u8]) {
        let mut c = b.chunks_exact(8);
        for w in &mut c { self.short(u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]]), 8); }
        for b in c.remainder() { self.short(*b as u64, 1) }
    }
    #[inline] fn write_u8(&mut self, v: u8) { self.short(v as u64, 1) }
    #[inline] fn write_u64(&mut self, v: u64) { self.short(v, 8) }
    fn finish(&self) -> u64 {
        let mut s = self.clone();
        let b = (self.len & 0xff) << 56 | self.tail;
        s.word(b);
        s.v2 ^= 0xff;
        s.round(); s.round(); s.round();
        s.v0 ^ s.v1 ^ s.v2 ^ s.v3
    }
}
/// A key of its own for each map.
#[derive(Clone)]
pub struct RandomState { a: u64, b: u64 }
impl RandomState { pub fn new() -> Self { static NEXT: crate::sync::atomic::AtomicU64 = crate::sync::atomic::AtomicU64::new(0); let n = NEXT.fetch_add(1, crate::sync::atomic::Ordering::Relaxed); let seed = crate::arch::cycles(); RandomState { a: seed ^ n.wrapping_mul(0x9e3779b97f4a7c15), b: seed.rotate_left(32).wrapping_add(n) } } }
impl Default for RandomState { fn default() -> Self { Self::new() } }
impl BuildHasher for RandomState { type Hasher = DefaultHasher; #[inline] fn build_hasher(&self) -> DefaultHasher { DefaultHasher::with_keys(self.a, self.b) } }

/// What the `hashbrown` library uses: one multiplication for each word, of which both halves are folded together. Each map
/// has a key of its own, but someone who can see how long things take could still make keys that collide. Where those come
/// from outside, `RandomState` is the one to use.
#[derive(Clone)]
pub struct QuickHasher { at: u64, key: u64 }
#[inline]
fn fold(a: u64, b: u64) -> u64 { let r = unsafe { crate::intrinsics::mul_wide(a, b) }; r as u64 ^ (r >> 64) as u64 }
impl Hasher for QuickHasher {
    fn write(&mut self, b: &[u8]) {
        let mut c = b.chunks_exact(8);
        for w in &mut c { self.write_u64(u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]])); }
        let mut last = b.len() as u64;
        for x in c.remainder() { last = last << 8 | *x as u64; }
        self.write_u64(last);
    }
    #[inline] fn write_u8(&mut self, v: u8) { self.write_u64(v as u64) }
    #[inline] fn write_u64(&mut self, v: u64) { self.at = fold(self.at ^ v, self.key); }
    #[inline] fn finish(&self) -> u64 { self.at }
}
#[derive(Clone)]
pub struct QuickState { a: u64, b: u64 }
impl QuickState { pub fn new() -> Self { let s = RandomState::new(); QuickState { a: s.b, b: s.a.wrapping_mul(0x9e3779b97f4a7c15) | 1 << 63 | 1 << 31 | 1 } } }
impl Default for QuickState { fn default() -> Self { Self::new() } }
impl BuildHasher for QuickState { type Hasher = QuickHasher; #[inline] fn build_hasher(&self) -> QuickHasher { QuickHasher { at: self.a, key: self.b } } }
