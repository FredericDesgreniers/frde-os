//! How the blocks of a function lead to each other.
use crate::*;

/// Which blocks can only be reached through which others.
pub struct Over {
    pub order: Vec<B>,
    /// The nearest one that every way to it goes through.
    pub parent: Vec<B>,
    from: Vec<u32>,
    to: Vec<u32>,
    pub before: Vec<Vec<B>>,
}
impl Over {
    pub fn new(f: &Func) -> Over {
        let order = f.order();
        let n = f.blocks.len();
        let mut at = vec![NONE; n];
        order.iter().enumerate().for_each(|(i, b)| at[*b as usize] = i as u32);
        let mut before = f.before();
        before.iter_mut().for_each(|l| l.retain(|b| at[*b as usize] != NONE));
        let mut parent = vec![NONE; n];
        parent[0] = 0;
        let mut more = true;
        while more {
            more = false;
            for b in &order[1..] {
                let mut p = NONE;
                for q in &before[*b as usize] {
                    if parent[*q as usize] == NONE {
                        continue;
                    }
                    if p == NONE {
                        p = *q;
                        continue;
                    }
                    let mut q = *q;
                    while p != q {
                        while at[p as usize] > at[q as usize] {
                            p = parent[p as usize];
                        }
                        while at[q as usize] > at[p as usize] {
                            q = parent[q as usize];
                        }
                    }
                }
                if parent[*b as usize] != p {
                    parent[*b as usize] = p;
                    more = true;
                }
            }
        }
        // Numbers for going in and out, so that being below something is two comparisons: each has as many as there are
        // below it, and those come right after its own.
        let (mut from, mut to, mut next) = (vec![0; n], vec![0; n], vec![0u32; n]);
        for b in order.iter().rev() {
            to[*b as usize] += 1;
            if *b != 0 {
                to[parent[*b as usize] as usize] += to[*b as usize];
            }
        }
        for b in &order {
            let (b, p) = (*b as usize, parent[*b as usize] as usize);
            if b != 0 {
                from[b] = next[p];
                next[p] += to[b];
            }
            next[b] = from[b] + 1;
        }
        order.iter().for_each(|b| to[*b as usize] += from[*b as usize]);
        Over { order, parent, from, to, before }
    }
    pub fn over(&self, a: B, b: B) -> bool {
        self.from[a as usize] <= self.from[b as usize] && self.to[b as usize] <= self.to[a as usize]
    }
}

/// The start of what an address leads to.
pub fn base(f: &Func, mut v: V) -> V {
    loop {
        match f.op(v) {
            Op::Bin(Bin::Add, a, _) => v = a,
            _ => return v,
        }
    }
}

pub struct Loop {
    pub head: B,
    /// Those that lead back.
    pub ends: Vec<B>,
    pub inside: Vec<bool>,
    pub size: usize,
}
/// The loops, the inner ones first.
pub fn loops(f: &Func, over: &Over) -> Vec<Loop> {
    let mut out: Vec<Loop> = vec![];
    for h in &over.order {
        let ends: Vec<B> = over.before[*h as usize].iter().copied().filter(|b| over.over(*h, *b)).collect();
        if ends.is_empty() {
            continue;
        }
        let mut inside = vec![false; f.blocks.len()];
        inside[*h as usize] = true;
        let mut size = 1;
        let mut todo = ends.clone();
        while let Some(b) = todo.pop() {
            if !std::mem::replace(&mut inside[b as usize], true) {
                size += 1;
                todo.extend(&over.before[b as usize]);
            }
        }
        out.push(Loop { head: *h, ends, inside, size });
    }
    out.sort_by_key(|l| l.size);
    out
}

/// How many loops each block is in.
pub fn depths(f: &Func) -> Vec<u32> {
    let over = Over::new(f);
    let mut depth = vec![0u32; f.blocks.len()];
    let mut inside = vec![NONE; f.blocks.len()];
    for h in &over.order {
        // All that leads back to it without leaving through it is in its loop.
        let mut todo: Vec<B> = over.before[*h as usize].iter().copied().filter(|b| over.over(*h, *b)).collect();
        if todo.is_empty() {
            continue;
        }
        inside[*h as usize] = *h;
        depth[*h as usize] += 1;
        while let Some(b) = todo.pop() {
            if inside[b as usize] == *h {
                continue;
            }
            inside[b as usize] = *h;
            depth[b as usize] += 1;
            todo.extend(over.before[b as usize].iter().copied().filter(|p| over.over(*h, *p)));
        }
    }
    depth
}
