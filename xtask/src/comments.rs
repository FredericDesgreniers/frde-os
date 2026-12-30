//! Finds comments that say something the code could say itself.
use crate::vm::root;
use std::{fs, path::Path, process::Command};

/// What still has comments from before this rule. Entries only ever leave.
const NOT_YET: &[&str] = &[
    "crates/app/", "crates/effects/", "crates/far/", "crates/harness/", "crates/json-derive/", "crates/json/", "crates/kernel/",
    "crates/layout/", "crates/link/", "crates/log/", "crates/map/", "crates/net/", "crates/picture/", "crates/shell/", "crates/sim/",
    "crates/t3/", "crates/ui/", "crates/vault/", "crates/web/", "extensions/",
    "frde-lang/bench/", "frde-lang/examples/", "frde-lang/layers/", "frde-lang/node.mjs", "frde-lang/page.mjs", "frde-lang/src/", "frde-lang/std/",
    "xtask/",
];
const PROGRAMS_FOR_THE_COMPILER_TO_JUDGE: &str = "frde-lang/tests/";
const READ_BY_TOOLS: &[&str] = &["// <links>"];

#[derive(Debug, PartialEq)]
struct Comment {
    line: usize,
    alone: bool,
    text: String,
}

fn is_word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || *c == '_')
}

struct Reader<'a> {
    code: &'a [char],
    at: usize,
    script: bool,
    counted_to: usize,
    line: usize,
    found: Vec<Comment>,
}

impl Reader<'_> {
    fn ahead(&self, text: &str) -> bool {
        text.chars().enumerate().all(|(i, c)| self.code.get(self.at + i) == Some(&c))
    }
    fn skip_past(&mut self, end: &str) {
        while self.at < self.code.len() && !self.ahead(end) {
            self.at += 1;
        }
        self.at = (self.at + end.len()).min(self.code.len());
    }
    fn skip_quoted(&mut self, quote: char) {
        self.at += 1;
        while let Some(&c) = self.code.get(self.at) {
            if self.script && quote == '`' && self.ahead("${") {
                self.at += 2;
                self.read_code(true);
                continue;
            }
            self.at += if c == '\\' { 2 } else { 1 };
            if c == quote {
                return;
            }
        }
    }
    fn skip_raw_string(&mut self) -> bool {
        let before = self.at.checked_sub(1).and_then(|b| self.code.get(b)).filter(|c| **c != 'b');
        if self.script || self.code[self.at] != 'r' || is_word(before) {
            return false;
        }
        let hashes = self.code[self.at + 1..].iter().take_while(|c| **c == '#').count();
        if self.code.get(self.at + 1 + hashes) != Some(&'"') {
            return false;
        }
        self.at += 2 + hashes;
        self.skip_past(&format!("\"{}", "#".repeat(hashes)));
        true
    }
    fn starts_regex(&self) -> bool {
        let mut before = self.code[..self.at].iter().rev().skip_while(|c| c.is_whitespace());
        let after_return = || before.clone().take(6).eq("nruter".chars().collect::<Vec<_>>().iter());
        self.script && (after_return() || before.next().is_none_or(|c| "(,=:[!&|?{};>".contains(*c)))
    }
    fn skip_regex(&mut self) {
        let mut in_class = false;
        self.at += 1;
        while let Some(&c) = self.code.get(self.at).filter(|c| **c != '\n') {
            self.at += if c == '\\' { 2 } else { 1 };
            match c {
                '[' => in_class = true,
                ']' => in_class = false,
                '/' if !in_class => return,
                _ => {}
            }
        }
    }
    fn keep_comment(&mut self, end: &str) {
        let start = self.at;
        self.skip_past(end);
        if end == "\n" && self.code.get(self.at - 1) == Some(&'\n') {
            self.at -= 1;
        }
        let same_line = self.code[..start].iter().rev().take_while(|c| **c != '\n');
        let alone = same_line.clone().all(|c| c.is_whitespace());
        self.line += self.code[self.counted_to..start].iter().filter(|c| **c == '\n').count();
        self.counted_to = start;
        self.found.push(Comment { line: self.line, alone, text: self.code[start..self.at].iter().collect() });
    }
    fn read_code(&mut self, inside_template: bool) {
        let mut braces = 0;
        while let Some(&c) = self.code.get(self.at) {
            let is_char_literal = || self.code.get(self.at + 1) == Some(&'\\') || self.code.get(self.at + 2) == Some(&'\'');
            match c {
                _ if self.ahead("//") => self.keep_comment("\n"),
                _ if self.ahead("/*") => self.keep_comment("*/"),
                '/' if self.starts_regex() => self.skip_regex(),
                '"' => self.skip_quoted('"'),
                '\'' if self.script || is_char_literal() => self.skip_quoted('\''),
                '`' if self.script => self.skip_quoted('`'),
                '}' if inside_template && braces == 0 => {
                    self.at += 1;
                    return;
                }
                _ if self.skip_raw_string() => {}
                _ => {
                    braces += (c == '{') as i32 - (c == '}') as i32;
                    self.at += 1;
                }
            }
        }
    }
}

fn comments(file: &str, code: &str) -> Vec<Comment> {
    let code: Vec<char> = code.chars().collect();
    let script = file.ends_with("js");
    let mut reader = Reader { code: &code, at: 0, script, counted_to: 0, line: 1, found: vec![] };
    reader.read_code(false);
    reader.found
}

