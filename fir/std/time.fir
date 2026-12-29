use crate::{ops::*, fmt};
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration { secs: u64, nanos: u32 }
impl Duration {
    pub const ZERO: Duration = Duration { secs: 0, nanos: 0 };
    pub const MAX: Duration = Duration { secs: u64::MAX, nanos: 999_999_999 };
    pub const fn new(secs: u64, nanos: u32) -> Self { Duration { secs: secs + (nanos / 1_000_000_000) as u64, nanos: nanos % 1_000_000_000 } }
    pub const fn from_secs(n: u64) -> Self { Duration { secs: n, nanos: 0 } }
    pub const fn from_millis(n: u64) -> Self { Duration { secs: n / 1000, nanos: (n % 1000) as u32 * 1_000_000 } }
    pub const fn from_micros(n: u64) -> Self { Duration { secs: n / 1_000_000, nanos: (n % 1_000_000) as u32 * 1000 } }
    pub const fn from_nanos(n: u64) -> Self { Duration { secs: n / 1_000_000_000, nanos: (n % 1_000_000_000) as u32 } }
    pub const fn as_secs(&self) -> u64 { self.secs }
    pub const fn as_millis(&self) -> u128 { self.secs as u128 * 1000 + (self.nanos / 1_000_000) as u128 }
    pub const fn as_micros(&self) -> u128 { self.secs as u128 * 1_000_000 + (self.nanos / 1000) as u128 }
    pub const fn as_nanos(&self) -> u128 { self.secs as u128 * 1_000_000_000 + self.nanos as u128 }
    pub const fn subsec_nanos(&self) -> u32 { self.nanos }
    pub const fn subsec_micros(&self) -> u32 { self.nanos / 1000 }
    pub const fn subsec_millis(&self) -> u32 { self.nanos / 1_000_000 }
    pub fn as_secs_f64(&self) -> f64 { self.secs as f64 + self.nanos as f64 / 1e9 }
    pub fn as_secs_f32(&self) -> f32 { self.as_secs_f64() as f32 }
    pub fn checked_add(self, o: Duration) -> Option<Duration> { let n = self.nanos + o.nanos; Some(Duration { secs: self.secs.checked_add(o.secs)?.checked_add((n / 1_000_000_000) as u64)?, nanos: n % 1_000_000_000 }) }
    pub fn checked_sub(self, o: Duration) -> Option<Duration> { let (s, n) = if self.nanos >= o.nanos { (0, self.nanos - o.nanos) } else { (1, self.nanos + 1_000_000_000 - o.nanos) }; Some(Duration { secs: self.secs.checked_sub(o.secs)?.checked_sub(s)?, nanos: n }) }
    pub fn saturating_sub(self, o: Duration) -> Duration { self.checked_sub(o).unwrap_or(Duration::ZERO) }
}
impl Add for Duration { type Output = Duration; fn add(self, o: Duration) -> Duration { self.checked_add(o).expect("overflow when adding durations") } }
impl Sub for Duration { type Output = Duration; fn sub(self, o: Duration) -> Duration { self.checked_sub(o).expect("overflow when subtracting durations") } }
impl fmt::Debug for Duration { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    let (whole, rest, places, unit) = if self.secs > 0 { (self.secs, self.nanos, 9, "s") } else if self.nanos >= 1_000_000 { ((self.nanos / 1_000_000) as u64, self.nanos % 1_000_000, 6, "ms") } else if self.nanos >= 1000 { ((self.nanos / 1000) as u64, self.nanos % 1000, 3, "µs") } else { (self.nanos as u64, 0, 0, "ns") };
    if let Some(n) = f.precision() { return write!(f, "{:.*}{unit}", n, whole as f64 + rest as f64 / 10f64.powi(places)) }
    if rest == 0 { return write!(f, "{whole}{unit}") }
    let t = format!("{:0w$}", rest, w = places as usize);
    write!(f, "{whole}.{}{unit}", t.trim_end_matches('0'))
} }
/// A moment on Linux, by a clock that only goes forward.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Instant(Duration);
impl Instant {
    pub fn now() -> Instant { let mut t = [0u64; 2]; unsafe { crate::arch::x86_syscall(228, 1, &raw mut t as usize as u64, 0, 0, 0, 0); } Instant(Duration::new(t[0], t[1] as u32)) }
    pub fn elapsed(&self) -> Duration { Instant::now().0.saturating_sub(self.0) }
    pub fn duration_since(&self, o: Instant) -> Duration { self.0.saturating_sub(o.0) }
}
impl Sub for Instant { type Output = Duration; fn sub(self, o: Instant) -> Duration { self.duration_since(o) } }
impl Add<Duration> for Instant { type Output = Instant; fn add(self, d: Duration) -> Instant { Instant(self.0 + d) } }
impl Mul<u32> for Duration { type Output = Duration; fn mul(self, n: u32) -> Duration { let all = self.nanos as u64 * n as u64; Duration { secs: self.secs.checked_mul(n as u64).and_then(|s| s.checked_add(all / 1_000_000_000)).expect("overflow when multiplying duration by scalar"), nanos: (all % 1_000_000_000) as u32 } } }
impl Div<u32> for Duration { type Output = Duration; fn div(self, n: u32) -> Duration { let rest = (self.secs % n as u64) * 1_000_000_000 + self.nanos as u64; Duration::new(self.secs / n as u64, 0) + Duration::from_nanos(rest / n as u64) } }
impl AddAssign for Duration { fn add_assign(&mut self, o: Duration) { *self = *self + o; } }
impl SubAssign for Duration { fn sub_assign(&mut self, o: Duration) { *self = *self - o; } }
