use crate::*;

#[derive(Clone)]
pub struct LeadingTo {
    start_for_each: Vec<u32>,
    sorted_with_one_for_each_way: Vec<B>,
}
impl LeadingTo {
    pub fn new(f: &Func, reachable: &[B]) -> LeadingTo {
        let n = f.blocks.len();
        let mut there = vec![false; n];
        let mut from = vec![0; n + 1];
        for b in reachable {
            there[*b as usize] = true;
            f.blocks[*b as usize].end.targets().for_each(|t| from[t.b as usize] += 1);
        }
        let mut sum = 0;
        for x in &mut from {
            sum += *x;
            *x = sum;
        }
        let mut all = vec![0; sum as usize];
        for b in (0..n).rev().filter(|b| there[*b]) {
            for t in f.blocks[b].end.targets() {
                let at = &mut from[t.b as usize];
                *at -= 1;
                all[*at as usize] = b as B;
            }
        }
        LeadingTo { start_for_each: from, sorted_with_one_for_each_way: all }
    }
    pub fn len(&self) -> usize {
        self.start_for_each.len() - 1
    }
    pub fn counts(&self) -> Vec<u32> {
        self.start_for_each.windows(2).map(|w| w[1] - w[0]).collect()
    }
}
impl std::ops::Index<usize> for LeadingTo {
    type Output = [B];
    fn index(&self, b: usize) -> &[B] {
        &self.sorted_with_one_for_each_way[self.start_for_each[b] as usize..self.start_for_each[b + 1] as usize]
    }
}

pub struct Dominators {
    pub order: Vec<B>,
    pub nearest: Vec<B>,
    first_below: Vec<u32>,
    end_below: Vec<u32>,
    pub before: LeadingTo,
    pub has_loop: bool,
}
impl Dominators {
    pub fn new(f: &Func) -> Dominators {
        let order = f.reachable_in_order();
        let n = f.blocks.len();
        let mut at = vec![NONE; n];
        order.iter().enumerate().for_each(|(i, b)| at[*b as usize] = i as u32);
        let before = LeadingTo::new(f, &order);
        let has_loop = order.iter().any(|b| before[*b as usize].iter().any(|q| at[*q as usize] >= at[*b as usize]));
        let mut parent = vec![NONE; n];
        parent[0] = 0;
        // WHY: thousands may lead to where a function ends, and no two ways to the same block should go up through one twice.
        let mut last_that_went_through = vec![NONE; n];
        let mut more = true;
        while more {
            more = false;
            last_that_went_through.fill(NONE);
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
                            last_that_went_through[p as usize] = *b;
                            p = parent[p as usize];
                        }
                        while at[q as usize] > at[p as usize] {
                            let is_below_p = std::mem::replace(&mut last_that_went_through[q as usize], *b) == *b;
                            q = if is_below_p { p } else { parent[q as usize] };
                        }
                    }
                }
                if parent[*b as usize] != p {
                    parent[*b as usize] = p;
                    // WHY: without a loop, each block comes after all that lead to it, so one round is enough.
                    more = has_loop;
                }
            }
        }
        let (mut first, mut end, mut next) = (vec![0; n], vec![0; n], vec![0u32; n]);
        for b in order.iter().rev() {
            end[*b as usize] += 1;
            if *b != 0 {
                end[parent[*b as usize] as usize] += end[*b as usize];
            }
        }
        for b in &order {
            let (b, p) = (*b as usize, parent[*b as usize] as usize);
            if b != 0 {
                first[b] = next[p];
                next[p] += end[b];
            }
            next[b] = first[b] + 1;
        }
        order.iter().for_each(|b| end[*b as usize] += first[*b as usize]);
        Dominators { order, nearest: parent, first_below: first, end_below: end, before, has_loop }
    }
    pub fn dominates(&self, a: B, b: B) -> bool {
        self.first_below[a as usize] <= self.first_below[b as usize] && self.end_below[b as usize] <= self.end_below[a as usize]
    }
}

pub fn start_of_address(f: &Func, mut v: V) -> V {
    loop {
        match f.op(v) {
            Op::Bin(Bin::Add, a, _) => v = a,
            _ => return v,
        }
    }
}

pub struct Loop {
    pub head: B,
    pub leading_back: Vec<B>,
    pub inside: Vec<bool>,
    pub size: usize,
}
pub fn loops_inner_first(f: &Func, over: &Dominators) -> Vec<Loop> {
    let mut out: Vec<Loop> = vec![];
    if !over.has_loop {
        return out;
    }
    for h in &over.order {
        let ends: Vec<B> = over.before[*h as usize].iter().copied().filter(|b| over.dominates(*h, *b)).collect();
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
                todo.extend_from_slice(&over.before[b as usize]);
            }
        }
        out.push(Loop { head: *h, leading_back: ends, inside, size });
    }
    out.sort_by_key(|l| l.size);
    out
}

pub fn loops_around_each(f: &Func) -> Vec<u32> {
    let over = Dominators::new(f);
    let mut depth = vec![0u32; f.blocks.len()];
    if !over.has_loop {
        return depth;
    }
    let mut inside = vec![NONE; f.blocks.len()];
    for h in &over.order {
        let mut todo: Vec<B> = over.before[*h as usize].iter().copied().filter(|b| over.dominates(*h, *b)).collect();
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
            todo.extend(over.before[b as usize].iter().copied().filter(|p| over.dominates(*h, *p)));
        }
    }
    depth
}
