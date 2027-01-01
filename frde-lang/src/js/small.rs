use crate::util::{Map, Set};

#[derive(Clone, PartialEq)]
enum Word<'a> {
    Name(&'a str),
    PartOfOurs(&'a str),
    AsItIs(&'a str),
}
const KEYWORDS: &str = "async await break case export catch class const continue default delete do else extends finally for function get if in instanceof let new null of return set static super switch this throw true try typeof undefined void while false constructor var with enum eval yield";
// WHY: what a script asks for that isn't here, and that nothing in it declares, would get another name and not be found.
pub const OF_THE_BROWSER: &str = "AbortController Array ArrayBuffer BigInt BigUint64Array Boolean CSSStyleSheet DataView DOMPoint Date Error Event EventSource Infinity JSON Map Math MutationObserver NaN Number Object Promise Proxy RegExp Set String Symbol ReadableStream Request Response TextDecoder TextEncoder URL Uint8Array Uint32Array WeakMap clearTimeout console crypto document fetch globalThis location performance process decodeURIComponent queueMicrotask requestAnimationFrame setTimeout WebSocket navigator atob btoa";
// WHY: we put parts of ours on tags, and one with the name of what a tag already has would change that, or be taken for ours.
pub const SHORT_ONES_OF_TAGS: &str = "URL add all alt as ch csp cx cy dir dx dy fr fx fy id in1 in2 k1 k2 k3 k4 low max min r rel rev rx ry src x x1 x2 y y1 y2 z";

fn is_part_of_a_name(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}
fn words(s: &str) -> Vec<Word<'_>> {
    let b = s.as_bytes();
    let mut out: Vec<Word> = vec![];
    let mut texts: Vec<usize> = vec![];
    let mut deep = 0;
    let mut i = 0;
    while i < b.len() {
        let from = i;
        let goes_on_with_a_text = b[i] == b'`' || b[i] == b'}' && texts.last() == Some(&deep);
        if goes_on_with_a_text {
            if b[i] == b'}' { texts.pop(); }
            i += 1;
            while b[i] != b'`' && !(b[i] == b'$' && b[i + 1] == b'{') { i += 1 + (b[i] == b'\\') as usize; }
            if b[i] == b'$' { texts.push(deep); i += 1; }
            i += 1;
            out.push(Word::AsItIs(&s[from..i]));
        } else if b[i] == b'"' {
            i += 1;
            while b[i] != b'"' { i += 1 + (b[i] == b'\\') as usize; }
            i += 1;
            out.push(Word::AsItIs(&s[from..i]));
        } else if b[i] == b'\'' {
            unreachable!("a text in our own scripts has to be in double quotes: {}", &s[i..(i + 40).min(s.len())]);
        } else if b[i].is_ascii_whitespace() {
            i += 1;
        } else if s[i..].starts_with("//") {
            i = s[i..].find('\n').map_or(b.len(), |n| i + n);
        } else if is_part_of_a_name(b[i]) {
            while i < b.len() && is_part_of_a_name(b[i]) { i += 1; }
            let w = &s[from..i];
            let is_a_number = w.as_bytes()[0].is_ascii_digit();
            let is_a_part = matches!(out.last(), Some(Word::AsItIs("." | "?."))) || b.get(i) == Some(&b':');
            let names_one_with_a_number = matches!(w, "get" | "set") && b[i] == b' ' && b[i + 1].is_ascii_digit();
            out.push(if w.len() > 1 && w.ends_with('_') { Word::PartOfOurs(w) } else if is_a_number || is_a_part || names_one_with_a_number { Word::AsItIs(w) } else { Word::Name(w) });
        } else {
            deep += (b[i] == b'{') as usize;
            deep -= (b[i] == b'}') as usize;
            i += if s[i..].starts_with("...") { 3 } else if ["?.", "++", "--"].iter().any(|o| s[i..].starts_with(o)) { 2 } else { s[i..].chars().next().unwrap().len_utf8() };
            out.push(Word::AsItIs(&s[from..i]));
        }
    }
    out
}
fn short(mut n: usize) -> String {
    const FIRST: &[u8] = b"etnraiosclupdfhmgybvkwxETSCRAMPLDOBINFHUGWVkjqzJKXYQZ_$";
    let first: Vec<u8> = FIRST.iter().copied().enumerate().filter(|(i, c)| !FIRST[..*i].contains(c)).map(|c| c.1).collect();
    let mut out = String::from(first[n % first.len()] as char);
    n /= first.len();
    let digits = b"0123456789";
    while n > 0 {
        n -= 1;
        let all = first.len() + digits.len();
        let i = n % all;
        out.push(if i < first.len() { first[i] } else { digits[i - first.len()] } as char);
        n /= all;
    }
    out
}
const NOBODY: usize = usize::MAX;
struct Group {
    around: usize,
    end: usize,
    ends_what_is_declared_in_it: bool,
}
// WHY: what a pattern or the head of a function, a loop or a `catch` declares is still there after the brackets around it.
fn groups(words: &[Word]) -> (Vec<Group>, Vec<usize>) {
    let is = |i: usize, all: &[&str]| matches!(words.get(i), Some(Word::AsItIs(w) | Word::Name(w)) if all.contains(w));
    let mut all = vec![Group { around: NOBODY, end: words.len(), ends_what_is_declared_in_it: true }];
    let mut begun = vec![];
    let mut inside = Vec::with_capacity(words.len());
    let mut now = 0;
    for i in 0..words.len() {
        if is(i, &["(", "[", "{"]) {
            all.push(Group { around: now, end: NOBODY, ends_what_is_declared_in_it: true });
            now = all.len() - 1;
            begun.push(i);
        }
        inside.push(now);
        if is(i, &[")", "]", "}"]) {
            let from = begun.pop().unwrap();
            let is_a_head = is(i, &[")"]) && (is(i + 1, &["="]) && is(i + 2, &[">"]) || is(i + 1, &["{"]) && (from == 0 || !is(from - 1, &["if", "while", "switch"])) || from > 0 && is(from - 1, &["for"]));
            let is_a_pattern = !is(i, &[")"]) && is(i + 1, &["="]) && !is(i + 2, &["=", ">"]);
            all[now].end = i;
            all[now].ends_what_is_declared_in_it = !is_a_head && !is_a_pattern;
            now = all[now].around;
        }
    }
    for g in 1..all.len() {
        all[g].ends_what_is_declared_in_it &= all[all[g].around].ends_what_is_declared_in_it;
    }
    (all, inside)
}
fn by_how_often<K: Clone + Eq + std::hash::Hash>(all: impl Iterator<Item = K>) -> Vec<K> {
    let mut count: Map<K, usize> = Map::default();
    let mut order = vec![];
    for n in all {
        *count.entry(n.clone()).or_insert_with(|| { order.push(n); 0 }) += 1;
    }
    order.sort_by_key(|n| std::cmp::Reverse(count[n]));
    order
}
fn new_names<K: Clone + Eq + std::hash::Hash>(all: impl Iterator<Item = K>, taken: &Set<&str>) -> Map<K, String> {
    let mut free = (0..).map(short).filter(|n| !taken.contains(n.as_str()));
    by_how_often(all).into_iter().map(|n| (n, free.next().unwrap())).collect()
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Whose<'a> {
    Everyone(&'a str),
    NthInItsPlace(usize),
}
// WHY: two names that nobody can see from the same place become the same, and the same again in the next function, which is then easier to compress.
fn whose<'a>(words: &[Word<'a>], stay: &Set<&str>) -> Vec<Option<Whose<'a>>> {
    let (groups, inside) = groups(words);
    let declares = |i: usize| matches!(words[i], Word::Name("function" | "const" | "let" | "class"));
    let mut everyone: Set<&str> = Set::default();
    let mut in_a_pattern = false;
    for i in 1..words.len() {
        if inside[i] == 0 {
            in_a_pattern = false;
        } else if inside[i - 1] == 0 {
            in_a_pattern = declares(i - 1);
        }
        let Word::Name(w) = words[i] else { continue };
        if !stay.contains(w) && (in_a_pattern || inside[i] == 0 && (declares(i - 1) || words[i - 1] == Word::AsItIs(","))) {
            everyone.insert(w);
        }
    }
    let mut piece = 0;
    let mut places: Vec<(usize, usize)> = vec![];
    let mut of_word: Vec<Option<usize>> = vec![None; words.len()];
    let mut in_this_piece: Map<&str, usize> = Map::default();
    for (i, w) in words.iter().enumerate() {
        if inside[i] == 0 && declares(i) {
            piece += 1;
            in_this_piece.clear();
        }
        let Word::Name(w) = w else { continue };
        if stay.contains(w) || everyone.contains(w) { continue }
        let n = *in_this_piece.entry(w).or_insert_with(|| { places.push((inside[i], piece)); places.len() - 1 });
        let mut g = places[n].0;
        while g != 0 && (groups[g].end < i || !groups[g].ends_what_is_declared_in_it) { g = groups[g].around; }
        places[n].0 = g;
        of_word[i] = Some(n);
    }
    let mut first_free: Map<(usize, usize), usize> = Map::default();
    let mut in_place: Vec<Vec<usize>> = vec![vec![]; groups.len()];
    places.iter().enumerate().for_each(|(n, p)| in_place[p.0].push(n));
    let mut nth = vec![0; places.len()];
    let mut ends = vec![0; groups.len()];
    for n in &in_place[0] {
        let free = first_free.entry((0, places[*n].1)).or_insert(0);
        nth[*n] = *free;
        *free += 1;
    }
    let mut piece_of_group: Vec<usize> = vec![0; groups.len()];
    let mut piece = 0;
    for i in 0..words.len() {
        if inside[i] == 0 && declares(i) { piece += 1; }
        piece_of_group[inside[i]] = piece;
    }
    for g in 1..groups.len() {
        let around = groups[g].around;
        let mut free = if around == 0 { first_free.get(&(0, piece_of_group[g])).copied().unwrap_or(0) } else { ends[around] };
        for n in &in_place[g] {
            nth[*n] = free;
            free += 1;
        }
        ends[g] = free;
    }
    words.iter().zip(of_word).map(|(w, n)| match (w, n) {
        (_, Some(n)) => Some(Whose::NthInItsPlace(nth[n])),
        (Word::Name(w), _) if everyone.contains(w) => Some(Whose::Everyone(w)),
        _ => None,
    }).collect()
}
pub fn small(script: &str) -> String {
    let words = words(script);
    let taken: Set<&str> = KEYWORDS.split(' ').chain(OF_THE_BROWSER.split(' ')).collect();
    let whose = whose(&words, &taken);
    let names = new_names(whose.iter().flatten().copied(), &taken);
    let parts_of_others: Set<&str> = words.iter().filter_map(|w| if let Word::AsItIs(w) = w { Some(*w) } else { None }).chain(SHORT_ONES_OF_TAGS.split(' ')).collect();
    let parts = new_names(words.iter().filter_map(|w| if let Word::PartOfOurs(w) = w { Some(*w) } else { None }), &parts_of_others);
    let mut out = String::with_capacity(script.len() / 2);
    for (w, whose) in words.iter().zip(&whose) {
        let w = match w {
            Word::PartOfOurs(w) => &parts[w],
            Word::Name(_) if whose.is_some() => &names[whose.as_ref().unwrap()],
            Word::Name("const") => "let",
            Word::Name("true") => "!0",
            Word::Name("false") => "!1",
            Word::Name("undefined") => "void 0",
            Word::Name(w) | Word::AsItIs(w) => *w,
        };
        let (a, b) = (out.as_bytes().last().copied().unwrap_or(b' '), w.as_bytes()[0]);
        if is_part_of_a_name(a) && is_part_of_a_name(b) || a == b && (a == b'+' || a == b'-') {
            out.push(' ');
        }
        if b == b'}' && a == b';' {
            out.pop();
        }
        out.push_str(w);
    }
    out.push('\n');
    out
}
