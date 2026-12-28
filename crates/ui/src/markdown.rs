//! Text with Markdown marks, as language models write it, in blocks for `preset`.
//! It's shown as well as it can be: a mark that means nothing stays as it is, and
//! one that isn't closed yet, because more is still coming, counts up to the end.
use crate::prim::Span;
use alloc::{string::{String, ToString}, vec::Vec};

#[derive(Debug, PartialEq)]
pub(crate) enum Block {
    Heading(usize, Vec<Span>),
    Words(Vec<Span>),
    /// How far in, what stands before it, and what it says.
    Point(i32, String, Vec<Span>),
    Quote(Vec<Block>),
    /// What language it's in, if that was said.
    Code(String, Vec<Span>),
    Diff(Vec<Change>),
    /// Rows of cells, all equally many. The first are the names of the columns.
    Table(Vec<Vec<Vec<Span>>>),
    Line,
}

/// A line of what changed.
#[derive(Debug, PartialEq)]
pub(crate) struct Change {
    /// `+`, `-`, a space for one that stayed, or `@` where lines are left out.
    pub mark: char,
    /// Its number, in the new text if it's there, and else in the old one.
    pub line: Option<u32>,
    pub text: Vec<Span>,
}

/// What stands before something that is done, and before what isn't yet.
pub(crate) const DONE: &str = "✓";
pub(crate) const OPEN: &str = "☐";
/// Quotes in quotes go no deeper than this.
const DEEPEST: u32 = 4;
/// More don't fit beside each other, whatever the screen.
const MOST_COLUMNS: usize = 12;

pub(crate) fn blocks(text: &str) -> Vec<Block> {
    read(&text.lines().collect::<Vec<_>>(), 0)
}

/// Make these words stand out, wherever they are. They are in small letters.
pub(crate) fn mark(all: &mut [Block], words: &str) {
    if words.is_empty() {
        return;
    }
    for b in all {
        match b {
            Block::Heading(_, s) | Block::Words(s) | Block::Point(_, _, s) => seek(s, words, true),
            Block::Code(_, s) => seek(s, words, false),
            Block::Quote(all) => mark(all, words),
            Block::Table(rows) => rows.iter_mut().flatten().for_each(|s| seek(s, words, true)),
            Block::Diff(_) | Block::Line => {}
        }
    }
}

/// With `names`, one in code between other words stays in one piece.
fn seek(spans: &mut Vec<Span>, words: &str, names: bool) {
    let mut out = Vec::new();
    for s in core::mem::take(spans) {
        let low = s.text.to_lowercase();
        if names && s.mono {
            out.push(Span { sought: low.contains(words), ..s });
            continue;
        }
        let mut at = 0;
        // Some letters get longer in small ones, and then the places aren't the same.
        while let Some(next) = low[at..].find(words).filter(|_| low.len() == s.text.len()) {
            let (from, to) = (at + next, at + next + words.len());
            if !s.text.is_char_boundary(from) || !s.text.is_char_boundary(to) {
                break;
            }
            if from > at {
                out.push(Span { text: s.text[at..from].into(), ..s.clone() });
            }
            out.push(Span { text: s.text[from..to].into(), sought: true, ..s.clone() });
            at = to;
        }
        if at < s.text.len() {
            out.push(Span { text: s.text[at..].into(), ..s });
        }
    }
    *spans = out;
}

/// `>` or a point goes on in the lines after it, up to an empty one or another kind.
fn begins(line: &str) -> bool {
    let s = line.trim_start();
    fence(s).is_some() || heading(s).is_some() || s.starts_with('>') || point(s).is_some() || rule(s)
}

fn fence(s: &str) -> Option<&str> {
    ["```", "~~~"].into_iter().find(|f| s.starts_with(f))
}

fn heading(s: &str) -> Option<(usize, &str)> {
    let rest = s.trim_start_matches('#');
    let deep = s.len() - rest.len();
    ((1..=6).contains(&deep) && rest.starts_with(' ')).then(|| (deep, rest.trim().trim_end_matches('#').trim_end()))
}

