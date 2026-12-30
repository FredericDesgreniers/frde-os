//! Builds binary trees and takes them down again: memory, pointers and recursion.
struct Tree(Option<Box<(Tree, Tree)>>);
fn grow(depth: u32) -> Tree { if depth == 0 { Tree(None) } else { Tree(Some(Box::new((grow(depth - 1), grow(depth - 1))))) } }
fn count(t: &Tree) -> u32 { match &t.0 { None => 1, Some(b) => 1 + count(&b.0) + count(&b.1) } }
fn main() {
    let keep = grow(18);
    let mut n = 0u64;
    for _ in 0..1000 { n += count(&grow(16)) as u64; }
    println!("{n} {}", count(&keep));
}
