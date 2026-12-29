use std::ops::Range;
struct Part<K> { lines: Range<u32>, kind: K }
struct Tile { ends: Vec<u32>, points: Vec<[i16; 2]> }
impl Tile {
    pub fn lines<K>(&self, part: &Part<K>) -> impl Iterator<Item = &[[i16; 2]]> { part.lines.clone().map(|i| self.line(i)) }
    fn line(&self, i: u32) -> &[[i16; 2]] { let start = if i == 0 { 0 } else { self.ends[i as usize - 1] }; &self.points[start as usize..self.ends[i as usize] as usize] }
}
fn main() { let t = Tile { ends: vec![1, 3], points: vec![[1, 2], [3, 4], [5, 6]] }; let p = Part { lines: 0..2, kind: 3u8 };
  t.lines(&p).for_each(|l| println!("{}", l.len())); for l in t.lines(&p) { println!("{:?}", l); } }