/// What stands before something in a list, and the rest.
fn point(s: &str) -> Option<(&str, &str)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    let mark = match s.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if (1..=4).contains(&digits) => digits + 1,
        _ => return None,
    };
    let (mark, rest) = s.split_at(mark);
    (rest.is_empty() || rest.starts_with(' ')).then(|| (mark, rest.trim()))
}

fn rule(s: &str) -> bool {
    let marks = || s.chars().filter(|c| *c != ' ');
    marks().count() >= 3 && ['-', '*', '_'].iter().any(|m| marks().all(|c| c == *m))
}

/// What is in a row, in at most so many cells. The last one takes all that is left.
fn cells(s: &str, most: usize) -> Vec<&str> {
    let s = s.trim();
    let s = s.strip_prefix('|').unwrap_or(s);
    s.strip_suffix('|').unwrap_or(s).splitn(most, '|').map(str::trim).collect()
}

/// The line below the names of the columns of a table.
fn below_names(s: &str) -> bool {
    s.contains('|') && s.contains('-') && s.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn read(lines: &[&str], deep: u32) -> Vec<Block> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let (s, far) = (line.trim_start(), line.len() - line.trim_start().len());
        at += 1;
        // The lines after this one that belong to it.
        let more = |at: &mut usize, goes: &dyn Fn(&str) -> bool| {
            let from = *at;
            *at += lines[from..].iter().take_while(|l| goes(l)).count();
            &lines[from..*at]
        };
        if s.is_empty() {
            continue;
        } else if let Some(f) = fence(s) {
            let code = more(&mut at, &|l| !l.trim_start().starts_with(f));
            at += 1;
            let about = s[f.len()..].trim_matches(['`', '~', ' ']).to_lowercase();
            let mut about = about.split([' ', ',', '{']);
            let language = about.next().unwrap_or("");
            out.push(match language {
                // What follows can be the language of the file that changed.
                "diff" | "patch" => Block::Diff(diff(code, about.next().unwrap_or(""))),
                _ => {
                    let code = code.join("\n").replace('\t', "    ");
                    Block::Code(language.into(), painted(language, &code))
                }
            });
        } else if let Some((deep, words)) = heading(s) {
            out.push(Block::Heading(deep, spans(words)));
        } else if rule(s) {
            out.push(Block::Line);
        } else if s.starts_with('>') && deep < DEEPEST {
            at -= 1;
            let inside = more(&mut at, &|l| l.trim_start().starts_with('>'));
            let inside: Vec<&str> = inside.iter().map(|l| l.trim_start()[1..].strip_prefix(' ').unwrap_or(&l.trim_start()[1..])).collect();
            out.push(Block::Quote(read(&inside, deep + 1)));
        } else if let Some((mark, words)) = point(s) {
            let rest = more(&mut at, &|l| l.starts_with(' ') && !l.trim().is_empty() && !begins(l));
            let mark = if mark.len() == 1 { "•" } else { mark };
            let (mark, words) = match words.get(..4) {
                Some("[x] " | "[X] ") => (DONE, &words[4..]),
                Some("[ ] ") => (OPEN, &words[4..]),
                _ => (mark, words),
            };
            out.push(Block::Point((far / 2).min(4) as i32, mark.to_string(), spans(&joined(words, rest))));
        } else if s.contains('|') && lines.get(at).is_some_and(|l| below_names(l)) {
            at += 1;
            let names = cells(s, MOST_COLUMNS);
            let rows = more(&mut at, &|l| l.contains('|'));
            let row = |all: &[&str]| (0..names.len()).map(|i| spans(all.get(i).unwrap_or(&""))).collect::<Vec<_>>();
            out.push(Block::Table([row(&names)].into_iter().chain(rows.iter().map(|r| row(&cells(r, names.len())))).collect()));
        } else {
            let rest = more(&mut at, &|l| !l.trim().is_empty() && !begins(l));
            out.push(Block::Words(spans(&joined(line, rest))));
        }
    }
    out
}

