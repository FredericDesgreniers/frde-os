#![allow(warnings)]
use std::cell::{Cell, RefCell};
fn d<T>() -> Result<T, u8> { Err(1) }
fn n<T>() -> Option<T> { None }
struct Loud(u8);
impl Drop for Loud { fn drop(&mut self) { println!("drop {}", self.0); } }
fn no() -> bool { std::env::args().count() > 5 }
fn question() { fn f() -> Result<(), u8> { for i in [1, 2] { let l = Loud(i); if i == 2 { d()?; } println!("{i}"); } Ok(()) } println!("{:?}", f()) }
fn question_let() { fn f() -> Result<(), u8> { let mut i = 0; loop { i += 1; if i > 2 { let x = d()?; } if i > 9 { let _ = d()?; } println!("{i}"); } } println!("{:?}", f()) }
fn question_option() { fn f() -> Option<u8> { let mut i = 0; while i < 5 { i += 1; if i == 4 { n()?; } println!("{i}"); } Some(3) } println!("{:?}", f()) }
fn question_closure() { let mut c = |k| -> Result<u8, u8> { for i in 0..3 { if i == k { d()?; } println!("{i}"); } Ok(7) }; println!("{:?} {:?}", c(1), c(9)) }
fn for_vec() { let mut v = Vec::new(); if no() { v.push(panic!()) } for x in v { println!("never"); } println!("end") }
fn for_vec_twice() { for i in 0..3 { let mut v = Vec::new(); if no() { v.push(return) } for x in v.iter() { println!("never"); } for x in v { println!("never"); } println!("{i}") } }
fn pop() { let mut v = Vec::new(); if no() { v.push((panic!(), 1u8)) } while let Some((x, y)) = v.pop() { println!("never {y}"); } println!("{}", v.len()) }
fn if_let() { for i in 0..3 { let mut o = None; if no() { o = Some(panic!()) } if let Some(x) = o { println!("never"); } match o { Some(x) => println!("never"), None => println!("none {i}") } } }
fn if_let_return() { for i in 0..3 { let l = Loud(i); let mut o = None; if i == 2 { o = Some(return) } if let Some(x) = o { println!("never"); } println!("{i}") } }
fn if_let_break() { for i in 0..3 { let l = Loud(i); let mut o = None; if i == 1 { o = Some(break) } if let Some(ref x) = o { println!("never"); } println!("{i}") } println!("end") }
fn next() { let mut v = Vec::new(); if no() { v.push(panic!()) } let mut i = v.into_iter(); for _ in 0..2 { if let Some(x) = i.next() { println!("never"); } println!("{}", i.len()) } }
fn collect() { let v: Vec<u8> = vec![]; let w: Vec<_> = v.iter().map(|_| panic!()).collect(); for x in w { println!("never"); } println!("end") }
fn drain() { let mut v = Vec::new(); if no() { v.push(panic!()) } for i in 0..2 { for x in v.drain(..) { println!("never"); } println!("{i}") } }
fn boxed() { let mut v = Vec::new(); if no() { v.push(Box::new(panic!())) } for x in v { let y = *x; println!("never"); } println!("end") }
fn slice() { let mut v = Vec::new(); if no() { v.push(panic!()) } for i in 0..2 { match v.as_slice() { [] => println!("empty"), [a, ..] => println!("never") } if let Some(x) = v.first() { println!("never"); } if let Some(x) = v.get(i) { println!("never"); } } }
fn in_two() { for i in 0..2 { let mut o = None; if no() { o = Some((Loud(1), panic!())) } if let Some((l, x)) = o { println!("never"); } println!("{i}") } }
fn result() { for i in 0..3 { let mut r = Ok(i); if i == 1 { r = Err(continue) } match r { Ok(k) => println!("{k}"), Err(x) => println!("never") } } }
fn cell() { for i in 0..2 { let c = Cell::new(None); if no() { c.set(Some(panic!())) } if let Some(x) = c.get() { println!("never") } let r = RefCell::new(vec![]); if no() { r.borrow_mut().push(return) } for x in r.borrow().iter() { println!("never") } println!("{i}") } }
fn cast_in_a_closure() { let mut o = None; if no() { o = Some(panic!()) } println!("{:?}", o.map(|x| x as u32)); }
fn cast_of_a_question() { fn f() -> Result<u8, u8> { for i in 0..3 { if i == 1 { let l = Loud(i); let k = d()? as u8; println!("never {k}"); } println!("{i}"); } Ok(1) } println!("{:?}", f()) }
fn cast_in_a_match() { for i in 0..3 { let mut o = None; if i == 2 { o = Some(return) } println!("{}", match o { Some(x) => x as f64, None => 7.5 }) } }
fn main() { question(); question_let(); question_option(); question_closure(); for_vec(); for_vec_twice(); pop(); if_let(); if_let_return(); if_let_break(); next(); collect(); drain(); boxed(); slice(); in_two(); result(); cell(); cast_in_a_closure(); cast_of_a_question(); cast_in_a_match(); }