/// Comments on lines right after each other are one.
fn joined(all: Vec<Comment>) -> Vec<Vec<Comment>> {
    let mut out: Vec<Vec<Comment>> = vec![];
    for c in all {
        match out.last_mut().filter(|run| run.last().is_some_and(|l| l.alone && c.alone && l.line + 1 == c.line)) {
            Some(run) => run.push(c),
            None => out.push(vec![c]),
        }
    }
    out
}

fn may_stay(file: &str, comment: &[Comment]) -> bool {
    let first = &comment[0];
    let gives_reason = ["// SAFETY: ", "// WHY: "].iter().any(|kind| first.text.starts_with(kind));
    let is_layer_contract = || first.text.starts_with("//!") && ["src/lib.rs", "src/lib.frde", "src/main.rs", "src/main.frde"].iter().any(|top| file.ends_with(top));
    let describes_extension = || file.starts_with("extensions/") && first.line == 1;
    let is_tested_example = || comment.iter().any(|c| c.text.starts_with("/// ```"));
    let read_by_tool = || READ_BY_TOOLS.contains(&first.text.trim_end());
    gives_reason || is_layer_contract() || describes_extension() || is_tested_example() || read_by_tool()
}

fn refused(file: &str, code: &str) -> Vec<usize> {
    joined(comments(file, code)).iter().filter(|c| !may_stay(file, c)).map(|c| c[0].line).collect()
}

fn judge(files: &[(String, String)], not_yet: &[&str]) -> Vec<String> {
    let mut out = vec![];
    let mut still: Vec<&str> = vec![];
    for (file, code) in files.iter().filter(|(file, _)| !file.starts_with(PROGRAMS_FOR_THE_COMPILER_TO_JUDGE)) {
        let lines = refused(file, code);
        match not_yet.iter().find(|part| file.starts_with(**part)) {
            Some(part) if !lines.is_empty() => still.push(part),
            Some(_) => {}
            None => out.extend(lines.iter().map(|line| {
                format!("{file}:{line} has a comment. Say it with a type, a name or a test. If none of them can, start it with \"// WHY: \", or \"// SAFETY: \" for unsafe code.")
            })),
        }
    }
    out.extend(not_yet.iter().filter(|part| !still.contains(part)).map(|part| format!("{part} has no such comments left. Remove it from NOT_YET in xtask/src/comments.rs.")));
    out
}

pub fn problems() -> Vec<String> {
    let list = Command::new("git").current_dir(root()).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).output().expect("run git");
    let list = String::from_utf8(list.stdout).unwrap();
    let is_code = |f: &&str| [".frde", ".rs", ".js", ".mjs"].iter().any(|end| f.ends_with(end));
    let read = |f: &str| fs::read_to_string(root().join(Path::new(f))).ok().map(|code| (f.to_string(), code));
    let files: Vec<_> = list.split_terminator('\0').filter(is_code).filter_map(read).collect();
    judge(&files, NOT_YET)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_looks_like_a_comment_is_none() {
        for code in ["let a = \"// no\";", "let a = r#\"\" // no\"#;", "let a = br\"\\\"; let b = '\"'; let c = \"// no\";", "fn f<'a>(x: &'a str) { \"\\\" // no\" }", "let a = '\\''; let b = \"// no\";"] {
            assert_eq!(comments("a.frde", code), [], "{code}");
        }
        for code in ["let a = 'https://no';", "let a = `${b ? `//${c}` : {d: 1}.d} // no`;", "let a = /[/]\\/\\//;", "a.split(/\"/); let b = '// no';"] {
            assert_eq!(comments("a.js", code), [], "{code}");
        }
    }

    #[test]
    fn a_comment_is_found_after_whatever_comes_before_it() {
        for code in ["let a = r\"\\\"; // yes", "let a = '\"'; // yes", "f::<'a>(); // yes", "let a = \"\\\\\"; // yes"] {
            assert_eq!(comments("a.rs", code).len(), 1, "{code}");
        }
        for code in ["let a = b / c; // yes", "`${a}`; // yes", "`${ /* yes */ a}`"] {
            assert_eq!(comments("a.js", code).len(), 1, "{code}");
        }
    }

    #[test]
    fn only_reasons_and_contracts_may_stay() {
        let refused_in = |file: &str, code: &str| refused(file, code).len();
        for code in ["// WHY: it's slower\n// the other way.\nlet a = 1;", "// SAFETY: it's ours.\nunsafe {}", "/// ```\n/// f();\n/// ```\nfn f() {}"] {
            assert_eq!(refused_in("crates/a/src/b.frde", code), 0, "{code}");
        }
        for code in ["// Adds one.\na += 1;", "/// Adds one.\nfn f() {}", "//! A part.\n", "a += 1; // Adds one.", "/* one */", "let a = 1; // one\n// WHY: this one may stay\n", "// WHY:\n"] {
            assert_eq!(refused_in("crates/a/src/b.frde", code), 1, "{code}");
        }
        assert_eq!(refused_in("crates/a/src/lib.frde", "//! A layer.\n"), 0);
        assert_eq!(refused_in("extensions/a.js", "// A: an app\n// and more\nlet a;"), 0);
        assert_eq!(refused_in("extensions/a.js", "let a;\n// more"), 1);
    }

    #[test]
    fn what_is_done_stays_done() {
        let files = |code: &str| [("crates/a/src/b.rs".to_string(), code.to_string())];
        assert_eq!(judge(&files("// one"), &["crates/a/"]), [""; 0]);
        assert!(judge(&files("// one"), &[])[0].starts_with("crates/a/src/b.rs:1 has a comment."));
        assert!(judge(&files("let a;"), &["crates/a/"])[0].starts_with("crates/a/ has no such comments left."));
    }
}