/// Lines of one paragraph. Only two spaces or a backslash at its end keep a line as it is.
fn joined(first: &str, rest: &[&str]) -> String {
    let mut out = String::from(first.trim_start());
    for l in rest {
        let hard = out.ends_with("  ") || out.ends_with('\\');
        out.truncate(out.trim_end_matches([' ', '\\']).len());
        out.push(if hard { '\n' } else { ' ' });
        out.push_str(l.trim_start());
    }
    out.truncate(out.trim_end().len());
    out
}

fn mono(text: &str) -> Span {
    Span { text: text.replace('\t', "    "), mono: true, ..Default::default() }
}

/// What was added and removed. What Git says about the file itself is left out.
fn diff(lines: &[&str], language: &str) -> Vec<Change> {
    let mut language = language.to_string();
    let mut room = PAINTED;
    let mut out = Vec::new();
    // The number of the next line, before and after. Without a place there are none.
    let mut next: Option<(u32, u32)> = None;
    let parts = lines.iter().any(|l| l.starts_with("@@"));
    let about = ["diff --git", "index ", "--- ", "+++ ", "new file", "deleted file", "old mode", "new mode", "similarity", "rename "];
    for l in lines {
        if l.starts_with("diff --git") {
            next = None;
        }
        if let Some((_, end)) = l.strip_prefix("+++ ").filter(|_| next.is_none()).and_then(|name| name.rsplit_once('.')) {
            language = end.trim().to_lowercase();
        }
        if parts && next.is_none() && (l.is_empty() || about.iter().any(|a| l.starts_with(a))) {
            continue;
        }
        let (mark, rest) = match l.chars().next() {
            Some(m @ ('+' | '-' | ' ')) => (m, &l[1..]),
            Some('@') if l.starts_with("@@") => {
                next = place(l).or(Some((1, 1)));
                ('@', l.splitn(3, "@@").nth(2).unwrap_or(l).trim())
            }
            _ => (' ', *l),
        };
        let line = next.as_mut().filter(|_| mark != '@' && !l.starts_with('\\')).map(|(old, new)| {
            let n = if mark == '-' { *old } else { *new };
            *old = old.saturating_add((mark != '+') as u32);
            *new = new.saturating_add((mark != '-') as u32);
            n
        });
        // Where the code goes on isn't code itself.
        room = room.saturating_sub(rest.len());
        let text = if mark == '@' || room == 0 { Vec::from([mono(rest)]) } else { painted(&language, &rest.replace('\t', "    ")) };
        out.push(Change { mark, line, text });
    }
    out
}

/// Where a part of a change begins, before and after it: `@@ -12,3 +14,5 @@`.
fn place(l: &str) -> Option<(u32, u32)> {
    let mut at = l.split(' ').skip(1).map(|p| p.get(1..)?.split(',').next()?.parse().ok());
    Some((at.next()??, at.next()??))
}

/// Longer code isn't coloured, because each colour is a part to lay out.
const PAINTED: usize = 12 << 10;
/// Words that mean something in most languages that people let agents write.
const KEYWORDS: &str = " abstract and as async await break case catch class const continue crate def default del do dyn elif else end enum except export extends extern false finally fn for from func function if impl import in interface is lambda let loop match mod move mut new nil none not null or package pass private protected pub public raise ref return select self static struct super switch then this throw trait true try type typeof union unsafe use var void where while with yield ";

