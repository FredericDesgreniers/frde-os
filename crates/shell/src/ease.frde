/// A number on its way somewhere, in 1/65536.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ease {
    at: i64,
    to: i64,
    /// How far it goes in a millisecond.
    speed: i64,
}

impl Ease {
    pub fn rest(v: i32) -> Ease {
        Ease { at: (v as i64) << 16, to: (v as i64) << 16, speed: 0 }
    }
    pub fn get(&self) -> i32 {
        ((self.at + 32768) >> 16) as i32
    }
    pub fn aim(&mut self, to: i32) {
        self.to = (to as i64) << 16;
    }
    pub fn target(&self) -> i32 {
        (self.to >> 16) as i32
    }
    pub fn clamp(&mut self, low: i32, high: i32) {
        self.at = self.at.clamp((low as i64) << 16, (high as i64) << 16);
        self.to = self.to.clamp((low as i64) << 16, (high as i64) << 16);
    }
    /// Be there already.
    pub fn arrive(&mut self) -> bool {
        let moved = self.at != self.to;
        (self.at, self.speed) = (self.to, 0);
        moved
    }
    /// Go there at once, by this much, as what a finger holds does.
    pub fn push(&mut self, by: i32) {
        let by = (by as i64) << 16;
        (self.at, self.to) = (self.at + by, self.to + by);
    }

    /// Move `ms` milliseconds closer, fast at first and then ever slower. About two
    /// thirds of the way takes `pace`. For what answers a hand or fades away.
    /// True if it moved.
    pub fn step(&mut self, ms: u64, pace: i64) -> bool {
        let left = self.to - self.at;
        let ms = ms.min(100) as i64;
        // The last bit moves at a steady speed, so that it doesn't creep.
        let step = (left.abs() / (ms + pace) * ms).max(ms * 24 * 256).min(left.abs());
        self.at += step * left.signum();
        left != 0
    }

    /// The same as a spring that never swings past its end: it sets off gently, and when
    /// it's sent somewhere else on the way, it turns without a jolt. For what has a weight.
    pub fn spring(&mut self, ms: u64, pace: i64) -> bool {
        const ONE: i64 = 1 << 16;
        let left = self.to - self.at;
        if left == 0 {
            self.speed = 0;
            return false;
        }
        let ms = ms.min(100) as i64;
        // A critically damped spring, solved over the whole step, so any step is a stable one.
        let stiff = ONE * 3 / (2 * pace.max(1));
        let x = stiff * ms;
        let part = |a: i64, b: i64| (a * b) >> 16;
        let squared = part(x, x);
        let decay = ONE * ONE / (ONE + x + part(squared, 31457) + part(part(squared, x), 15401));
        let off = -left;
        let pull = self.speed + part(stiff, off);
        self.speed = part(self.speed - part(stiff, pull * ms), decay);
        let next = self.to + part(off + pull * ms, decay);
        // It's there once nobody could see the rest, or when rounding brings it past its end.
        let passed = (self.to - next).signum() != left.signum();
        if passed || (self.to - next).abs() < ONE / 4 && self.speed.abs() < ONE / 64 {
            (self.at, self.speed) = (self.to, 0);
        } else {
            self.at = next;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However long a picture takes, and wherever it goes: it arrives, in time, and never beyond.
    #[test]
    fn a_spring_arrives_and_never_passes_its_end() {
        for ms in [1, 8, 16, 33, 100, 5000] {
            for to in [-4000, -1, 1, 256, 5000] {
                let (mut e, mut last, mut time) = (Ease::rest(0), 0, 0);
                e.aim(to);
                while e.spring(ms, 70) {
                    let now = e.get();
                    assert!((now - last) * to.signum() >= 0 && now.abs() <= to.abs(), "{ms} ms to {to}: {last}, {now}");
                    (last, time) = (now, time + ms.min(100));
                    assert!(time < 1500, "{ms} ms to {to}: still at {now}");
                }
                assert_eq!(e.get(), to);
            }
        }
    }

    #[test]
    fn a_spring_sets_off_gently_and_turns_without_a_jolt() {
        let mut e = Ease::rest(0);
        e.aim(1000);
        let mut at = [0; 40];
        for (i, a) in at.iter_mut().enumerate() {
            if i == 8 {
                e.aim(0);
            }
            e.spring(8, 70);
            *a = e.get();
        }
        assert!(at[0] < at[1] - at[0], "{at:?}");
        // It still goes on a little before it turns.
        assert!(at[8] > at[7] && at[39] < at[20], "{at:?}");
        assert!(at.windows(3).all(|w| (w[2] - 2 * w[1] + w[0]).abs() < 60), "{at:?}");
    }
}
