use crate::{ast::{Body, L}, defs, ir::sum, util::*};
use std::sync::{Mutex, OnceLock};

static BODIES: Mutex<Vec<(Span, Span, L<Body>)>> = Mutex::new(vec![]);
pub fn body(open: Span, close: Span, b: L<Body>) {
    BODIES.lock().unwrap().push((open, close, b));
}

pub fn end_of(b: L<Body>) -> Option<Span> {
    static ENDS: OnceLock<Map<usize, Span>> = OnceLock::new();
    ENDS.get_or_init(|| BODIES.lock().unwrap().iter().map(|(_, close, b)| (*b as *const _ as usize, *close)).collect()).get(&(b as *const _ as usize)).copied()
}

// WHY: what someone changes is mostly in one body, and all that others know of a function is outside of it. A place
// that is told by its piece and how far into it stays the same if only other pieces change.
pub struct Piece {
    pub at: u32,
    pub text: &'static str,
    pub body: Option<L<Body>>,
}
pub struct Pieces {
    pub all: Vec<Piece>,
    pub files_with_first_piece: Vec<(&'static File, usize)>,
    starts_with_file: Vec<(u32, usize)>,
}
impl Pieces {
    pub fn with_each_once(own: &Pieces, more: &[&'static File]) -> Pieces {
        let mut all: Vec<&'static File> = own.files_with_first_piece.iter().map(|f| f.0).collect();
        let mut there: Map<(&str, &str), usize> = Map::default();
        let mut same_as_earlier = vec![];
        for f in more {
            let i = *there.entry((&f.path, f.text)).or_insert(all.len());
            if i == all.len() { all.push(f) } else { same_as_earlier.push((f.start, i)) }
        }
        let mut p = Pieces::of(all);
        p.starts_with_file.extend(same_as_earlier);
        p.starts_with_file.sort_unstable();
        p
    }
    fn of(files: Vec<&'static File>) -> Pieces {
        let mut bodies = BODIES.lock().unwrap().clone();
        // WHY: a body that declares something is no piece of its own, because others count on the numbers of what it declares.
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
            let mut end_of_outermost = 0;
            for (from, to, b) in bodies[from..].iter().take_while(|b| b.0.0 <= f.start + f.text.len() as u32) {
                let (from, to) = ((from.0 - f.start) as usize, (to.0 - f.start) as usize + 1);
                if from >= end_of_outermost {
                    cut(from, None);
                    cut(to, Some(*b));
                    end_of_outermost = to;
                }
            }
            cut(f.text.len(), None);
        }
        let mut starts_with_file: Vec<_> = starts.iter().enumerate().map(|(i, f)| (f.0.start, i)).collect();
        starts_with_file.sort_unstable();
        Pieces { all, files_with_first_piece: starts, starts_with_file }
    }
    pub fn piece_and_offset(&self, s: Span) -> Option<(usize, u32)> {
        let (start, file) = *self.starts_with_file[..self.starts_with_file.partition_point(|f| f.0 <= s.0)].last()?;
        let (f, from) = self.files_with_first_piece[file];
        let at = f.start + (s.0 - start);
        if at > f.start + f.text.len() as u32 + 1 {
            return None;
        }
        let to = self.files_with_first_piece.get(file + 1).map_or(self.all.len(), |f| f.1);
        let i = from + self.all[from..to].partition_point(|p| p.at <= at) - 1;
        Some((i, at - self.all[i].at))
    }
    pub fn sum_of_each(&self) -> Vec<u128> {
        each(&self.all, |p| sum(p.text.as_bytes()))
    }
}
pub fn sources() -> &'static Pieces {
    static ALL: OnceLock<Pieces> = OnceLock::new();
    ALL.get_or_init(|| {
        // WHY: which one was read first is luck, and two can have the same name: one that is there as two modules, or what `derive`
        // wrote. The order in which something is declared in them is always the same.
        let mut all: Vec<&'static File> = files().into_iter().filter(|f| defs::is_source(f)).collect();
        let mut first = vec![usize::MAX; all.len()];
        for (n, s) in defs::places_of_all_early_by_number().enumerate() {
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
pub fn steady(s: Span) -> String {
    let all = sources();
    match all.piece_and_offset(s) {
        Some((i, by)) => {
            let (f, from) = all.files_with_first_piece[all.files_with_first_piece.partition_point(|f| f.1 <= i) - 1];
            format!("{} {} {by}", short(&f.path), i - from)
        }
        None => s.to_string(),
    }
}