/// Code in colours, as far as that can be done without knowing the language well.
fn painted(language: &str, code: &str) -> Vec<Span> {
    if matches!(language, "" | "text" | "txt" | "plain" | "md" | "markdown" | "console" | "log" | "output") || code.len() > PAINTED {
        return Vec::from([mono(code)]);
    }
    let comment: &[&str] = match language {
        "py" | "python" | "sh" | "bash" | "zsh" | "shell" | "fish" | "toml" | "yaml" | "yml" | "rb" | "ruby" | "r" | "perl" | "make" | "makefile" | "dockerfile" | "nix" | "elixir" => &["#"],
        "sql" | "lua" | "haskell" | "hs" => &["--"],
        "json" => &[],
        "html" | "xml" | "svg" => &["<!--"],
        "css" | "scss" | "less" => &["/*"],
        _ => &["//", "/*"],
    };
    let style = matches!(language, "css" | "scss" | "less");
    let word = |c: char| c.is_alphanumeric() || c == '_' || style && c == '-';
    let mut out = Vec::new();
    let mut rest = code;
    while let Some(c) = rest.chars().next() {
        let until = |end: &str| rest.find(end).unwrap_or(rest.len());
        let (takes, color) = match c {
            _ if comment.iter().any(|m| rest.starts_with(m)) => {
                let end = if rest.starts_with("/*") { until("*/") + 2 } else if c == '<' { until("-->") + 3 } else { until("\n") };
                (end.min(rest.len()), "muted")
            }
            // In Rust this is also how a lifetime begins.
            '\'' if matches!(language, "rust" | "rs") && !rest.chars().skip(1).take(3).skip(1).any(|c| c == '\'') => (1, ""),
            '"' | '\'' | '`' => {
                let mut escaped = true;
                let end = rest.char_indices().find(|(_, x)| {
                    let ends = !escaped && *x == c || *x == '\n' && c != '`';
                    escaped = !escaped && *x == '\\';
                    ends
                });
                (end.map_or(rest.len(), |(i, x)| i + (x == c) as usize), "green")
            }
            // A colour in a style sheet, and what begins with `@` there.
            '#' if style && rest[1..].chars().take_while(char::is_ascii_hexdigit).count() >= 3 => (rest[1..].find(|c| !word(c)).map_or(rest.len(), |e| e + 1), "orange"),
            '@' if style => (rest[1..].find(|c| !word(c)).map_or(rest.len(), |e| e + 1), "purple"),
            c if style && word(c) => {
                let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
                // What is set has a value up to the end of its line, and not a block, as `a:hover {` has.
                let sets = rest[end..].starts_with(':') && !matches!(rest[end..].find(['{', ';', '}', '\n']).map(|i| &rest[end + i..][..1]), Some("{"));
                let number = c.is_ascii_digit() || c == '-' && rest[1..].starts_with(|c: char| c.is_ascii_digit());
                (end, if number { "orange" } else if sets { "blue" } else { "" })
            }
            c if word(c) => {
                let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
                let known = end < 12 && KEYWORDS.split(' ').any(|k| k.eq_ignore_ascii_case(&rest[..end]) && (language == "sql" || k == &rest[..end] || k == "true" || k == "false" || k == "none"));
                (end, if c.is_ascii_digit() { "orange" } else if known { "purple" } else { "" })
            }
            // All up to where something else could begin.
            _ => (c.len_utf8(), ""),
        };
        add(&mut out, Span { color: color.into(), ..mono(&rest[..takes]) });
        rest = &rest[takes..];
    }
    out
}

fn add(out: &mut Vec<Span>, s: Span) {
    match out.last_mut() {
        _ if s.text.is_empty() => {}
        Some(l) if (l.bold, l.mono, &l.color) == (s.bold, s.mono, &s.color) => l.text.push_str(&s.text),
        _ => out.push(s),
    }
}

