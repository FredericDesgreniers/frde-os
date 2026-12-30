use std::alloc::{alloc, alloc_zeroed, dealloc, realloc, Layout};

struct Block { p: *mut u8, l: Layout, has: u8 }
impl Block {
    fn new(l: Layout, empty: bool, has: u8) -> Block {
        let p = unsafe { if empty { alloc_zeroed(l) } else { alloc(l) } };
        assert!(!p.is_null());
        let b = Block { p, l, has };
        b.is_aligned();
        assert!(!empty || b.is_all(0), "{l:?} isn't empty");
        unsafe { p.write_bytes(has, l.size()) };
        b
    }
    fn is_aligned(&self) {
        assert!(self.p as usize % self.l.align() == 0, "{:?} is at {:p}", self.l, self.p);
    }
    fn is_all(&self, has: u8) -> bool {
        unsafe { std::slice::from_raw_parts(self.p, self.l.size()) }.iter().all(|b| *b == has)
    }
    fn resize(&mut self, size: usize) {
        let stays = size.min(self.l.size());
        self.p = unsafe { realloc(self.p, self.l, size) };
        self.l = Layout::from_size_align(size, self.l.align()).unwrap();
        self.is_aligned();
        assert!(unsafe { std::slice::from_raw_parts(self.p, stays) }.iter().all(|b| *b == self.has), "{:?} lost something", self.l);
        unsafe { self.p.write_bytes(self.has, size) };
    }
    fn give_back(self) {
        assert!(self.is_all(self.has), "{:?} is shared with another one", self.l);
        unsafe { dealloc(self.p, self.l) };
    }
}

fn main() {
    let mut blocks = 0;
    for round in 0..2 {
        for align in (0..=16).map(|n| 1 << n) {
            let mut all = vec![];
            for size in [1, 8, 16, 17, 40, 100, 129, 1000, 5000, 30000, 33000, 70000] {
                let l = Layout::from_size_align(size, align).unwrap();
                all.extend((0..3).map(|n| Block::new(l, n == round, ((blocks + n) % 255 + 1) as u8)));
                blocks += 3;
            }
            for (n, b) in all.iter_mut().enumerate() {
                b.resize([b.l.size() * 2, b.l.size() / 2 + 1, b.l.size() + 40000][n % 3]);
            }
            all.into_iter().for_each(Block::give_back);
        }
    }
    println!("{blocks} blocks are where they should be");
}
