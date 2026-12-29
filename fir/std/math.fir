//! Powers, logarithms and angles.
//!
//! What is between the lines below comes from musl and FreeBSD by way of rust-lang/libm (MIT license):
//! Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Developed at SunPro, a Sun
//! Microsystems, Inc. business. Permission to use, copy, modify, and distribute this software is
//! freely granted, provided that this notice is preserved.
use crate::intrinsics as i_;
fn fabs(x: f64) -> f64 { x.abs() }
fn sqrt(x: f64) -> f64 { x.sqrt() }
fn floor(x: f64) -> f64 { x.floor() }
fn get_high_word(x: f64) -> u32 { (x.to_bits() >> 32) as u32 }
fn get_low_word(x: f64) -> u32 { x.to_bits() as u32 }
fn with_set_high_word(f: f64, hi: u32) -> f64 { f64::from_bits(f.to_bits() & 0xffff_ffff | (hi as u64) << 32) }
fn with_set_low_word(f: f64, lo: u32) -> f64 { f64::from_bits(f.to_bits() & 0xffff_ffff_0000_0000 | lo as u64) }
fn scalbn(mut x: f64, mut n: i32) -> f64 {
    let two = |e: i32| f64::from_bits(((e + 1023) as u64) << 52);
    let mut steps = 0;
    while n > 1023 && steps < 2 { x *= two(1023); n -= 1023; steps += 1; }
    // Without letting it lose digits more than once.
    while n < -1022 && steps < 2 { x *= two(-969); n += 969; steps += 1; }
    x * two(n.clamp(-1022, 1023))
}
macro_rules! force_eval { ($e:expr) => { let _ = $e; } }
macro_rules! i { ($a:expr, $i:expr) => { $a[$i] }; ($a:expr, $i:expr, = , $r:expr) => { $a[$i] = $r; }; ($a:expr, $i:expr, += , $r:expr) => { $a[$i] += $r; }; ($a:expr, $i:expr, -= , $r:expr) => { $a[$i] -= $r; }; ($a:expr, $i:expr, &= , $r:expr) => { $a[$i] &= $r; }; ($a:expr, $i:expr, == , $r:expr) => { $a[$i] == $r }; }

/// `a * b + c`, rounded once: the parts that are lost on the way are kept and added back.
pub fn fma(a: f64, b: f64, c: f64) -> f64 {
    if !(a * b + c).is_finite() || a * b == 0.0 { return a * b + c }
    let sum = |a: f64, b: f64| { let s = a + b; let t = s - a; (s, (a - (s - t)) + (b - t)) };
    let half = |a: f64| { let t = a * 134217729.0; let h = t - (t - a); (h, a - h) };
    let p = a * b;
    let ((ah, al), (bh, bl)) = (half(a), half(b));
    let e = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    let (th, tl) = sum(c, e);
    let (vh, vl) = sum(p, th);
    let (z, lost) = sum(tl, vl);
    // An odd last digit stands for everything below it.
    let z = if lost != 0.0 && z.to_bits() & 1 == 0 { f64::from_bits(if (lost > 0.0) == (z > 0.0) { z.to_bits() + 1 } else { z.to_bits() - 1 }) } else { z };
    vh + z
}
pub fn fmaf(a: f32, b: f32, c: f32) -> f32 {
    let p = a as f64 * b as f64;
    let s = p + c as f64;
    let t = s - p;
    let lost = (p - (s - t)) + (c as f64 - t);
    if lost != 0.0 && s.is_finite() && s.to_bits() & 1 == 0 { return f64::from_bits(if (lost > 0.0) == (s > 0.0) { s.to_bits() + 1 } else { s.to_bits() - 1 }) as f32 }
    s as f32
}