/// The marks inside a line.
fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let (mut bold, mut rest) = (false, text);
    let mut before = ' ';
    let words = |s: &str, bold: bool| Span { text: s.into(), bold: bold.then_some(true), ..Default::default() };
    while let Some(c) = rest.chars().next() {
        let (mut takes, mut s) = (c.len_utf8(), words(&rest[..c.len_utf8()], bold));
        match c {
            '\\' if rest[1..].starts_with(|c: char| c.is_ascii_punctuation()) => (takes, s) = (2, words(&rest[1..2], bold)),
            '`' => {
                let ticks = rest.len() - rest.trim_start_matches('`').len();
                let (mark, inside) = rest.split_at(ticks);
                if let Some(end) = inside.find(mark) {
                    (takes, s) = (2 * ticks + end, mono(inside[..end].trim()));
                }
            }
            '*' | '_' => {
                let marks = rest.len() - rest.trim_start_matches(c).len();
                let after = rest[marks..].chars().next().unwrap_or(' ');
                // Marks stand against the word that they are about. Those in the middle of a name don't count.
                let loose = after.is_whitespace() && before.is_whitespace() || c == '_' && before.is_alphanumeric() && after.is_alphanumeric();
                if marks <= 3 && !loose {
                    let closes = !before.is_whitespace() && !after.is_alphanumeric();
                    let pair = closes || rest[marks..].contains(&rest[..marks]);
                    if pair {
                        bold ^= marks >= 2 && (bold || !closes || after.is_ascii_punctuation());
                        (takes, s) = (marks, words("", bold));
                    } else {
                        (takes, s) = (marks, words(&rest[..marks], bold));
                    }
                } else {
                    (takes, s) = (marks, words(&rest[..marks], bold));
                }
            }
            '~' if rest.starts_with("~~") => (takes, s) = (2, words("", bold)),
            '[' | '!' => {
                let from = if c == '!' { 2 } else { 1 };
                if let Some((name, to)) = rest.get(from..).filter(|_| c == '[' || rest.starts_with("![")).and_then(link) {
                    takes = from + name.len() + 2 + to + 1;
                    s = Span { text: name.replace(['`', '*'], ""), color: "blue".into(), bold: bold.then_some(true), ..Default::default() };
                }
            }
            _ => {}
        }
        before = rest[..takes].chars().next_back().unwrap_or(' ');
        add(&mut out, s);
        rest = &rest[takes..];
    }
    out
}

