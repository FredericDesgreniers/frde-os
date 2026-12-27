/// A number on its way somewhere, in 1/256.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ease {
    at: i64,
    to: i64,
}

impl Ease {
    pub fn rest(v: i32) -> Ease {
        Ease { at: (v as i64) << 8, to: (v as i64) << 8 }
    }
    pub fn get(&self) -> i32 {
        ((self.at + 128) >> 8) as i32
    }
    pub fn aim(&mut self, to: i32) {
        self.to = (to as i64) << 8;
    }
    pub fn target(&self) -> i32 {
        (self.to >> 8) as i32
    }
    pub fn clamp(&mut self, low: i32, high: i32) {
        self.at = self.at.clamp((low as i64) << 8, (high as i64) << 8);
        self.to = self.to.clamp((low as i64) << 8, (high as i64) << 8);
    }
    /// Move `ms` milliseconds closer. About two thirds of the way takes `pace`.
    /// True if it moved.
    pub fn step(&mut self, ms: u64, pace: i64) -> bool {
        let left = self.to - self.at;
        let ms = ms.min(100) as i64;
        // The last bit moves at a steady speed, so that it doesn't creep.
        let step = (left.abs() / (ms + pace) * ms).max(ms * 24).min(left.abs());
        self.at += step * left.signum();
        left != 0
    }
}