// ----------------------------------------------------------------------------------------------
mod m_pow {
    use super::*;
    const BP: [f64; 2] = [1.0, 1.5];
    const DP_H: [f64; 2] = [0.0, 5.84962487220764160156e-01];
    const DP_L: [f64; 2] = [0.0, 1.35003920212974897128e-08];
    const TWO53: f64 = 9007199254740992.0;
    const HUGE: f64 = 1.0e300;
    const TINY: f64 = 1.0e-300;
    const L1: f64 = 5.99999999999994648725e-01;
    const L2: f64 = 4.28571428578550184252e-01;
    const L3: f64 = 3.33333329818377432918e-01;
    const L4: f64 = 2.72728123808534006489e-01;
    const L5: f64 = 2.30660745775561754067e-01;
    const L6: f64 = 2.06975017800338417784e-01;
    const P1: f64 = 1.66666666666666019037e-01;
    const P2: f64 = -2.77777777770155933842e-03;
    const P3: f64 = 6.61375632143793436117e-05;
    const P4: f64 = -1.65339022054652515390e-06;
    const P5: f64 = 4.13813679705723846039e-08;
    const LG2: f64 = 6.93147180559945286227e-01;
    const LG2_H: f64 = 6.93147182464599609375e-01;
    const LG2_L: f64 = -1.90465429995776804525e-09;
    const OVT: f64 = 8.0085662595372944372e-017;
    const CP: f64 = 9.61796693925975554329e-01;
    const CP_H: f64 = 9.61796700954437255859e-01;
    const CP_L: f64 = -7.02846165095275826516e-09;
    const IVLN2: f64 = 1.44269504088896338700e+00;
    const IVLN2_H: f64 = 1.44269502162933349609e+00;
    const IVLN2_L: f64 = 1.92596299112661746887e-08;
    pub fn pow(x: f64, y: f64) -> f64 {
        let t1: f64;
        let t2: f64;
        let (hx, lx): (i32, u32) = ((x.to_bits() >> 32) as i32, x.to_bits() as u32);
        let (hy, ly): (i32, u32) = ((y.to_bits() >> 32) as i32, y.to_bits() as u32);
        let mut ix: i32 = hx & 0x7fffffff_i32;
        let iy: i32 = hy & 0x7fffffff_i32;
        if ((iy as u32) | ly) == 0 {
            return 1.0;
        }
        if hx == 0x3ff00000 && lx == 0 {
            return 1.0;
        }
        if ix > 0x7ff00000
            || (ix == 0x7ff00000 && lx != 0)
            || iy > 0x7ff00000
            || (iy == 0x7ff00000 && ly != 0)
        {
            return x + y;
        }
        let mut yisint: i32 = 0;
        let mut k: i32;
        let mut j: i32;
        if hx < 0 {
            if iy >= 0x43400000 {
                yisint = 2;
            } else if iy >= 0x3ff00000 {
                k = (iy >> 20) - 0x3ff;
                if k > 20 {
                    j = (ly >> (52 - k)) as i32;
                    if (j << (52 - k)) == (ly as i32) {
                        yisint = 2 - (j & 1);
                    }
                } else if ly == 0 {
                    j = iy >> (20 - k);
                    if (j << (20 - k)) == iy {
                        yisint = 2 - (j & 1);
                    }
                }
            }
        }
        if ly == 0 {
            if iy == 0x7ff00000 {
                return if ((ix - 0x3ff00000) | (lx as i32)) == 0 {
                    1.0
                } else if ix >= 0x3ff00000 {
                    if hy >= 0 { y } else { 0.0 }
                } else {
                    if hy >= 0 { 0.0 } else { -y }
                };
            }
            if iy == 0x3ff00000 {
                return if hy >= 0 { x } else { 1.0 / x };
            }
            if hy == 0x40000000 {
                return x * x;
            }
            if hy == 0x3fe00000 {
                if hx >= 0 {
                    return sqrt(x);
                }
            }
        }
        let mut ax: f64 = fabs(x);
        if lx == 0 {
            if ix == 0x7ff00000 || ix == 0 || ix == 0x3ff00000 {
                let mut z: f64 = ax;
                if hy < 0 {
                    z = 1.0 / z;
                }
                if hx < 0 {
                    if ((ix - 0x3ff00000) | yisint) == 0 {
                        z = (z - z) / (z - z);
                    } else if yisint == 1 {
                        z = -z;
                    }
                }
                return z;
            }
        }
        let mut s: f64 = 1.0;
        if hx < 0 {
            if yisint == 0 {
                return (x - x) / (x - x);
            }
            if yisint == 1 {
                s = -1.0;
            }
        }
        if iy > 0x41e00000 {
            if iy > 0x43f00000 {
                if ix <= 0x3fefffff {
                    return if hy < 0 { HUGE * HUGE } else { TINY * TINY };
                }
                if ix >= 0x3ff00000 {
                    return if hy > 0 { HUGE * HUGE } else { TINY * TINY };
                }
            }
            if ix < 0x3fefffff {
                return if hy < 0 {
                    s * HUGE * HUGE
                } else {
                    s * TINY * TINY
                };
            }
            if ix > 0x3ff00000 {
                return if hy > 0 {
                    s * HUGE * HUGE
                } else {
                    s * TINY * TINY
                };
            }
            let t: f64 = ax - 1.0;
            let w: f64 = (t * t) * (0.5 - t * (0.3333333333333333333333 - t * 0.25));
            let u: f64 = IVLN2_H * t;
            let v: f64 = t * IVLN2_L - w * IVLN2;
            t1 = with_set_low_word(u + v, 0);
            t2 = v - (t1 - u);
        } else {
            let mut n: i32 = 0;
            if ix < 0x00100000 {
                ax *= TWO53;
                n -= 53;
                ix = get_high_word(ax) as i32;
            }
            n += (ix >> 20) - 0x3ff;
            j = ix & 0x000fffff;
            let k: i32;
            ix = j | 0x3ff00000;
            if j <= 0x3988E {
                k = 0;
            } else if j < 0xBB67A {
                k = 1;
            } else {
                k = 0;
                n += 1;
                ix -= 0x00100000;
            }
            ax = with_set_high_word(ax, ix as u32);
            let u: f64 = ax - i!(BP, k as usize);
            let v: f64 = 1.0 / (ax + i!(BP, k as usize));
            let ss: f64 = u * v;
            let s_h = with_set_low_word(ss, 0);
            let t_h: f64 = with_set_high_word(
                0.0,
                ((ix as u32 >> 1) | 0x20000000) + 0x00080000 + ((k as u32) << 18),
            );
            let t_l: f64 = ax - (t_h - i!(BP, k as usize));
            let s_l: f64 = v * ((u - s_h * t_h) - s_h * t_l);
            let s2: f64 = ss * ss;
            let mut r: f64 = s2 * s2 * (L1 + s2 * (L2 + s2 * (L3 + s2 * (L4 + s2 * (L5 + s2 * L6)))));
            r += s_l * (s_h + ss);
            let s2: f64 = s_h * s_h;
            let t_h: f64 = with_set_low_word(3.0 + s2 + r, 0);
            let t_l: f64 = r - ((t_h - 3.0) - s2);
            let u: f64 = s_h * t_h;
            let v: f64 = s_l * t_h + t_l * ss;
            let p_h: f64 = with_set_low_word(u + v, 0);
            let p_l = v - (p_h - u);
            let z_h: f64 = CP_H * p_h;
            let z_l: f64 = CP_L * p_h + p_l * CP + i!(DP_L, k as usize);
            let t: f64 = n as f64;
            t1 = with_set_low_word(((z_h + z_l) + i!(DP_H, k as usize)) + t, 0);
            t2 = z_l - (((t1 - t) - i!(DP_H, k as usize)) - z_h);
        }
        let y1: f64 = with_set_low_word(y, 0);
        let p_l: f64 = (y - y1) * t1 + y * t2;
        let mut p_h: f64 = y1 * t1;
        let z: f64 = p_l + p_h;
        let mut j: i32 = (z.to_bits() >> 32) as i32;
        let i: i32 = z.to_bits() as i32;
        if j >= 0x40900000 {
            if (j - 0x40900000) | i != 0 {
                return s * HUGE * HUGE;
            }
            if p_l + OVT > z - p_h {
                return s * HUGE * HUGE;
            }
        } else if (j & 0x7fffffff) >= 0x4090cc00 {
            if (((j as u32) - 0xc090cc00) | (i as u32)) != 0 {
                return s * TINY * TINY;
            }
            if p_l <= z - p_h {
                return s * TINY * TINY;
            }
        }
        let i: i32 = j & 0x7fffffff_i32;
        k = (i >> 20) - 0x3ff;
        let mut n: i32 = 0;
        if i > 0x3fe00000 {
            n = j + (0x00100000 >> (k + 1));
            k = ((n & 0x7fffffff) >> 20) - 0x3ff;
            let t: f64 = with_set_high_word(0.0, (n & !(0x000fffff >> k)) as u32);
            n = ((n & 0x000fffff) | 0x00100000) >> (20 - k);
            if j < 0 {
                n = -n;
            }
            p_h -= t;
        }
        let t: f64 = with_set_low_word(p_l + p_h, 0);
        let u: f64 = t * LG2_H;
        let v: f64 = (p_l - (t - p_h)) * LG2 + t * LG2_L;
        let mut z: f64 = u + v;
        let w: f64 = v - (z - u);
        let t: f64 = z * z;
        let t1: f64 = z - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
        let r: f64 = (z * t1) / (t1 - 2.0) - (w + z * w);
        z = 1.0 - (r - z);
        j = get_high_word(z) as i32;
        j += n << 20;
        if (j >> 20) <= 0 {
            z = scalbn(z, n);
        } else {
            z = with_set_high_word(z, j as u32);
        }
        s * z
    }
}
pub use m_pow::pow;
mod m_exp {
    use super::*;
    const HALF: [f64; 2] = [0.5, -0.5];
    const LN2HI: f64 = 6.93147180369123816490e-01;
    const LN2LO: f64 = 1.90821492927058770002e-10;
    const INVLN2: f64 = 1.44269504088896338700e+00;
    const P1: f64 = 1.66666666666666019037e-01;
    const P2: f64 = -2.77777777770155933842e-03;
    const P3: f64 = 6.61375632143793436117e-05;
    const P4: f64 = -1.65339022054652515390e-06;
    const P5: f64 = 4.13813679705723846039e-08;
    pub fn exp(mut x: f64) -> f64 {
        let x1p1023 = f64::from_bits(0x7fe0000000000000);
        let x1p_149 = f64::from_bits(0x36a0000000000000);
        let hi: f64;
        let lo: f64;
        let c: f64;
        let xx: f64;
        let y: f64;
        let k: i32;
        let sign: i32;
        let mut hx: u32;
        hx = (x.to_bits() >> 32) as u32;
        sign = (hx >> 31) as i32;
        hx &= 0x7fffffff;
        if hx >= 0x4086232b {
            if x.is_nan() {
                return x;
            }
            if x > 709.782712893383973096 {
                x *= x1p1023;
                return x;
            }
            if x < -708.39641853226410622 {
                force_eval!((-x1p_149 / x) as f32);
                if x < -745.13321910194110842 {
                    return 0.;
                }
            }
        }
        if hx > 0x3fd62e42 {
            if hx >= 0x3ff0a2b2 {
                k = (INVLN2 * x + i!(HALF, sign as usize)) as i32;
            } else {
                k = 1 - sign - sign;
            }
            hi = x - k as f64 * LN2HI;
            lo = k as f64 * LN2LO;
            x = hi - lo;
        } else if hx > 0x3e300000 {
            k = 0;
            hi = x;
            lo = 0.;
        } else {
            force_eval!(x1p1023 + x);
            return 1. + x;
        }
        xx = x * x;
        c = x - xx * (P1 + xx * (P2 + xx * (P3 + xx * (P4 + xx * P5))));
        y = 1. + (x * c / (2. - c) - lo + hi);
        if k == 0 { y } else { scalbn(y, k) }
    }
}
pub use m_exp::exp;
mod m_log {
    use super::*;
    const LN2_HI: f64 = 6.93147180369123816490e-01;
    const LN2_LO: f64 = 1.90821492927058770002e-10;
    const LG1: f64 = 6.666666666666735130e-01;
    const LG2: f64 = 3.999999999940941908e-01;
    const LG3: f64 = 2.857142874366239149e-01;
    const LG4: f64 = 2.222219843214978396e-01;
    const LG5: f64 = 1.818357216161805012e-01;
    const LG6: f64 = 1.531383769920937332e-01;
    const LG7: f64 = 1.479819860511658591e-01;
    pub fn log(mut x: f64) -> f64 {
        let x1p54 = f64::from_bits(0x4350000000000000);
        let mut ui = x.to_bits();
        let mut hx: u32 = (ui >> 32) as u32;
        let mut k: i32 = 0;
        if (hx < 0x00100000) || ((hx >> 31) != 0) {
            if ui << 1 == 0 {
                return -1. / (x * x);
            }
            if hx >> 31 != 0 {
                return (x - x) / 0.0;
            }
            k -= 54;
            x *= x1p54;
            ui = x.to_bits();
            hx = (ui >> 32) as u32;
        } else if hx >= 0x7ff00000 {
            return x;
        } else if hx == 0x3ff00000 && ui << 32 == 0 {
            return 0.;
        }
        hx += 0x3ff00000 - 0x3fe6a09e;
        k += ((hx >> 20) as i32) - 0x3ff;
        hx = (hx & 0x000fffff) + 0x3fe6a09e;
        ui = ((hx as u64) << 32) | (ui & 0xffffffff);
        x = f64::from_bits(ui);
        let f: f64 = x - 1.0;
        let hfsq: f64 = 0.5 * f * f;
        let s: f64 = f / (2.0 + f);
        let z: f64 = s * s;
        let w: f64 = z * z;
        let t1: f64 = w * (LG2 + w * (LG4 + w * LG6));
        let t2: f64 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
        let r: f64 = t2 + t1;
        let dk: f64 = k as f64;
        s * (hfsq + r) + dk * LN2_LO - hfsq + f + dk * LN2_HI
    }
}
pub use m_log::log;
mod m_log2 {
    use super::*;
    const IVLN2HI: f64 = 1.44269504072144627571e+00;
    const IVLN2LO: f64 = 1.67517131648865118353e-10;
    const LG1: f64 = 6.666666666666735130e-01;
    const LG2: f64 = 3.999999999940941908e-01;
    const LG3: f64 = 2.857142874366239149e-01;
    const LG4: f64 = 2.222219843214978396e-01;
    const LG5: f64 = 1.818357216161805012e-01;
    const LG6: f64 = 1.531383769920937332e-01;
    const LG7: f64 = 1.479819860511658591e-01;
    pub fn log2(mut x: f64) -> f64 {
        let x1p54 = f64::from_bits(0x4350000000000000);
        let mut ui: u64 = x.to_bits();
        let hfsq: f64;
        let f: f64;
        let s: f64;
        let z: f64;
        let r: f64;
        let mut w: f64;
        let t1: f64;
        let t2: f64;
        let y: f64;
        let mut hi: f64;
        let lo: f64;
        let mut val_hi: f64;
        let mut val_lo: f64;
        let mut hx: u32;
        let mut k: i32;
        hx = (ui >> 32) as u32;
        k = 0;
        if hx < 0x00100000 || (hx >> 31) > 0 {
            if ui << 1 == 0 {
                return -1. / (x * x);
            }
            if (hx >> 31) > 0 {
                return (x - x) / 0.0;
            }
            k -= 54;
            x *= x1p54;
            ui = x.to_bits();
            hx = (ui >> 32) as u32;
        } else if hx >= 0x7ff00000 {
            return x;
        } else if hx == 0x3ff00000 && ui << 32 == 0 {
            return 0.;
        }
        hx += 0x3ff00000 - 0x3fe6a09e;
        k += (hx >> 20) as i32 - 0x3ff;
        hx = (hx & 0x000fffff) + 0x3fe6a09e;
        ui = ((hx as u64) << 32) | (ui & 0xffffffff);
        x = f64::from_bits(ui);
        f = x - 1.0;
        hfsq = 0.5 * f * f;
        s = f / (2.0 + f);
        z = s * s;
        w = z * z;
        t1 = w * (LG2 + w * (LG4 + w * LG6));
        t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
        r = t2 + t1;
        hi = f - hfsq;
        ui = hi.to_bits();
        ui &= (-1i64 as u64) << 32;
        hi = f64::from_bits(ui);
        lo = f - hi - hfsq + s * (hfsq + r);
        val_hi = hi * IVLN2HI;
        val_lo = (lo + hi) * IVLN2LO + lo * IVLN2HI;
        y = k.into();
        w = y + val_hi;
        val_lo += (y - w) + val_hi;
        val_hi = w;
        val_lo + val_hi
    }
}
pub use m_log2::log2;
mod m_log10 {
    use super::*;
    const IVLN10HI: f64 = 4.34294481878168880939e-01;
    const IVLN10LO: f64 = 2.50829467116452752298e-11;
    const LOG10_2HI: f64 = 3.01029995663611771306e-01;
    const LOG10_2LO: f64 = 3.69423907715893078616e-13;
    const LG1: f64 = 6.666666666666735130e-01;
    const LG2: f64 = 3.999999999940941908e-01;
    const LG3: f64 = 2.857142874366239149e-01;
    const LG4: f64 = 2.222219843214978396e-01;
    const LG5: f64 = 1.818357216161805012e-01;
    const LG6: f64 = 1.531383769920937332e-01;
    const LG7: f64 = 1.479819860511658591e-01;
    pub fn log10(mut x: f64) -> f64 {
        let x1p54 = f64::from_bits(0x4350000000000000);
        let mut ui: u64 = x.to_bits();
        let hfsq: f64;
        let f: f64;
        let s: f64;
        let z: f64;
        let r: f64;
        let mut w: f64;
        let t1: f64;
        let t2: f64;
        let dk: f64;
        let y: f64;
        let mut hi: f64;
        let lo: f64;
        let mut val_hi: f64;
        let mut val_lo: f64;
        let mut hx: u32;
        let mut k: i32;
        hx = (ui >> 32) as u32;
        k = 0;
        if hx < 0x00100000 || (hx >> 31) > 0 {
            if ui << 1 == 0 {
                return -1. / (x * x);
            }
            if (hx >> 31) > 0 {
                return (x - x) / 0.0;
            }
            k -= 54;
            x *= x1p54;
            ui = x.to_bits();
            hx = (ui >> 32) as u32;
        } else if hx >= 0x7ff00000 {
            return x;
        } else if hx == 0x3ff00000 && ui << 32 == 0 {
            return 0.;
        }
        hx += 0x3ff00000 - 0x3fe6a09e;
        k += (hx >> 20) as i32 - 0x3ff;
        hx = (hx & 0x000fffff) + 0x3fe6a09e;
        ui = ((hx as u64) << 32) | (ui & 0xffffffff);
        x = f64::from_bits(ui);
        f = x - 1.0;
        hfsq = 0.5 * f * f;
        s = f / (2.0 + f);
        z = s * s;
        w = z * z;
        t1 = w * (LG2 + w * (LG4 + w * LG6));
        t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
        r = t2 + t1;
        hi = f - hfsq;
        ui = hi.to_bits();
        ui &= (-1i64 as u64) << 32;
        hi = f64::from_bits(ui);
        lo = f - hi - hfsq + s * (hfsq + r);
        val_hi = hi * IVLN10HI;
        dk = k as f64;
        y = dk * LOG10_2HI;
        val_lo = dk * LOG10_2LO + (lo + hi) * IVLN10LO + lo * IVLN10HI;
        w = y + val_hi;
        val_lo += (y - w) + val_hi;
        val_hi = w;
        val_lo + val_hi
    }
}
pub use m_log10::log10;
mod m_k_sin {
    use super::*;
    const S1: f64 = -1.66666666666666324348e-01;
    const S2: f64 = 8.33333333332248946124e-03;
    const S3: f64 = -1.98412698298579493134e-04;
    const S4: f64 = 2.75573137070700676789e-06;
    const S5: f64 = -2.50507602534068634195e-08;
    const S6: f64 = 1.58969099521155010221e-10;
    pub(crate) fn k_sin(x: f64, y: f64, iy: i32) -> f64 {
        let z = x * x;
        let w = z * z;
        let r = S2 + z * (S3 + z * S4) + z * w * (S5 + z * S6);
        let v = z * x;
        if iy == 0 {
            x + v * (S1 + z * r)
        } else {
            x - ((z * (0.5 * y - v * r) - y) - v * S1)
        }
    }
}
pub use m_k_sin::k_sin;
mod m_k_cos {
    use super::*;
    const C1: f64 = 4.16666666666666019037e-02;
    const C2: f64 = -1.38888888888741095749e-03;
    const C3: f64 = 2.48015872894767294178e-05;
    const C4: f64 = -2.75573143513906633035e-07;
    const C5: f64 = 2.08757232129817482790e-09;
    const C6: f64 = -1.13596475577881948265e-11;
    pub(crate) fn k_cos(x: f64, y: f64) -> f64 {
        let z = x * x;
        let w = z * z;
        let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
        let hz = 0.5 * z;
        let w = 1.0 - hz;
        w + (((1.0 - w) - hz) + (z * r - x * y))
    }
}
pub use m_k_cos::k_cos;
mod m_k_tan {
    use super::*;
    static T: [f64; 13] = [
        3.33333333333334091986e-01,
        1.33333333333201242699e-01,
        5.39682539762260521377e-02,
        2.18694882948595424599e-02,
        8.86323982359930005737e-03,
        3.59207910759131235356e-03,
        1.45620945432529025516e-03,
        5.88041240820264096874e-04,
        2.46463134818469906812e-04,
        7.81794442939557092300e-05,
        7.14072491382608190305e-05,
        -1.85586374855275456654e-05,
        2.59073051863633712884e-05,
    ];
    const PIO4: f64 = 7.85398163397448278999e-01;
    const PIO4_LO: f64 = 3.06161699786838301793e-17;
    pub(crate) fn k_tan(mut x: f64, mut y: f64, odd: i32) -> f64 {
        let hx = (f64::to_bits(x) >> 32) as u32;
        let big = (hx & 0x7fffffff) >= 0x3FE59428;
        if big {
            let sign = hx >> 31;
            if sign != 0 {
                x = -x;
                y = -y;
            }
            x = (PIO4 - x) + (PIO4_LO - y);
            y = 0.0;
        }
        let z = x * x;
        let w = z * z;
        let r = T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * (T[9] + w * T[11]))));
        let v = z * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * (T[10] + w * T[12])))));
        let s = z * x;
        let r = y + z * (s * (r + v) + y) + s * T[0];
        let w = x + r;
        if big {
            let sign = hx >> 31;
            let s = 1.0 - 2.0 * odd as f64;
            let v = s - 2.0 * (x + (r - w * w / (w + s)));
            return if sign != 0 { -v } else { v };
        }
        if odd == 0 {
            return w;
        }
        let w0 = zero_low_word(w);
        let v = r - (w0 - x);
        let a = -1.0 / w;
        let a0 = zero_low_word(a);
        a0 + a * (1.0 + a0 * w0 + a0 * v)
    }
    fn zero_low_word(x: f64) -> f64 {
        f64::from_bits(f64::to_bits(x) & 0xFFFF_FFFF_0000_0000)
    }
}
pub use m_k_tan::k_tan;
mod m_rem_pio2 {
    use super::*;
    const EPS: f64 = 2.2204460492503131e-16;
    const TO_INT: f64 = 1.5 / EPS;
    const INV_PIO2: f64 = 6.36619772367581382433e-01;
    const PIO2_1: f64 = 1.57079632673412561417e+00;
    const PIO2_1T: f64 = 6.07710050650619224932e-11;
    const PIO2_2: f64 = 6.07710050630396597660e-11;
    const PIO2_2T: f64 = 2.02226624879595063154e-21;
    const PIO2_3: f64 = 2.02226624871116645580e-21;
    const PIO2_3T: f64 = 8.47842766036889956997e-32;
    pub(crate) fn rem_pio2(x: f64) -> (i32, f64, f64) {
        let x1p24 = f64::from_bits(0x4170000000000000);
        let sign = (f64::to_bits(x) >> 63) as i32;
        let ix = (f64::to_bits(x) >> 32) as u32 & 0x7fffffff;
        fn medium(x: f64, ix: u32) -> (i32, f64, f64) {
            let tmp = x * INV_PIO2 + TO_INT;
            #[cfg(all(target_arch = "x86", not(target_feature = "sse2")))]
            let tmp = force_eval!(tmp);
            let f_n = tmp - TO_INT;
            let n = f_n as i32;
            let mut r = x - f_n * PIO2_1;
            let mut w = f_n * PIO2_1T;
            let mut y0 = r - w;
            let ui = f64::to_bits(y0);
            let ey = (ui >> 52) as i32 & 0x7ff;
            let ex = (ix >> 20) as i32;
            if ex - ey > 16 {
                let t = r;
                w = f_n * PIO2_2;
                r = t - w;
                w = f_n * PIO2_2T - ((t - r) - w);
                y0 = r - w;
                let ey = (f64::to_bits(y0) >> 52) as i32 & 0x7ff;
                if ex - ey > 49 {
                    let t = r;
                    w = f_n * PIO2_3;
                    r = t - w;
                    w = f_n * PIO2_3T - ((t - r) - w);
                    y0 = r - w;
                }
            }
            let y1 = (r - y0) - w;
            (n, y0, y1)
        }
        if ix <= 0x400f6a7a {
            if (ix & 0xfffff) == 0x921fb {
                return medium(x, ix);
            }
            if ix <= 0x4002d97c {
                if sign == 0 {
                    let z = x - PIO2_1;
                    let y0 = z - PIO2_1T;
                    let y1 = (z - y0) - PIO2_1T;
                    return (1, y0, y1);
                } else {
                    let z = x + PIO2_1;
                    let y0 = z + PIO2_1T;
                    let y1 = (z - y0) + PIO2_1T;
                    return (-1, y0, y1);
                }
            } else if sign == 0 {
                let z = x - 2.0 * PIO2_1;
                let y0 = z - 2.0 * PIO2_1T;
                let y1 = (z - y0) - 2.0 * PIO2_1T;
                return (2, y0, y1);
            } else {
                let z = x + 2.0 * PIO2_1;
                let y0 = z + 2.0 * PIO2_1T;
                let y1 = (z - y0) + 2.0 * PIO2_1T;
                return (-2, y0, y1);
            }
        }
        if ix <= 0x401c463b {
            if ix <= 0x4015fdbc {
                if ix == 0x4012d97c {
                    return medium(x, ix);
                }
                if sign == 0 {
                    let z = x - 3.0 * PIO2_1;
                    let y0 = z - 3.0 * PIO2_1T;
                    let y1 = (z - y0) - 3.0 * PIO2_1T;
                    return (3, y0, y1);
                } else {
                    let z = x + 3.0 * PIO2_1;
                    let y0 = z + 3.0 * PIO2_1T;
                    let y1 = (z - y0) + 3.0 * PIO2_1T;
                    return (-3, y0, y1);
                }
            } else {
                if ix == 0x401921fb {
                    return medium(x, ix);
                }
                if sign == 0 {
                    let z = x - 4.0 * PIO2_1;
                    let y0 = z - 4.0 * PIO2_1T;
                    let y1 = (z - y0) - 4.0 * PIO2_1T;
                    return (4, y0, y1);
                } else {
                    let z = x + 4.0 * PIO2_1;
                    let y0 = z + 4.0 * PIO2_1T;
                    let y1 = (z - y0) + 4.0 * PIO2_1T;
                    return (-4, y0, y1);
                }
            }
        }
        if ix < 0x413921fb {
            return medium(x, ix);
        }
        if ix >= 0x7ff00000 {
            let y0 = x - x;
            let y1 = y0;
            return (0, y0, y1);
        }
        let mut ui = f64::to_bits(x);
        ui &= (!1) >> 12;
        ui |= (0x3ff + 23) << 52;
        let mut z = f64::from_bits(ui);
        let mut tx = [0.0; 3];
        for i in 0..2 {
            i!(tx,i, =, z as i32 as f64);
            z = (z - i!(tx, i)) * x1p24;
        }
        i!(tx,2, =, z);
        let mut i = 2;
        while i != 0 && i!(tx, i) == 0.0 {
            i -= 1;
        }
        let mut ty = [0.0; 3];
        let n = rem_pio2_large(&tx[..=i], &mut ty, ((ix as i32) >> 20) - (0x3ff + 23), 1);
        if sign != 0 {
            return (-n, -i!(ty, 0), -i!(ty, 1));
        }
        (n, i!(ty, 0), i!(ty, 1))
    }
}
pub use m_rem_pio2::rem_pio2;
mod m_rem_pio2_large {
    use super::*;
    const INIT_JK: [usize; 4] = [3, 4, 4, 6];
    #[cfg(any(target_pointer_width = "32", target_pointer_width = "16"))]
    const IPIO2: [i32; 66] = [
        0xA2F983, 0x6E4E44, 0x1529FC, 0x2757D1, 0xF534DD, 0xC0DB62, 0x95993C, 0x439041, 0xFE5163,
        0xABDEBB, 0xC561B7, 0x246E3A, 0x424DD2, 0xE00649, 0x2EEA09, 0xD1921C, 0xFE1DEB, 0x1CB129,
        0xA73EE8, 0x8235F5, 0x2EBB44, 0x84E99C, 0x7026B4, 0x5F7E41, 0x3991D6, 0x398353, 0x39F49C,
        0x845F8B, 0xBDF928, 0x3B1FF8, 0x97FFDE, 0x05980F, 0xEF2F11, 0x8B5A0A, 0x6D1F6D, 0x367ECF,
        0x27CB09, 0xB74F46, 0x3F669E, 0x5FEA2D, 0x7527BA, 0xC7EBE5, 0xF17B3D, 0x0739F7, 0x8A5292,
        0xEA6BFB, 0x5FB11F, 0x8D5D08, 0x560330, 0x46FC7B, 0x6BABF0, 0xCFBC20, 0x9AF436, 0x1DA9E3,
        0x91615E, 0xE61B08, 0x659985, 0x5F14A0, 0x68408D, 0xFFD880, 0x4D7327, 0x310606, 0x1556CA,
        0x73A8C9, 0x60E27B, 0xC08C6B,
    ];
    #[cfg(target_pointer_width = "64")]
    const IPIO2: [i32; 690] = [
        0xA2F983, 0x6E4E44, 0x1529FC, 0x2757D1, 0xF534DD, 0xC0DB62, 0x95993C, 0x439041, 0xFE5163,
        0xABDEBB, 0xC561B7, 0x246E3A, 0x424DD2, 0xE00649, 0x2EEA09, 0xD1921C, 0xFE1DEB, 0x1CB129,
        0xA73EE8, 0x8235F5, 0x2EBB44, 0x84E99C, 0x7026B4, 0x5F7E41, 0x3991D6, 0x398353, 0x39F49C,
        0x845F8B, 0xBDF928, 0x3B1FF8, 0x97FFDE, 0x05980F, 0xEF2F11, 0x8B5A0A, 0x6D1F6D, 0x367ECF,
        0x27CB09, 0xB74F46, 0x3F669E, 0x5FEA2D, 0x7527BA, 0xC7EBE5, 0xF17B3D, 0x0739F7, 0x8A5292,
        0xEA6BFB, 0x5FB11F, 0x8D5D08, 0x560330, 0x46FC7B, 0x6BABF0, 0xCFBC20, 0x9AF436, 0x1DA9E3,
        0x91615E, 0xE61B08, 0x659985, 0x5F14A0, 0x68408D, 0xFFD880, 0x4D7327, 0x310606, 0x1556CA,
        0x73A8C9, 0x60E27B, 0xC08C6B, 0x47C419, 0xC367CD, 0xDCE809, 0x2A8359, 0xC4768B, 0x961CA6,
        0xDDAF44, 0xD15719, 0x053EA5, 0xFF0705, 0x3F7E33, 0xE832C2, 0xDE4F98, 0x327DBB, 0xC33D26,
        0xEF6B1E, 0x5EF89F, 0x3A1F35, 0xCAF27F, 0x1D87F1, 0x21907C, 0x7C246A, 0xFA6ED5, 0x772D30,
        0x433B15, 0xC614B5, 0x9D19C3, 0xC2C4AD, 0x414D2C, 0x5D000C, 0x467D86, 0x2D71E3, 0x9AC69B,
        0x006233, 0x7CD2B4, 0x97A7B4, 0xD55537, 0xF63ED7, 0x1810A3, 0xFC764D, 0x2A9D64, 0xABD770,
        0xF87C63, 0x57B07A, 0xE71517, 0x5649C0, 0xD9D63B, 0x3884A7, 0xCB2324, 0x778AD6, 0x23545A,
        0xB91F00, 0x1B0AF1, 0xDFCE19, 0xFF319F, 0x6A1E66, 0x615799, 0x47FBAC, 0xD87F7E, 0xB76522,
        0x89E832, 0x60BFE6, 0xCDC4EF, 0x09366C, 0xD43F5D, 0xD7DE16, 0xDE3B58, 0x929BDE, 0x2822D2,
        0xE88628, 0x4D58E2, 0x32CAC6, 0x16E308, 0xCB7DE0, 0x50C017, 0xA71DF3, 0x5BE018, 0x34132E,
        0x621283, 0x014883, 0x5B8EF5, 0x7FB0AD, 0xF2E91E, 0x434A48, 0xD36710, 0xD8DDAA, 0x425FAE,
        0xCE616A, 0xA4280A, 0xB499D3, 0xF2A606, 0x7F775C, 0x83C2A3, 0x883C61, 0x78738A, 0x5A8CAF,
        0xBDD76F, 0x63A62D, 0xCBBFF4, 0xEF818D, 0x67C126, 0x45CA55, 0x36D9CA, 0xD2A828, 0x8D61C2,
        0x77C912, 0x142604, 0x9B4612, 0xC459C4, 0x44C5C8, 0x91B24D, 0xF31700, 0xAD43D4, 0xE54929,
        0x10D5FD, 0xFCBE00, 0xCC941E, 0xEECE70, 0xF53E13, 0x80F1EC, 0xC3E7B3, 0x28F8C7, 0x940593,
        0x3E71C1, 0xB3092E, 0xF3450B, 0x9C1288, 0x7B20AB, 0x9FB52E, 0xC29247, 0x2F327B, 0x6D550C,
        0x90A772, 0x1FE76B, 0x96CB31, 0x4A1679, 0xE27941, 0x89DFF4, 0x9794E8, 0x84E6E2, 0x973199,
        0x6BED88, 0x365F5F, 0x0EFDBB, 0xB49A48, 0x6CA467, 0x427271, 0x325D8D, 0xB8159F, 0x09E5BC,
        0x25318D, 0x3974F7, 0x1C0530, 0x010C0D, 0x68084B, 0x58EE2C, 0x90AA47, 0x02E774, 0x24D6BD,
        0xA67DF7, 0x72486E, 0xEF169F, 0xA6948E, 0xF691B4, 0x5153D1, 0xF20ACF, 0x339820, 0x7E4BF5,
        0x6863B2, 0x5F3EDD, 0x035D40, 0x7F8985, 0x295255, 0xC06437, 0x10D86D, 0x324832, 0x754C5B,
        0xD4714E, 0x6E5445, 0xC1090B, 0x69F52A, 0xD56614, 0x9D0727, 0x50045D, 0xDB3BB4, 0xC576EA,
        0x17F987, 0x7D6B49, 0xBA271D, 0x296996, 0xACCCC6, 0x5414AD, 0x6AE290, 0x89D988, 0x50722C,
        0xBEA404, 0x940777, 0x7030F3, 0x27FC00, 0xA871EA, 0x49C266, 0x3DE064, 0x83DD97, 0x973FA3,
        0xFD9443, 0x8C860D, 0xDE4131, 0x9D3992, 0x8C70DD, 0xE7B717, 0x3BDF08, 0x2B3715, 0xA0805C,
        0x93805A, 0x921110, 0xD8E80F, 0xAF806C, 0x4BFFDB, 0x0F9038, 0x761859, 0x15A562, 0xBBCB61,
        0xB989C7, 0xBD4010, 0x04F2D2, 0x277549, 0xF6B6EB, 0xBB22DB, 0xAA140A, 0x2F2689, 0x768364,
        0x333B09, 0x1A940E, 0xAA3A51, 0xC2A31D, 0xAEEDAF, 0x12265C, 0x4DC26D, 0x9C7A2D, 0x9756C0,
        0x833F03, 0xF6F009, 0x8C402B, 0x99316D, 0x07B439, 0x15200C, 0x5BC3D8, 0xC492F5, 0x4BADC6,
        0xA5CA4E, 0xCD37A7, 0x36A9E6, 0x9492AB, 0x6842DD, 0xDE6319, 0xEF8C76, 0x528B68, 0x37DBFC,
        0xABA1AE, 0x3115DF, 0xA1AE00, 0xDAFB0C, 0x664D64, 0xB705ED, 0x306529, 0xBF5657, 0x3AFF47,
        0xB9F96A, 0xF3BE75, 0xDF9328, 0x3080AB, 0xF68C66, 0x15CB04, 0x0622FA, 0x1DE4D9, 0xA4B33D,
        0x8F1B57, 0x09CD36, 0xE9424E, 0xA4BE13, 0xB52333, 0x1AAAF0, 0xA8654F, 0xA5C1D2, 0x0F3F0B,
        0xCD785B, 0x76F923, 0x048B7B, 0x721789, 0x53A6C6, 0xE26E6F, 0x00EBEF, 0x584A9B, 0xB7DAC4,
        0xBA66AA, 0xCFCF76, 0x1D02D1, 0x2DF1B1, 0xC1998C, 0x77ADC3, 0xDA4886, 0xA05DF7, 0xF480C6,
        0x2FF0AC, 0x9AECDD, 0xBC5C3F, 0x6DDED0, 0x1FC790, 0xB6DB2A, 0x3A25A3, 0x9AAF00, 0x9353AD,
        0x0457B6, 0xB42D29, 0x7E804B, 0xA707DA, 0x0EAA76, 0xA1597B, 0x2A1216, 0x2DB7DC, 0xFDE5FA,
        0xFEDB89, 0xFDBE89, 0x6C76E4, 0xFCA906, 0x70803E, 0x156E85, 0xFF87FD, 0x073E28, 0x336761,
        0x86182A, 0xEABD4D, 0xAFE7B3, 0x6E6D8F, 0x396795, 0x5BBF31, 0x48D784, 0x16DF30, 0x432DC7,
        0x356125, 0xCE70C9, 0xB8CB30, 0xFD6CBF, 0xA200A4, 0xE46C05, 0xA0DD5A, 0x476F21, 0xD21262,
        0x845CB9, 0x496170, 0xE0566B, 0x015299, 0x375550, 0xB7D51E, 0xC4F133, 0x5F6E13, 0xE4305D,
        0xA92E85, 0xC3B21D, 0x3632A1, 0xA4B708, 0xD4B1EA, 0x21F716, 0xE4698F, 0x77FF27, 0x80030C,
        0x2D408D, 0xA0CD4F, 0x99A520, 0xD3A2B3, 0x0A5D2F, 0x42F9B4, 0xCBDA11, 0xD0BE7D, 0xC1DB9B,
        0xBD17AB, 0x81A2CA, 0x5C6A08, 0x17552E, 0x550027, 0xF0147F, 0x8607E1, 0x640B14, 0x8D4196,
        0xDEBE87, 0x2AFDDA, 0xB6256B, 0x34897B, 0xFEF305, 0x9EBFB9, 0x4F6A68, 0xA82A4A, 0x5AC44F,
        0xBCF82D, 0x985AD7, 0x95C7F4, 0x8D4D0D, 0xA63A20, 0x5F57A4, 0xB13F14, 0x953880, 0x0120CC,
        0x86DD71, 0xB6DEC9, 0xF560BF, 0x11654D, 0x6B0701, 0xACB08C, 0xD0C0B2, 0x485551, 0x0EFB1E,
        0xC37295, 0x3B06A3, 0x3540C0, 0x7BDC06, 0xCC45E0, 0xFA294E, 0xC8CAD6, 0x41F3E8, 0xDE647C,
        0xD8649B, 0x31BED9, 0xC397A4, 0xD45877, 0xC5E369, 0x13DAF0, 0x3C3ABA, 0x461846, 0x5F7555,
        0xF5BDD2, 0xC6926E, 0x5D2EAC, 0xED440E, 0x423E1C, 0x87C461, 0xE9FD29, 0xF3D6E7, 0xCA7C22,
        0x35916F, 0xC5E008, 0x8DD7FF, 0xE26A6E, 0xC6FDB0, 0xC10893, 0x745D7C, 0xB2AD6B, 0x9D6ECD,
        0x7B723E, 0x6A11C6, 0xA9CFF7, 0xDF7329, 0xBAC9B5, 0x5100B7, 0x0DB2E2, 0x24BA74, 0x607DE5,
        0x8AD874, 0x2C150D, 0x0C1881, 0x94667E, 0x162901, 0x767A9F, 0xBEFDFD, 0xEF4556, 0x367ED9,
        0x13D9EC, 0xB9BA8B, 0xFC97C4, 0x27A831, 0xC36EF1, 0x36C594, 0x56A8D8, 0xB5A8B4, 0x0ECCCF,
        0x2D8912, 0x34576F, 0x89562C, 0xE3CE99, 0xB920D6, 0xAA5E6B, 0x9C2A3E, 0xCC5F11, 0x4A0BFD,
        0xFBF4E1, 0x6D3B8E, 0x2C86E2, 0x84D4E9, 0xA9B4FC, 0xD1EEEF, 0xC9352E, 0x61392F, 0x442138,
        0xC8D91B, 0x0AFC81, 0x6A4AFB, 0xD81C2F, 0x84B453, 0x8C994E, 0xCC2254, 0xDC552A, 0xD6C6C0,
        0x96190B, 0xB8701A, 0x649569, 0x605A26, 0xEE523F, 0x0F117F, 0x11B5F4, 0xF5CBFC, 0x2DBC34,
        0xEEBC34, 0xCC5DE8, 0x605EDD, 0x9B8E67, 0xEF3392, 0xB817C9, 0x9B5861, 0xBC57E1, 0xC68351,
        0x103ED8, 0x4871DD, 0xDD1C2D, 0xA118AF, 0x462C21, 0xD7F359, 0x987AD9, 0xC0549E, 0xFA864F,
        0xFC0656, 0xAE79E5, 0x362289, 0x22AD38, 0xDC9367, 0xAAE855, 0x382682, 0x9BE7CA, 0xA40D51,
        0xB13399, 0x0ED7A9, 0x480569, 0xF0B265, 0xA7887F, 0x974C88, 0x36D1F9, 0xB39221, 0x4A827B,
        0x21CF98, 0xDC9F40, 0x5547DC, 0x3A74E1, 0x42EB67, 0xDF9DFE, 0x5FD45E, 0xA4677B, 0x7AACBA,
        0xA2F655, 0x23882B, 0x55BA41, 0x086E59, 0x862A21, 0x834739, 0xE6E389, 0xD49EE5, 0x40FB49,
        0xE956FF, 0xCA0F1C, 0x8A59C5, 0x2BFA94, 0xC5C1D3, 0xCFC50F, 0xAE5ADB, 0x86C547, 0x624385,
        0x3B8621, 0x94792C, 0x876110, 0x7B4C2A, 0x1A2C80, 0x12BF43, 0x902688, 0x893C78, 0xE4C4A8,
        0x7BDBE5, 0xC23AC4, 0xEAF426, 0x8A67F7, 0xBF920D, 0x2BA365, 0xB1933D, 0x0B7CBD, 0xDC51A4,
        0x63DD27, 0xDDE169, 0x19949A, 0x9529A8, 0x28CE68, 0xB4ED09, 0x209F44, 0xCA984E, 0x638270,
        0x237C7E, 0x32B90F, 0x8EF5A7, 0xE75614, 0x08F121, 0x2A9DB5, 0x4D7E6F, 0x5119A5, 0xABF9B5,
        0xD6DF82, 0x61DD96, 0x023616, 0x9F3AC4, 0xA1A283, 0x6DED72, 0x7A8D39, 0xA9B882, 0x5C326B,
        0x5B2746, 0xED3400, 0x7700D2, 0x55F4FC, 0x4D5901, 0x8071E0,
    ];
    const PIO2: [f64; 8] = [
        1.57079625129699707031e+00,
        7.54978941586159635335e-08,
        5.39030252995776476554e-15,
        3.28200341580791294123e-22,
        1.27065575308067607349e-29,
        1.22933308981111328932e-36,
        2.73370053816464559624e-44,
        2.16741683877804819444e-51,
    ];
    pub(crate) fn rem_pio2_large(x: &[f64], y: &mut [f64], e0: i32, prec: usize) -> i32 {
            extern "C" fn floor(x: f64) -> f64 {
            super::floor(x)
        }
        let x1p24 = f64::from_bits(0x4170000000000000);
        let x1p_24 = f64::from_bits(0x3e70000000000000);
        if cfg!(target_pointer_width = "64") {
            debug_assert!(e0 <= 16360);
        }
        let nx = x.len();
        let mut fw: f64;
        let mut n: i32;
        let mut ih: i32;
        let mut z: f64;
        let mut f: [f64; 20] = [0.; 20];
        let mut fq: [f64; 20] = [0.; 20];
        let mut q: [f64; 20] = [0.; 20];
        let mut iq: [i32; 20] = [0; 20];
        let jk = i!(INIT_JK, prec);
        let jp = jk;
        let jx = nx - 1;
        let mut jv = (e0 - 3) / 24;
        if jv < 0 {
            jv = 0;
        }
        let mut q0 = e0 - 24 * (jv + 1);
        let jv = jv as usize;
        let mut j = (jv as i32) - (jx as i32);
        let m = jx + jk;
        for i in 0..=m {
            i!(f, i, =, if j < 0 {
                0.
            } else {
                i!(IPIO2, j as usize) as f64
            });
            j += 1;
        }
        for i in 0..=jk {
            fw = 0f64;
            for j in 0..=jx {
                fw += i!(x, j) * i!(f, jx + i - j);
            }
            i!(q, i, =, fw);
        }
        let mut jz = jk;
        'recompute: loop {
            let mut i = 0i32;
            z = i!(q, jz);
            for j in (1..=jz).rev() {
                fw = (x1p_24 * z) as i32 as f64;
                i!(iq, i as usize, =, (z - x1p24 * fw) as i32);
                z = i!(q, j - 1) + fw;
                i += 1;
            }
            z = scalbn(z, q0);
            z -= 8.0 * floor(z * 0.125);
            n = z as i32;
            z -= n as f64;
            ih = 0;
            if q0 > 0 {
                i = i!(iq, jz - 1) >> (24 - q0);
                n += i;
                i!(iq, jz - 1, -=, i << (24 - q0));
                ih = i!(iq, jz - 1) >> (23 - q0);
            } else if q0 == 0 {
                ih = i!(iq, jz - 1) >> 23;
            } else if z >= 0.5 {
                ih = 2;
            }
            if ih > 0 {
                n += 1;
                let mut carry = 0i32;
                for i in 0..jz {
                    let j = i!(iq, i);
                    if carry == 0 {
                        if j != 0 {
                            carry = 1;
                            i!(iq, i, =, 0x1000000 - j);
                        }
                    } else {
                        i!(iq, i, =, 0xffffff - j);
                    }
                }
                if q0 > 0 {
                    match q0 {
                        1 => {
                            i!(iq, jz - 1, &=, 0x7fffff);
                        }
                        2 => {
                            i!(iq, jz - 1, &=, 0x3fffff);
                        }
                        _ => {}
                    }
                }
                if ih == 2 {
                    z = 1. - z;
                    if carry != 0 {
                        z -= scalbn(1., q0);
                    }
                }
            }
            if z == 0. {
                let mut j = 0;
                for i in (jk..=jz - 1).rev() {
                    j |= i!(iq, i);
                }
                if j == 0 {
                    let mut k = 1;
                    while i!(iq, jk - k, ==, 0) {
                        k += 1;
                    }
                    for i in (jz + 1)..=(jz + k) {
                        i!(f, jx + i, =, i!(IPIO2, jv + i) as f64);
                        fw = 0f64;
                        for j in 0..=jx {
                            fw += i!(x, j) * i!(f, jx + i - j);
                        }
                        i!(q, i, =, fw);
                    }
                    jz += k;
                    continue 'recompute;
                }
            }
            break;
        }
        if z == 0. {
            jz -= 1;
            q0 -= 24;
            while i!(iq, jz) == 0 {
                jz -= 1;
                q0 -= 24;
            }
        } else {
            z = scalbn(z, -q0);
            if z >= x1p24 {
                fw = (x1p_24 * z) as i32 as f64;
                i!(iq, jz, =, (z - x1p24 * fw) as i32);
                jz += 1;
                q0 += 24;
                i!(iq, jz, =, fw as i32);
            } else {
                i!(iq, jz, =, z as i32);
            }
        }
        fw = scalbn(1., q0);
        for i in (0..=jz).rev() {
            i!(q, i, =, fw * (i!(iq, i) as f64));
            fw *= x1p_24;
        }
        for i in (0..=jz).rev() {
            fw = 0f64;
            let mut k = 0;
            while (k <= jp) && (k <= jz - i) {
                fw += i!(PIO2, k) * i!(q, i + k);
                k += 1;
            }
            i!(fq, jz - i, =, fw);
        }
        match prec {
            0 => {
                fw = 0f64;
                for i in (0..=jz).rev() {
                    fw += i!(fq, i);
                }
                i!(y, 0, =, if ih == 0 { fw } else { -fw });
            }
            1 | 2 => {
                fw = 0f64;
                for i in (0..=jz).rev() {
                    fw += i!(fq, i);
                }
                i!(y, 0, =, if ih == 0 { fw } else { -fw });
                fw = i!(fq, 0) - fw;
                for i in 1..=jz {
                    fw += i!(fq, i);
                }
                i!(y, 1, =, if ih == 0 { fw } else { -fw });
            }
            3 => {
                for i in (1..=jz).rev() {
                    fw = i!(fq, i - 1) + i!(fq, i);
                    i!(fq, i, +=, i!(fq, i - 1) - fw);
                    i!(fq, i - 1, =, fw);
                }
                for i in (2..=jz).rev() {
                    fw = i!(fq, i - 1) + i!(fq, i);
                    i!(fq, i, +=, i!(fq, i - 1) - fw);
                    i!(fq, i - 1, =, fw);
                }
                fw = 0f64;
                for i in (2..=jz).rev() {
                    fw += i!(fq, i);
                }
                if ih == 0 {
                    i!(y, 0, =, i!(fq, 0));
                    i!(y, 1, =, i!(fq, 1));
                    i!(y, 2, =, fw);
                } else {
                    i!(y, 0, =, -i!(fq, 0));
                    i!(y, 1, =, -i!(fq, 1));
                    i!(y, 2, =, -fw);
                }
            }
            #[cfg(debug_assertions)]
            _ => unreachable!(),
            #[cfg(not(debug_assertions))]
            _ => {}
        }
        n & 7
    }
}
pub use m_rem_pio2_large::rem_pio2_large;
mod m_sin {
    use super::*;
    pub fn sin(x: f64) -> f64 {
        let x1p120 = f64::from_bits(0x4770000000000000);
        let ix = (f64::to_bits(x) >> 32) as u32 & 0x7fffffff;
        if ix <= 0x3fe921fb {
            if ix < 0x3e500000 {
                if ix < 0x00100000 {
                    force_eval!(x / x1p120);
                } else {
                    force_eval!(x + x1p120);
                }
                return x;
            }
            return k_sin(x, 0.0, 0);
        }
        if ix >= 0x7ff00000 {
            return x - x;
        }
        let (n, y0, y1) = rem_pio2(x);
        match n & 3 {
            0 => k_sin(y0, y1, 1),
            1 => k_cos(y0, y1),
            2 => -k_sin(y0, y1, 1),
            _ => -k_cos(y0, y1),
        }
    }
}
pub use m_sin::sin;
mod m_cos {
    use super::*;
    pub fn cos(x: f64) -> f64 {
        let ix = (f64::to_bits(x) >> 32) as u32 & 0x7fffffff;
        if ix <= 0x3fe921fb {
            if ix < 0x3e46a09e {
                if x as i32 == 0 {
                    return 1.0;
                }
            }
            return k_cos(x, 0.0);
        }
        if ix >= 0x7ff00000 {
            return x - x;
        }
        let (n, y0, y1) = rem_pio2(x);
        match n & 3 {
            0 => k_cos(y0, y1),
            1 => -k_sin(y0, y1, 1),
            2 => -k_cos(y0, y1),
            _ => k_sin(y0, y1, 1),
        }
    }
}
pub use m_cos::cos;
mod m_tan {
    use super::*;
    pub fn tan(x: f64) -> f64 {
        let x1p120 = f32::from_bits(0x7b800000);
        let ix = (f64::to_bits(x) >> 32) as u32 & 0x7fffffff;
        if ix <= 0x3fe921fb {
            if ix < 0x3e400000 {
                force_eval!(if ix < 0x00100000 {
                    x / x1p120 as f64
                } else {
                    x + x1p120 as f64
                });
                return x;
            }
            return k_tan(x, 0.0, 0);
        }
        if ix >= 0x7ff00000 {
            return x - x;
        }
        let (n, y0, y1) = rem_pio2(x);
        k_tan(y0, y1, n & 1)
    }
}
pub use m_tan::tan;
mod m_atan {
    use super::*;
    const ATANHI: [f64; 4] = [
        4.63647609000806093515e-01,
        7.85398163397448278999e-01,
        9.82793723247329054082e-01,
        1.57079632679489655800e+00,
    ];
    const ATANLO: [f64; 4] = [
        2.26987774529616870924e-17,
        3.06161699786838301793e-17,
        1.39033110312309984516e-17,
        6.12323399573676603587e-17,
    ];
    const AT: [f64; 11] = [
        3.33333333333329318027e-01,
        -1.99999999998764832476e-01,
        1.42857142725034663711e-01,
        -1.11111104054623557880e-01,
        9.09088713343650656196e-02,
        -7.69187620504482999495e-02,
        6.66107313738753120669e-02,
        -5.83357013379057348645e-02,
        4.97687799461593236017e-02,
        -3.65315727442169155270e-02,
        1.62858201153657823623e-02,
    ];
    pub fn atan(x: f64) -> f64 {
        let mut x = x;
        let mut ix = (x.to_bits() >> 32) as u32;
        let sign = ix >> 31;
        ix &= 0x7fff_ffff;
        if ix >= 0x4410_0000 {
            if x.is_nan() {
                return x;
            }
            let z = ATANHI[3] + f64::from_bits(0x0380_0000);
            return if sign != 0 { -z } else { z };
        }
        let id = if ix < 0x3fdc_0000 {
            if ix < 0x3e40_0000 {
                if ix < 0x0010_0000 {
                    force_eval!(x as f32);
                }
                return x;
            }
            -1
        } else {
            x = fabs(x);
            if ix < 0x3ff30000 {
                if ix < 0x3fe60000 {
                    x = (2. * x - 1.) / (2. + x);
                    0
                } else {
                    x = (x - 1.) / (x + 1.);
                    1
                }
            } else if ix < 0x40038000 {
                x = (x - 1.5) / (1. + 1.5 * x);
                2
            } else {
                x = -1. / x;
                3
            }
        };
        let z = x * x;
        let w = z * z;
        let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
        let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
        if id < 0 {
            return x - x * (s1 + s2);
        }
        let z = i!(ATANHI, id as usize) - (x * (s1 + s2) - i!(ATANLO, id as usize) - x);
        if sign != 0 { -z } else { z }
    }
}
pub use m_atan::atan;
mod m_atan2 {
    use super::*;
    const PI: f64 = 3.1415926535897931160E+00;
    const PI_LO: f64 = 1.2246467991473531772E-16;
    pub fn atan2(y: f64, x: f64) -> f64 {
        if x.is_nan() || y.is_nan() {
            return x + y;
        }
        let mut ix = (x.to_bits() >> 32) as u32;
        let lx = x.to_bits() as u32;
        let mut iy = (y.to_bits() >> 32) as u32;
        let ly = y.to_bits() as u32;
        if ((ix.wrapping_sub(0x3ff00000)) | lx) == 0 {
            return atan(y);
        }
        let m = ((iy >> 31) & 1) | ((ix >> 30) & 2);
        ix &= 0x7fffffff;
        iy &= 0x7fffffff;
        if (iy | ly) == 0 {
            return match m {
                0 | 1 => y,
                2 => PI,
                _ => -PI,
            };
        }
        if (ix | lx) == 0 {
            return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
        }
        if ix == 0x7ff00000 {
            if iy == 0x7ff00000 {
                return match m {
                    0 => PI / 4.0,
                    1 => -PI / 4.0,
                    2 => 3.0 * PI / 4.0,
                    _ => -3.0 * PI / 4.0,
                };
            } else {
                return match m {
                    0 => 0.0,
                    1 => -0.0,
                    2 => PI,
                    _ => -PI,
                };
            }
        }
        if ix.wrapping_add(64 << 20) < iy || iy == 0x7ff00000 {
            return if m & 1 != 0 { -PI / 2.0 } else { PI / 2.0 };
        }
        let z = if (m & 2 != 0) && iy.wrapping_add(64 << 20) < ix {
            0.0
        } else {
            atan(fabs(y / x))
        };
        match m {
            0 => z,
            1 => -z,
            2 => PI - (z - PI_LO),
            _ => (z - PI_LO) - PI,
        }
    }
}
pub use m_atan2::atan2;
mod m_asin {
    use super::*;
    const PIO2_HI: f64 = 1.57079632679489655800e+00;
    const PIO2_LO: f64 = 6.12323399573676603587e-17;
    const P_S0: f64 = 1.66666666666666657415e-01;
    const P_S1: f64 = -3.25565818622400915405e-01;
    const P_S2: f64 = 2.01212532134862925881e-01;
    const P_S3: f64 = -4.00555345006794114027e-02;
    const P_S4: f64 = 7.91534994289814532176e-04;
    const P_S5: f64 = 3.47933107596021167570e-05;
    const Q_S1: f64 = -2.40339491173441421878e+00;
    const Q_S2: f64 = 2.02094576023350569471e+00;
    const Q_S3: f64 = -6.88283971605453293030e-01;
    const Q_S4: f64 = 7.70381505559019352791e-02;
    fn comp_r(z: f64) -> f64 {
        let p = z * (P_S0 + z * (P_S1 + z * (P_S2 + z * (P_S3 + z * (P_S4 + z * P_S5)))));
        let q = 1.0 + z * (Q_S1 + z * (Q_S2 + z * (Q_S3 + z * Q_S4)));
        p / q
    }
    pub fn asin(mut x: f64) -> f64 {
        let z: f64;
        let r: f64;
        let s: f64;
        let hx: u32;
        let ix: u32;
        hx = get_high_word(x);
        ix = hx & 0x7fffffff;
        if ix >= 0x3ff00000 {
            let lx: u32;
            lx = get_low_word(x);
            if ((ix - 0x3ff00000) | lx) == 0 {
                return x * PIO2_HI + f64::from_bits(0x3870000000000000);
            } else {
                return 0.0 / (x - x);
            }
        }
        if ix < 0x3fe00000 {
            if (0x00100000..0x3e500000).contains(&ix) {
                return x;
            } else {
                return x + x * comp_r(x * x);
            }
        }
        z = (1.0 - fabs(x)) * 0.5;
        s = sqrt(z);
        r = comp_r(z);
        if ix >= 0x3fef3333 {
            x = PIO2_HI - (2. * (s + s * r) - PIO2_LO);
        } else {
            let f: f64;
            let c: f64;
            f = with_set_low_word(s, 0);
            c = (z - f * f) / (s + f);
            x = 0.5 * PIO2_HI - (2.0 * s * r - (PIO2_LO - 2.0 * c) - (0.5 * PIO2_HI - 2.0 * f));
        }
        if hx >> 31 != 0 { -x } else { x }
    }
}
pub use m_asin::asin;
mod m_acos {
    use super::*;
    const PIO2_HI: f64 = 1.57079632679489655800e+00;
    const PIO2_LO: f64 = 6.12323399573676603587e-17;
    const PS0: f64 = 1.66666666666666657415e-01;
    const PS1: f64 = -3.25565818622400915405e-01;
    const PS2: f64 = 2.01212532134862925881e-01;
    const PS3: f64 = -4.00555345006794114027e-02;
    const PS4: f64 = 7.91534994289814532176e-04;
    const PS5: f64 = 3.47933107596021167570e-05;
    const QS1: f64 = -2.40339491173441421878e+00;
    const QS2: f64 = 2.02094576023350569471e+00;
    const QS3: f64 = -6.88283971605453293030e-01;
    const QS4: f64 = 7.70381505559019352791e-02;
    fn r(z: f64) -> f64 {
        let p: f64 = z * (PS0 + z * (PS1 + z * (PS2 + z * (PS3 + z * (PS4 + z * PS5)))));
        let q: f64 = 1.0 + z * (QS1 + z * (QS2 + z * (QS3 + z * QS4)));
        p / q
    }
    pub fn acos(x: f64) -> f64 {
        let x1p_120f = f64::from_bits(0x3870000000000000);
        let z: f64;
        let w: f64;
        let s: f64;
        let c: f64;
        let df: f64;
        let hx: u32;
        let ix: u32;
        hx = (x.to_bits() >> 32) as u32;
        ix = hx & 0x7fffffff;
        if ix >= 0x3ff00000 {
            let lx: u32 = x.to_bits() as u32;
            if ((ix - 0x3ff00000) | lx) == 0 {
                if (hx >> 31) != 0 {
                    return 2. * PIO2_HI + x1p_120f;
                }
                return 0.;
            }
            return 0. / (x - x);
        }
        if ix < 0x3fe00000 {
            if ix <= 0x3c600000 {
                return PIO2_HI + x1p_120f;
            }
            return PIO2_HI - (x - (PIO2_LO - x * r(x * x)));
        }
        if (hx >> 31) != 0 {
            z = (1.0 + x) * 0.5;
            s = sqrt(z);
            w = r(z) * s - PIO2_LO;
            return 2. * (PIO2_HI - (s + w));
        }
        z = (1.0 - x) * 0.5;
        s = sqrt(z);
        df = f64::from_bits(s.to_bits() & 0xff_ff_ff_ff_00_00_00_00);
        c = (z - df * df) / (s + df);
        w = r(z) * s + c;
        2. * (df + w)
    }
}
pub use m_acos::acos;
mod m_hypot {
    use super::*;
    const SPLIT: f64 = 134217728. + 1.;
    fn sq(x: f64) -> (f64, f64) {
        let xh: f64;
        let xl: f64;
        let xc: f64;
        xc = x * SPLIT;
        xh = x - xc + xc;
        xl = x - xh;
        let hi = x * x;
        let lo = xh * xh - hi + 2. * xh * xl + xl * xl;
        (hi, lo)
    }
    pub fn hypot(mut x: f64, mut y: f64) -> f64 {
        let x1p700 = f64::from_bits(0x6bb0000000000000);
        let x1p_700 = f64::from_bits(0x1430000000000000);
        let mut uxi = x.to_bits();
        let mut uyi = y.to_bits();
        let uti;
        let ex: i64;
        let ey: i64;
        let mut z: f64;
        uxi &= -1i64 as u64 >> 1;
        uyi &= -1i64 as u64 >> 1;
        if uxi < uyi {
            uti = uxi;
            uxi = uyi;
            uyi = uti;
        }
        ex = (uxi >> 52) as i64;
        ey = (uyi >> 52) as i64;
        x = f64::from_bits(uxi);
        y = f64::from_bits(uyi);
        if ey == 0x7ff {
            return y;
        }
        if ex == 0x7ff || uyi == 0 {
            return x;
        }
        if ex - ey > 64 {
            return x + y;
        }
        z = 1.;
        if ex > 0x3ff + 510 {
            z = x1p700;
            x *= x1p_700;
            y *= x1p_700;
        } else if ey < 0x3ff - 450 {
            z = x1p_700;
            x *= x1p700;
            y *= x1p700;
        }
        let (hx, lx) = sq(x);
        let (hy, ly) = sq(y);
        z * sqrt(ly + lx + hy + hx)
    }
}
pub use m_hypot::hypot;