/// The name of a link, and how long its address is. `s` begins after the `[`.
fn link(s: &str) -> Option<(&str, usize)> {
    let end = s.find("](")?;
    let name = &s[..end];
    let to = s[end + 2..].find(')')?;
    // An address has no spaces. Only a title in quotes can come after it.
    let address = s[end + 2..][..to].split_once(char::is_whitespace).is_none_or(|(_, title)| title.starts_with(['"', '\'']));
    (address && !name.is_empty() && !name.contains(['[', '\n'])).then_some((name, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{format, vec};

    fn plain(s: &[Span]) -> String {
        s.iter().map(|s| match (s.mono, s.bold, s.color.is_empty()) {
            (true, ..) => format!("<{}>", s.text),
            (_, Some(true), _) => format!("*{}*", s.text),
            (_, _, false) => format!("[{}]", s.text),
            _ => s.text.clone(),
        }).collect()
    }

    #[test]
    fn what_someone_looks_for_stands_out() {
        let mut all = super::blocks("İ Light\n\nA lighthouse, `/light/on` and the LIGHT");
        super::mark(&mut all, "light");
        let Block::Words(s) = &all[1] else { panic!() };
        let sought: Vec<_> = s.iter().filter(|s| s.sought).map(|s| s.text.as_str()).collect();
        assert_eq!(sought, ["light", "/light/on", "LIGHT"]);
        assert_eq!(s.iter().map(|s| s.text.as_str()).collect::<String>(), "A lighthouse, /light/on and the LIGHT");
    }

    #[test]
    fn marks_become_looks() {
        for (text, shown) in [
            ("a **b** c", "a *b* c"),
            ("**b**, and `x * y`.", "*b*, and <x * y>."),
            ("**`code`:** then", "<code>*:* then"),
            ("snake_case_name and 2 * 3 * 4", "snake_case_name and 2 * 3 * 4"),
            ("an *important* _word_", "an important word"),
            ("see [the docs](https://a.b/c) now", "see [the docs] now"),
            ("list[0](x", "list[0](x"),
            ("f[0](a and b)", "f[0](a and b)"),
            ("[a](b \"so\")", "[a]"),
            ("\\*not\\* ~~old~~", "*not* old"),
            ("`never closed", "`never closed"),
            ("still **writ", "still **writ"),
            ("(**a**)", "(*a*)"),
            ("``a`b``", "<a`b>"),
            ("![a picture](x.png)", "[a picture]"),
        ] {
            assert_eq!(plain(&spans(text)), shown, "{text}");
        }
    }

    #[test]
    fn blocks_are_found() {
        let text = "# Title\nOne\ntwo  \nthree\n\n- a\n  more\n  1. b\n- [x] done\n- [ ] open\n> said\n> so\n\n| a | b |\n|---|:-:|\n| 1 | 2 | 3 |\n| 4\n---\n```rust\nlet a = [1];\n\n# no title\n```\nEnd";
        let w = |s: &str| spans(s);
        assert_eq!(blocks(text), vec![
            Block::Heading(1, w("Title")),
            Block::Words(w("One two\nthree")),
            Block::Point(0, "•".into(), w("a more")),
            Block::Point(1, "1.".into(), w("b")),
            Block::Point(0, "✓".into(), w("done")),
            Block::Point(0, "☐".into(), w("open")),
            Block::Quote(vec![Block::Words(w("said so"))]),
            Block::Table(vec![vec![w("a"), w("b")], vec![w("1"), w("2 | 3")], vec![w("4"), w("")]]),
            Block::Line,
            Block::Code("rust".into(), painted("rust", "let a = [1];\n\n# no title")),
            Block::Words(w("End")),
        ]);
        // Still being written.
        assert_eq!(blocks("```\nlet a"), vec![Block::Code(String::new(), vec![mono("let a")])]);
        let Block::Diff(d) = blocks("```diff\ndiff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,2 +5,2 @@ fn a()\n a\n-b\n-c\n+d\n--- e\n```").remove(0) else { panic!() };
        let plain = |s: &[Span]| s.iter().map(|s| s.text.clone()).collect::<String>();
        let d: Vec<_> = d.iter().map(|c| (c.mark, c.line, plain(&c.text))).collect();
        assert_eq!(d, [('@', None, "fn a()"), (' ', Some(5), "a"), ('-', Some(4), "b"), ('-', Some(5), "c"), ('+', Some(6), "d"), ('-', Some(6), "-- e")].map(|(m, l, t)| (m, l, t.to_string())));
        let Block::Diff(d) = blocks("```diff\n+a\nb\n--- c\n```").remove(0) else { panic!() };
        assert_eq!(d.iter().map(|c| (c.mark, c.line, plain(&c.text))).collect::<Vec<_>>(), [('+', None, "a"), (' ', None, "b"), ('-', None, "-- c")].map(|(m, l, t)| (m, l, t.to_string())));
        // It's coloured as what it is, which its name or whoever shows it says.
        for text in ["```diff\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n+let a\n```", "```diff rs\n+let a\n```"] {
            let Block::Diff(d) = blocks(text).remove(0) else { panic!() };
            assert_eq!(d.last().unwrap().text[0].color, "purple", "{text}");
        }
    }

    #[test]
    fn code_has_colours() {
        let shown = |language: &str, code: &str| painted(language, code).iter().map(|s| if s.color.is_empty() { s.text.clone() } else { format!("{}<{}>", &s.color[..1], s.text) }).collect::<String>();
        assert_eq!(shown("rust", "let a: &'a str = \"x\\\"y\"; // it's\n'c' 12"), "p<let> a: &'a str = g<\"x\\\"y\">; m<// it's>\ng<'c'> o<12>");
        assert_eq!(shown("python", "if None: # no\n  print('never closed\nx"), "p<if> p<None>: m<# no>\n  print(g<'never closed>\nx");
        assert_eq!(shown("sql", "SELECT a FROM b -- c"), "p<SELECT> a p<FROM> b m<-- c>");
        assert_eq!(shown("ts", "/* a\nb */ letter"), "m</* a\nb */> letter");
        assert_eq!(shown("", "let a"), "let a");
        assert_eq!(shown("css", "a:not(.b) { color: #1f2a37; top:-2px } @media x"), "a:not(.b) { b<color>: o<#1f2a37>; b<top>:o<-2px> } p<@media> x");
        assert_eq!(shown("js", "/* never"), "m</* never>");
    }

    /// Every word of a text is one of its own, so that it can be found again.
    fn nonsense(parts: &[&str], seed: &mut u64) -> String {
        let mut text = String::new();
        for n in 0..14 {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            match parts[(*seed >> 33) as usize % parts.len()] {
                "word" => text.push(char::from_u32(0x4e00 + n).unwrap()),
                part => text += part,
            }
        }
        text
    }
    fn is_word(c: &char) -> bool {
        ('\u{4e00}'..='\u{4e20}').contains(c)
    }
    fn said(all: &[Block]) -> String {
        let row = |s: &[Span]| s.iter().map(|s| s.text.as_str()).collect::<String>();
        all.iter().map(|b| match b {
            Block::Heading(_, s) | Block::Words(s) | Block::Point(_, _, s) => row(s),
            Block::Code(language, s) => language.clone() + &row(s),
            Block::Quote(all) => said(all),
            Block::Diff(all) => all.iter().map(|c| row(&c.text)).collect(),
            Block::Table(rows) => rows.iter().flatten().map(|s| row(s)).collect(),
            Block::Line => String::new(),
        }).collect()
    }

    /// Nothing that a server or a model writes can stop the screen, and no word gets lost or said twice.
    /// Left out are only where a link leads, and what is said about code beside its language.
    #[test]
    fn any_text_can_be_shown() {
        let marks = ["*", "**", "_", "`", "```", "\n", "\n\n", " ", "- ", "1. ", "> ", "|", "|-|", "[", "](", ")", "!", "\\", "~~", "word", "word", "word", "a", "#", "# ", "---", "\t"];
        let mut seed = 5u64;
        let mut words = 0;
        for _ in 0..60_000 {
            let text = nonsense(&marks, &mut seed);
            let all = said(&blocks(&text));
            let beside = |l: &str, w: char| fence(l.trim_start_matches(['>', ' ', '\t'])).is_some() && l.contains(w);
            for w in text.chars().filter(is_word) {
                let leads = text.split_whitespace().any(|t| t.split_once(w).is_some_and(|(a, b)| a.contains("](") && b.contains(')')));
                let times = all.matches(w).count();
                assert!(times == 1 || times == 0 && (leads || text.lines().any(|l| beside(l, w))), "{w} is there {times} times: {text:?} became {all:?}");
                words += times;
            }
        }
        assert!(words > 50_000, "{words}");
        // The same for code and for changes, where only what Git says about files and places is left out.
        let code = ["'", "\"", "`", "\\", "/*", "*/", "//", "#", "--", "<!--", "-->", "\n", " ", "let", "word", "word", "1", "𝄞", "@@ -", "@@ -1 +1 @@", "@", "+", "-"];
        for i in 0..20_000 {
            let text = nonsense(&code, &mut seed);
            let language = ["rust", "js", "python", "sql", "html", "json", "css"][i % 7];
            assert_eq!(painted(language, &text).iter().map(|s| s.text.as_str()).collect::<String>(), text, "{language}");
            let all = said(&[Block::Diff(diff(&text.lines().collect::<Vec<_>>(), language))]);
            for l in text.lines().filter(|l| !l.starts_with("--- ") && !l.starts_with("@@")) {
                l.chars().filter(is_word).for_each(|w| assert_eq!(all.matches(w).count(), 1, "{w}: {text:?} became {all:?}"));
            }
        }
        assert_eq!(blocks(&">".repeat(9000)).len(), 1);
    }
}
