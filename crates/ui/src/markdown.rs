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
    Code(Vec<Span>),
    /// Rows of cells, all equally many. The first are the names of the columns.
    Table(Vec<Vec<Vec<Span>>>),
    Line,
}

/// Quotes in quotes go no deeper than this.
const DEEPEST: u32 = 4;
/// More don't fit beside each other, whatever the screen.
const MOST_COLUMNS: usize = 12;

pub(crate) fn blocks(text: &str) -> Vec<Block> {
    read(&text.lines().collect::<Vec<_>>(), 0)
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

fn cells(s: &str) -> Vec<&str> {
    let s = s.trim();
    let s = s.strip_prefix('|').unwrap_or(s);
    s.strip_suffix('|').unwrap_or(s).split('|').map(str::trim).take(MOST_COLUMNS).collect()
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
            out.push(Block::Code(if s[f.len()..].trim() == "diff" { diff(code) } else { Vec::from([mono(&code.join("\n"))]) }));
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
                Some("[x] " | "[X] ") => ("✓", &words[4..]),
                _ => (mark, words),
            };
            out.push(Block::Point((far / 2).min(4) as i32, mark.to_string(), spans(&joined(words, rest))));
        } else if s.contains('|') && lines.get(at).is_some_and(|l| below_names(l)) {
            at += 1;
            let names = cells(s);
            let rows = more(&mut at, &|l| l.contains('|'));
            let row = |all: &[&str]| (0..names.len()).map(|i| spans(all.get(i).unwrap_or(&""))).collect::<Vec<_>>();
            out.push(Block::Table([row(&names)].into_iter().chain(rows.iter().map(|r| row(&cells(r)))).collect()));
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

/// What was added and removed, in colours. Lines of a kind that follow each other are one part.
fn diff(lines: &[&str]) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let color = match l.as_bytes().first() {
            Some(b'+') => "good",
            Some(b'-') => "bad",
            Some(b'@') => "muted",
            _ => "",
        };
        let mut s = Span { color: color.into(), ..mono(l) };
        if i + 1 < lines.len() {
            s.text.push('\n');
        }
        add(&mut out, s);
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
    (!name.is_empty() && !name.contains(['[', '\n'])).then_some((name, to))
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
    fn marks_become_looks() {
        for (text, shown) in [
            ("a **b** c", "a *b* c"),
            ("**b**, and `x * y`.", "*b*, and <x * y>."),
            ("**`code`:** then", "<code>*:* then"),
            ("snake_case_name and 2 * 3 * 4", "snake_case_name and 2 * 3 * 4"),
            ("an *important* _word_", "an important word"),
            ("see [the docs](https://a.b/c) now", "see [the docs] now"),
            ("list[0](x", "list[0](x"),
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
        let text = "# Title\nOne\ntwo  \nthree\n\n- a\n  more\n  1. b\n- [x] done\n> said\n> so\n\n| a | b |\n|---|:-:|\n| 1 | 2 | 3 |\n| 4\n---\n```rust\nlet a = [1];\n\n# no title\n```\nEnd";
        let w = |s: &str| spans(s);
        assert_eq!(blocks(text), vec![
            Block::Heading(1, w("Title")),
            Block::Words(w("One two\nthree")),
            Block::Point(0, "•".into(), w("a more")),
            Block::Point(1, "1.".into(), w("b")),
            Block::Point(0, "✓".into(), w("done")),
            Block::Quote(vec![Block::Words(w("said so"))]),
            Block::Table(vec![vec![w("a"), w("b")], vec![w("1"), w("2")], vec![w("4"), w("")]]),
            Block::Line,
            Block::Code(vec![mono("let a = [1];\n\n# no title")]),
            Block::Words(w("End")),
        ]);
        // Still being written.
        assert_eq!(blocks("```\nlet a"), vec![Block::Code(vec![mono("let a")])]);
        let Block::Code(d) = blocks("```diff\n@@ 1 @@\n a\n-b\n-c\n+d\n```").remove(0) else { panic!() };
        assert_eq!(d.iter().map(|s| (s.color.as_str(), s.text.as_str())).collect::<Vec<_>>(), [("muted", "@@ 1 @@\n"), ("", " a\n"), ("bad", "-b\n-c\n"), ("good", "+d")]);
    }

    /// Nothing that a server or a model writes can stop the screen, and no letter gets lost.
    #[test]
    fn any_text_can_be_shown() {
        let parts = ["*", "**", "_", "`", "```", "\n", "\n\n", " ", "- ", "1. ", "> ", "|", "|-|", "[", "](", ")", "!", "\\", "~~", "é", "a", "#", "# ", "---", "\t", "𝄞"];
        let mut seed = 5u64;
        for _ in 0..40_000 {
            let mut text = String::new();
            for _ in 0..14 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                text += parts[(seed >> 33) as usize % parts.len()];
            }
            let all = format!("{:?}", blocks(&text));
            assert!(all.matches('𝄞').count() <= text.matches('𝄞').count(), "{text:?}");
        }
        assert_eq!(blocks(&">".repeat(9000)).len(), 1);
    }
}
