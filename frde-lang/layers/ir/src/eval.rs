//! What a function does, step by step and in the plainest way. This is what the code means: whoever changes a
//! function, or turns it into instructions, has to end up with something that does the same.
//!
//! It's for tests, so it's safe instead of fast. Memory is made of areas that are far apart, and nothing outside of
//! them can be touched.
use crate::*;

/// Why it didn't return.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// It stops by itself, because of a check.
    Check,
    /// It took more steps than allowed, so nothing is known of it.
    Long,
    /// It does what no function may do. That's a mistake of whoever made it.
    Wrong(String),
}
pub struct Eval<'a> {
    pub code: &'a dyn Fn(Gid) -> &'a Func,
    /// Each starts at its number, and one more, times `AREA`. Those of the stack come and go.
    pub areas: Vec<Vec<u8>>,
    pub steps: u64,
}
pub const AREA: i64 = 1 << 32;

impl Eval<'_> {
    fn at(&self, p: i64, n: usize) -> Result<(usize, usize), Stop> {
        let (a, o) = ((p >> 32) - 1, (p & (AREA - 1)) as usize);
        match usize::try_from(a).ok().and_then(|a| self.areas.get(a)) {
            Some(m) if o + n <= m.len() => Ok((a as usize, o)),
            _ => Err(Stop::Wrong(format!("nothing is at {p:#x}"))),
        }
    }
    fn read(&self, p: i64, t: T) -> Result<i64, Stop> {
        let n = t.size() as usize;
        let (a, o) = self.at(p, n)?;
        let mut b = [0; 8];
        b[..n].copy_from_slice(&self.areas[a][o..o + n]);
        Ok(sign(i64::from_le_bytes(b), t))
    }
    fn write(&mut self, p: i64, t: T, v: i64) -> Result<(), Stop> {
        let n = t.size() as usize;
        let (a, o) = self.at(p, n)?;
        self.areas[a][o..o + n].copy_from_slice(&v.to_le_bytes()[..n]);
        Ok(())
    }
    fn bytes(&self, p: i64, n: usize) -> Result<Vec<u8>, Stop> {
        let (a, o) = self.at(p, n)?;
        Ok(self.areas[a][o..o + n].to_vec())
    }
    fn put(&mut self, p: i64, b: &[u8]) -> Result<(), Stop> {
        let (a, o) = self.at(p, b.len())?;
        self.areas[a][o..o + b.len()].copy_from_slice(b);
        Ok(())
    }
    pub fn run(&mut self, f: &Func, args: &[i64]) -> Result<[i64; 2], Stop> {
        let first = self.areas.len() as i64;
        self.areas.extend(f.slots.iter().map(|s| vec![0; s.size as usize]));
        let mut all = vec![0; f.all.len()];
        for (v, i) in all.iter_mut().zip(&f.all) {
            *v = match i.op {
                Op::Int(n) => n,
                Op::Slot(s, o) => (first + s as i64 + 1) * AREA + o as i64,
                _ => 0,
            };
        }
        f.blocks[0].params.iter().zip(args).for_each(|(p, v)| all[*p as usize] = *v);
        let mut fours: Map<V, [i64; 4]> = Map::default();
        let mut b = 0;
        let out = loop {
            let x = &f.blocks[b as usize];
            self.steps = self.steps.checked_sub(x.all.len() as u64 + 1).ok_or(Stop::Long)?;
            for i in &x.all {
                if !self.four(f, &all, &mut fours, *i)? {
                    all[*i as usize] = self.step(f, &mut all, *i)?;
                }
            }
            let is = |v: V| all[v as usize];
            let to = match &x.end {
                End::Goto(t) => t,
                End::If(c, a, b) => if is(*c) as u8 != 0 { a } else { b },
                End::Switch(c, l, d) => l.iter().find(|x| x.0 == is(*c)).map_or(d, |x| &x.1),
                End::Return(l) => break [0, 1].map(|i| l.get(i).map_or(0, |v| is(*v))),
                End::Never => return Err(Stop::Wrong(format!("it goes on after the end of {b}"))),
            };
            let new: Vec<i64> = to.args.iter().map(|v| is(*v)).collect();
            b = to.b;
            f.blocks[b as usize].params.iter().zip(new).for_each(|(p, v)| all[*p as usize] = v);
        };
        self.areas.truncate(first as usize);
        Ok(out)
    }
    /// If it's about four numbers at once, that's the same as for each of them.
    fn four(&mut self, f: &Func, all: &[i64], fours: &mut Map<V, [i64; 4]>, i: V) -> Result<bool, Stop> {
        const T4: [i64; 4] = [0, 4, 8, 12];
        let is = |v: V| all[v as usize];
        let four = match f.op(i) {
            Op::Store(p, o, v) if f.t(v) == T::Four => {
                // All or nothing, as the processor does it.
                self.at(is(p).wrapping_add(o as i64), 16)?;
                for (k, n) in T4.into_iter().zip(fours[&v]) {
                    self.write(is(p).wrapping_add(o as i64 + k), T::I32, n)?;
                }
                return Ok(true);
            }
            _ if f.t(i) != T::Four => return Ok(false),
            Op::Load(p, o) => {
                let mut l = [0; 4];
                for (n, k) in l.iter_mut().zip(T4) {
                    *n = self.read(is(p).wrapping_add(o as i64 + k), T::I32)?;
                }
                l
            }
            Op::Conv(Conv::All, x) => [is(x); 4],
            Op::Bin(b, x, y) => {
                let (x, y) = (fours[&x], fours.get(&y).copied().unwrap_or([is(y); 4]));
                std::array::from_fn(|k| bin(b, x[k], y[k], T::I32).unwrap())
            }
            op => return Err(Stop::Wrong(format!("nothing is said of four times {op:?}"))),
        };
        fours.insert(i, four);
        Ok(true)
    }
    fn step(&mut self, f: &Func, all: &mut [i64], i: V) -> Result<i64, Stop> {
        let is = |v: V| all[v as usize];
        let t = f.t(i);
        let when = |b: bool| if b { Err(Stop::Check) } else { Ok(0) };
        Ok(match f.op(i) {
            Op::Bin(b, x, y) => bin(b, is(x), is(y), t).ok_or(Stop::Wrong("it divides by zero".into()))?,
            Op::Un(u, x) => un(u, is(x), f.t(x)).ok_or(Stop::Wrong("that isn't there for this type".into()))?,
            Op::Conv(c, x) => conv(c, is(x), f.t(x), t),
            Op::Cmp(c, x, y) => compare(c, is(x), is(y), f.t(x)) as i64,
            Op::Select(c, x, y) => if is(c) as u8 != 0 { is(x) } else { is(y) },
            Op::Over(b, s, x, y, _) => exact(b, s, is(x), is(y), t).ok_or(Stop::Check)?,
            Op::Spills(b, s, x, y) => exact(b, s, is(x), is(y), f.t(x)).is_none() as i64,
            Op::Check(c, SURE, _) if is(c) as u8 != 0 => return Err(Stop::Wrong("what was sure isn't so".into())),
            Op::Check(c, ..) => when(is(c) as u8 != 0)?,
            Op::Bound(i, n, _) => when(is(i) as u64 >= is(n) as u64)?,
            Op::Load(p, o) => self.read(is(p).wrapping_add(o as i64), t)?,
            Op::Look(p) => self.read(is(p), t)?,
            Op::Store(p, o, v) => self.write(is(p).wrapping_add(o as i64), f.t(v), is(v)).map(|()| 0)?,
            Op::Put(p, v) => self.write(is(p), f.t(v), is(v)).map(|()| 0)?,
            Op::Atomic(a, p, x, y) => {
                let (p, t) = (is(p), if a == At::Store { f.t(x) } else { t });
                let old = self.read(p, t)?;
                match a {
                    At::Load => {}
                    At::Store | At::Swap => self.write(p, t, is(x))?,
                    At::Add => self.write(p, t, old.wrapping_add(is(x)))?,
                    At::Cas => if old == is(x) { self.write(p, t, is(y))? },
                }
                old
            }
            Op::Copy(to, from, n) => {
                let b = self.bytes(is(from), n as usize)?;
                self.put(is(to), &b).map(|()| 0)?
            }
            Op::Move(to, from, n) => {
                let b = self.bytes(is(from), is(n) as usize)?;
                self.put(is(to), &b).map(|()| 0)?
            }
            Op::Fill(to, b, n) => {
                self.at(is(to), is(n) as usize)?;
                self.put(is(to), &vec![is(b) as u8; is(n) as usize]).map(|()| 0)?
            }
            Op::Compare(a, b, n) => self.bytes(is(a), is(n) as usize)?.cmp(&self.bytes(is(b), is(n) as usize)?) as i64,
            Op::Hide(v) => is(v),
            Op::Call(c) => {
                let c = &f.calls[c as usize];
                let Callee::Global(g) = c.to else { return Err(Stop::Wrong("it isn't known what this calls".into())) };
                let args: Vec<i64> = c.args.iter().map(|v| is(*v)).collect();
                let code = self.code;
                let [a, b] = self.run(code(g), &args)?;
                if let Some(s) = f.blocks.iter().flat_map(|b| &b.all).find(|s| f.op(**s) == Op::Second(i)) {
                    all[*s as usize] = b;
                }
                a
            }
            Op::Second(_) => is(i),
            // Anything can be there from now on, so whoever still counts on it gets caught.
            Op::Done(s) => {
                let first = self.areas.len() - f.slots.len();
                self.areas[first + s as usize].fill(0xa5);
                0
            }
            Op::Undef | Op::Fence | Op::Gone | Op::Note(..) => 0,
            op => return Err(Stop::Wrong(format!("nothing is said of {op:?}"))),
        })
    }
}
