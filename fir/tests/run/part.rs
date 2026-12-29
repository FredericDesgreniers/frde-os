// Found by fuzz.py: a part of something that has no value yet doesn't change the parts next to it.
use std::{cell::Cell, fmt::Debug};
thread_local!(static LEFT: Cell<u32> = Cell::new(400));
fn note<T: Debug>(x: &T) { LEFT.with(|l| if l.get() > 0 { println!("{x:?}")})}#[derive(Clone, Debug,)] struct Loud(u8);
impl Drop for Loud { fn drop(&mut self) { note(&( self.0))} } struct D1 {  }
#[derive(Clone, Debug,)] struct D2 { f0: Loud, f1: Option<u16>, f2: Option<Loud> }
#[derive(Clone, Debug,)] struct D3 { f0: Box<D2>, f1: u16, f2: Option<f64> } enum D4 { V2((D1, i16))}
fn f5(p6: D2, p7: usize, p8: i128, p9: u8, p10: D4) -> i16 { 0}
fn f12(p13: i64, p14: i8, p15: D2, p16: usize, p17: D1, p18: D3, p19: D3) -> D3 { p18.clone() }fn main() { println!("{}", f5(D2 { f0: Loud(0), f1: Some(0), f2: Some(Loud(0)) }, 0, 0, 0, D4::V2((D1 {  }, 0)))); println!("{:?}", f12(0, 0, D2 { f0: Loud(0), f1: Some(0), f2: Some(Loud(0)) }, 0, D1 {  }, D3 { f0: Box::new(D2 { f0: Loud(0), f1: Some(0), f2: Some(Loud(0)) }), f1: 0, f2: Some(45.5f64) }, D3 { f0: Box::new(D2 { f0: Loud(0), f1: Some(0), f2: None }), f1: 0, f2: Some(1e300f64) }))}
