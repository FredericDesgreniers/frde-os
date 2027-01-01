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
fn new_names<'a>(all: impl Iterator<Item = &'a str>, taken: &Set<&str>) -> Map<&'a str, String> {
    let mut count: Map<&str, usize> = Map::default();
    let mut order = vec![];
    for n in all {
        *count.entry(n).or_insert_with(|| { order.push(n); 0 }) += 1;
    }
    order.sort_by_key(|n| std::cmp::Reverse(count[n]));
    let mut free = (0..).map(short).filter(|n| !taken.contains(n.as_str()));
    order.into_iter().map(|n| (n, free.next().unwrap())).collect()
}
pub fn small(script: &str) -> String {
    let words = words(script);
    let taken: Set<&str> = KEYWORDS.split(' ').chain(OF_THE_BROWSER.split(' ')).collect();
    let names = new_names(words.iter().filter_map(|w| match w { Word::Name(w) if !taken.contains(w) => Some(*w), _ => None }), &taken);
    let parts_of_others: Set<&str> = words.iter().filter_map(|w| if let Word::AsItIs(w) = w { Some(*w) } else { None }).chain(SHORT_ONES_OF_TAGS.split(' ')).collect();
    let parts = new_names(words.iter().filter_map(|w| if let Word::PartOfOurs(w) = w { Some(*w) } else { None }), &parts_of_others);
    let mut out = String::with_capacity(script.len() / 2);
    for w in &words {
        let w = match w {
            Word::PartOfOurs(w) => &parts[w],
            Word::Name(w) if names.contains_key(w) => &names[w],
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
