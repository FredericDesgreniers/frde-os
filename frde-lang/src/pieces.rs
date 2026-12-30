//! The sources cut into the bodies of functions, and what is between those. What someone changes is mostly in one body, and
//! then nothing else can mean something else: all that others know of a function is outside of its body.
//!
//! A place is told by its piece and how far into it that is, so it stays the same if only other pieces change.
use crate::{ast::{Body, L}, defs, ir::sum, util::*};
use std::sync::{Mutex, OnceLock};

/// Every body of a function that stands in a file as it is, from its `{` to after its `}`.
static BODIES: Mutex<Vec<(Span, Span, L<Body>)>> = Mutex::new(vec![]);
pub fn body(from: Span, to: Span, b: L<Body>) {
    BODIES.lock().unwrap().push((from, to, b));
}

pub struct Piece {
    pub at: u32,
    pub text: &'static str,
    /// If it's the body of a function.
    pub body: Option<L<Body>>,
}
pub struct Pieces {
    pub all: Vec<Piece>,
    /// Which files these are of, and where the pieces of each begin.
    pub files: Vec<(&'static File, usize)>,
    /// Where files start, and which of those has the same in it: one can be there more than once.
    order: Vec<(u32, usize)>,
}
impl Pieces {
    /// Those of `own`, and then each of these files once.
    pub fn with(own: &Pieces, more: &[&'static File]) -> Pieces {
        let mut all: Vec<&'static File> = own.files.iter().map(|f| f.0).collect();
        let mut there: Map<(&str, &str), usize> = Map::default();
        let mut same = vec![];
        for f in more {
            let i = *there.entry((&f.path, f.text)).or_insert(all.len());
            if i == all.len() { all.push(f) } else { same.push((f.start, i)) }
        }
        let mut p = Pieces::of(all);
        p.order.extend(same);
        p.order.sort_unstable();
        p
    }
    fn of(files: Vec<&'static File>) -> Pieces {
        let mut bodies = BODIES.lock().unwrap().clone();
        // What a body declares is known outside of it, if only by its number. Then it's as if it was outside itself.
        bodies.retain(|b| b.2.blocks.iter().all(|b| b.0.items.is_empty()));
        bodies.sort_unstable_by_key(|b| b.0);
        let (mut all, mut starts) = (vec![], vec![]);
        for f in files {
            starts.push((f, all.len()));
            let mut at = 0;
            let mut cut = |to: usize, body| {
                all.push(Piece { at: f.start + at as u32, text: &f.text[at..to], body });
                at = to;
            };
            let from = bodies.partition_point(|b| b.0.0 < f.start);
            let mut last = 0;
            for (from, to, b) in bodies[from..].iter().take_while(|b| b.0.0 <= f.start + f.text.len() as u32) {
                let (from, to) = ((from.0 - f.start) as usize, (to.0 - f.start) as usize + 1);
                // One that is in another one is a part of it.
                if from >= last {
                    cut(from, None);
                    cut(to, Some(*b));
                    last = to;
                }
            }
            cut(f.text.len(), None);
        }
        let mut order: Vec<_> = starts.iter().enumerate().map(|(i, f)| (f.0.start, i)).collect();
        order.sort_unstable();
        Pieces { all, files: starts, order }
    }
    /// The piece that this is in, and how far into it.
    pub fn place(&self, s: Span) -> Option<(usize, u32)> {
        let (start, file) = *self.order[..self.order.partition_point(|f| f.0 <= s.0)].last()?;
        let (f, from) = self.files[file];
        let at = f.start + (s.0 - start);
        if at > f.start + f.text.len() as u32 + 1 {
            return None;
        }
        let to = self.files.get(file + 1).map_or(self.all.len(), |f| f.1);
        let i = from + self.all[from..to].partition_point(|p| p.at <= at) - 1;
        Some((i, at - self.all[i].at))
    }
    /// A sum of each.
    pub fn sums(&self) -> Vec<u128> {
        each(&self.all, |p| sum(p.text.as_bytes()))
    }
}
/// Those of what the program is made of, without the files that something in it includes later.
pub fn sources() -> &'static Pieces {
    static ALL: OnceLock<Pieces> = OnceLock::new();
    ALL.get_or_init(|| {
        // In the order in which something is declared in them, which is always the same. Which one was read first is luck, and
        // two can have the same name: one that is there as two modules, or what `derive` wrote.
        let mut all: Vec<&'static File> = files().into_iter().filter(|f| defs::is_source(f)).collect();
        let mut first = vec![usize::MAX; all.len()];
        for (n, s) in defs::declared().enumerate() {
            let i = all.partition_point(|f| f.start <= s.0);
            if i > 0 {
                first[i - 1] = first[i - 1].min(n);
            }
        }
        let first: Map<u32, usize> = all.iter().map(|f| f.start).zip(first).collect();
        all.sort_by_key(|f| (first[&f.start], &f.path, f.text));
        Pieces::of(all)
    })
}
/// Where something is, in words that stay the same as long as nothing changes in the same piece.
pub fn steady(s: Span) -> String {
    let all = sources();
    match all.place(s) {
        Some((i, by)) => {
            let (f, from) = all.files[all.files.partition_point(|f| f.1 <= i) - 1];
            format!("{} {} {by}", short(&f.path), i - from)
        }
        None => s.to_string(),
    }
}
