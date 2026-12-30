use crate::{land::git, vm::root};
use std::{collections::BTreeSet, fs, path::Path};

const NOT_YET_CLEANED: &str = "xtask/not_yet_cleaned.txt";
const PROGRAMS_FOR_THE_COMPILER_TO_JUDGE: &str = "frde-lang/tests/";
const BRANCHES_FROM_BEFORE_THE_RULE: &[&str] = &["compiled-apps"];

#[derive(Debug, PartialEq)]
struct Comment {
    line: usize,
    alone: bool,
    text: String,
}

fn is_word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || *c == '_')
}

fn closes_all_it_opens(block: &[char]) -> bool {
    let block: String = block.iter().collect();
    block.matches("/*").count() <= block.matches("*/").count()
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
            if self.script && quote != '`' && c == '\n' {
                return;
            }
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
        let before = self.at.checked_sub(1).and_then(|b| self.code.get(b)).filter(|c| !"bc".contains(**c));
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
        while !self.script && end == "*/" && self.at < self.code.len() && !closes_all_it_opens(&self.code[start..self.at]) {
            self.skip_past(end);
        }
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

fn slashes(comment: &Comment) -> &str {
    ["//!", "///"].into_iter().find(|s| comment.text.starts_with(s)).unwrap_or("//")
}

fn joined_when_on_consecutive_lines(all: Vec<Comment>) -> Vec<Vec<Comment>> {
    let mut out: Vec<Vec<Comment>> = vec![];
    for c in all {
        match out.last_mut().filter(|run| run.last().is_some_and(|l| l.alone && c.alone && l.line + 1 == c.line && slashes(l) == slashes(&c))) {
            Some(run) => run.push(c),
            None => out.push(vec![c]),
        }
    }
    out
}

fn is_only_tested_examples(comment: &[Comment]) -> bool {
    let mut inside = false;
    comment.iter().all(|c| match c.text.strip_prefix("/// ```") {
        Some(kind) => {
            inside = !inside;
            ["", "compile_fail", "should_panic"].contains(&kind.trim_end())
        }
        None => inside && slashes(c) == "///",
    })
}

fn is_directly_above_unsafe_code(comment: &[Comment], code: &str) -> bool {
    let after = code.lines().skip(comment.last().unwrap().line).find(|l| !l.trim_start().starts_with("#["));
    comment[0].alone && after.is_some_and(|l| l.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == "unsafe"))
}

fn may_stay(file: &str, code: &str, comment: &[Comment]) -> bool {
    let first = &comment[0];
    let gives_reason = first.text.starts_with("// WHY: ") || first.text.starts_with("// SAFETY: ") && is_directly_above_unsafe_code(comment, code);
    let is_layer_contract = || first.line == 1 && first.text.starts_with("//!") && ["src/lib.rs", "src/lib.frde", "src/main.rs", "src/main.frde"].iter().any(|top| file.ends_with(top));
    let describes_extension = || file.starts_with("extensions/") && first.line == 1;
    gives_reason || is_layer_contract() || describes_extension() || is_only_tested_examples(comment)
}

fn refused(file: &str, code: &str) -> Vec<Vec<Comment>> {
    joined_when_on_consecutive_lines(comments(file, code)).into_iter().filter(|c| !may_stay(file, code, c)).collect()
}

#[derive(Clone)]
struct File {
    name: String,
    code: String,
}

fn refused_lines(files: &[File]) -> BTreeSet<String> {
    files.iter().flat_map(|f| refused(&f.name, &f.code)).flatten().map(|c| c.text).collect()
}

fn judge(files: &[File], before_the_change: &[File], not_yet_cleaned: &[&str]) -> Vec<String> {
    let old = refused_lines(before_the_change);
    let (mut out, mut still) = (vec![], BTreeSet::<&str>::new());
    for File { name, code } in files {
        let part = not_yet_cleaned.iter().find(|part| name.starts_with(**part));
        for comment in refused(name, code) {
            still.extend(part);
            if part.is_none() || comment.iter().any(|c| !old.contains(&c.text)) {
                let line = comment[0].line;
                out.push(format!("{name}:{line} has a comment. Say it with a type, a name or a test. If none of them can, start it with \"// WHY: \", or \"// SAFETY: \" directly above unsafe code."));
            }
        }
    }
    let done = not_yet_cleaned.iter().filter(|part| !still.contains(*part));
    out.extend(done.map(|part| format!("{part} has no such comments left. Remove it from {NOT_YET_CLEANED}.")));
    out
}

fn added(now: &[&str], before: &[&str]) -> Vec<String> {
    let is_new = |part: &&&str| !before.iter().any(|b| part.starts_with(b));
    now.iter().filter(is_new).map(|part| format!("{NOT_YET_CLEANED} has {part}, which was clean before. Clean it, and remove it there.")).collect()
}

fn is_checked(file: &str) -> bool {
    [".frde", ".rs", ".js", ".mjs"].iter().any(|end| file.ends_with(end)) && !file.starts_with(PROGRAMS_FOR_THE_COMPILER_TO_JUDGE)
}

pub fn problems() -> Vec<String> {
    problems_in(&root())
}

fn problems_in(dir: &Path) -> Vec<String> {
    let git_here = |args: &[&str]| git(dir, args).unwrap_or_else(|why| panic!("{why}"));
    let base = git_here(&["merge-base", "main", "HEAD"]);
    let list = |args: &[&str]| -> Vec<String> { git_here(args).split_terminator('\0').filter(|f| is_checked(f)).map(String::from).collect() };
    let now = list(&["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).into_iter();
    let now: Vec<File> = now.filter_map(|name| Some(File { code: fs::read_to_string(dir.join(&name)).ok()?, name })).collect();
    let not_yet_cleaned = fs::read_to_string(dir.join(NOT_YET_CLEANED)).unwrap_or_default();
    let not_yet_cleaned: Vec<&str> = not_yet_cleaned.lines().collect();
    if BRANCHES_FROM_BEFORE_THE_RULE.contains(&&git_here(&["branch", "--show-current"])[..]) {
        let all_count_as_old = &now;
        return judge(&now, all_count_as_old, &not_yet_cleaned);
    }
    let changed_or_gone = list(&["diff", "-z", "--name-only", "--no-renames", "--diff-filter=MD", &base]).into_iter();
    let before: Vec<File> = changed_or_gone.map(|name| File { code: git_here(&["show", &format!("{base}:{name}")]), name }).collect();
    let new = list(&["diff", "-z", "--name-only", "--no-renames", "--diff-filter=A", &base]);
    let untracked = list(&["ls-files", "-z", "--others", "--exclude-standard"]);
    let is_as_before = |f: &&File| !before.iter().any(|b| b.name == f.name) && !new.contains(&f.name) && !untracked.contains(&f.name);
    let as_before: Vec<File> = now.iter().filter(is_as_before).cloned().collect();
    let mut out = judge(&now, &[before, as_before].concat(), &not_yet_cleaned);
    if let Ok(list_before) = git(dir, &["show", &format!("{base}:{NOT_YET_CLEANED}")]) {
        out.extend(added(&not_yet_cleaned, &list_before.lines().collect::<Vec<_>>()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_looks_like_a_comment_is_none() {
        for code in ["let a = \"// no\";", "let a = r#\"\" // no\"#;", "let a = cr#\"\" // no\"#;", "let a = br\"\\\"; let b = '\"'; let c = \"// no\";", "fn f<'a>(x: &'a str) { \"\\\" // no\" }", "let a = '\\''; let b = \"// no\";"] {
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
    fn a_quote_in_the_text_of_a_page_hides_no_later_line() {
        assert_eq!(comments("a.js", "<Text>Don't</Text>\n// yes").len(), 1);
    }

    #[test]
    fn a_block_inside_a_block_ends_with_the_outer_one() {
        assert_eq!(comments("a.rs", "/* a /* b */ c */ let a = \"/*\";").len(), 1);
        assert_eq!(comments("a.js", "/* a /* b */ let c = 1; /* d */").len(), 2);
    }

    #[test]
    fn only_reasons_contracts_and_tested_examples_may_stay() {
        let refused_in = |file: &str, code: &str| refused(file, code).len();
        for code in ["// WHY: it's slower\n// the other way.\nlet a = 1;", "// SAFETY: it's ours.\nunsafe {}", "// SAFETY: it's ours,\n// all of it.\n#[inline]\nlet a = unsafe { b() };", "/// ```\n/// f();\n/// ```\nfn f() {}"] {
            assert_eq!(refused_in("crates/a/src/b.frde", code), 0, "{code}");
        }
        for code in [
            "// Adds one.\na += 1;",
            "/// Adds one.\nfn f() {}",
            "//! A part.\n",
            "a += 1; // Adds one.",
            "/* one */",
            "let a = 1; // one\n// WHY: this one may stay\n",
            "// WHY:\n",
            "// WHY: it's slower\n/// Adds one.\nfn f() {}",
            "/// Adds one.\n/// ```\n/// f();\n/// ```\nfn f() {}",
            "// SAFETY: it adds one.\na += 1;",
            "// SAFETY: it's ours.\na += 1;\nunsafe {}",
            "// SAFETY: it's ours.\nlet unsafely = 1;",
            "/// ```text\n/// Adds one.\n/// ```\nfn f() {}",
        ] {
            assert_eq!(refused_in("crates/a/src/b.frde", code), 1, "{code}");
        }
        assert_eq!(refused_in("crates/a/src/lib.frde", "//! A layer.\n"), 0);
        assert_eq!(refused_in("crates/a/src/lib.frde", "mod b {\n//! Not at the top.\n}"), 1);
        assert_eq!(refused_in("extensions/a.js", "// A: an app\n// and more\nlet a;"), 0);
        assert_eq!(refused_in("extensions/a.js", "let a;\n// more"), 1);
    }

    fn file(name: &str, code: &str) -> [File; 1] {
        [File { name: name.into(), code: code.into() }]
    }

    #[test]
    fn a_cleaned_part_stays_clean() {
        let old = file("crates/a/src/b.rs", "// one");
        assert!(judge(&old, &old, &[])[0].starts_with("crates/a/src/b.rs:1 has a comment."));
        assert!(judge(&file("crates/a/src/b.rs", "let a;"), &old, &["crates/a/"])[0].starts_with("crates/a/ has no such comments left."));
    }

    #[test]
    fn a_part_that_is_not_cleaned_yet_gets_no_new_comments() {
        let old = file("crates/a/src/b.rs", "// one\nlet a;");
        let now = |name: &str, code: &str| judge(&file(name, code), &old, &["crates/a/"]);
        assert_eq!(now("crates/a/src/b.rs", "let a;\n// one"), [""; 0]);
        assert_eq!(now("crates/a/src/moved.rs", "// one"), [""; 0]);
        assert!(now("crates/a/src/b.rs", "// one\nlet a;\n// two")[0].starts_with("crates/a/src/b.rs:3 has a comment."));
        assert!(now("crates/a/src/b.rs", "// one\n// and more")[0].starts_with("crates/a/src/b.rs:1 has a comment."));
    }

    #[test]
    fn the_list_of_what_is_not_cleaned_yet_only_shrinks() {
        assert_eq!(added(&["crates/a/src/", "crates/a/tests/"], &["crates/a/", "crates/b/"]), [""; 0]);
        assert_eq!(added(&["crates/c/"], &["crates/a/"]).len(), 1);
    }

    #[test]
    fn a_branch_is_compared_with_where_it_left_main() {
        let dir = std::env::temp_dir().join(format!("fos-comments-{}", std::process::id()));
        let run = |args: &[&str]| git(&dir, &[&["-c", "user.name=a", "-c", "user.email=a@a"], args].concat()).unwrap();
        let write = |file: &str, code: &str| fs::write(dir.join(file), code).unwrap();
        for folder in ["xtask", "a"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        run(&["init", "-q", "-b", "main"]);
        write(NOT_YET_CLEANED, "a/\n");
        write("a/changed.rs", "// one");
        write("a/same.rs", "// two");
        run(&["add", "."]);
        run(&["commit", "-qm", "a"]);
        run(&["checkout", "-qb", "topic"]);
        write("a/changed.rs", "// one\nlet a;");
        assert_eq!(problems_in(&dir), [""; 0]);
        write("a/changed.rs", "// three");
        write("a/untracked.rs", "// four");
        write(NOT_YET_CLEANED, "a/\nb/\n");
        let found = problems_in(&dir);
        for start in ["a/changed.rs:1 ", "a/untracked.rs:1 ", "b/ has no such comments", "xtask/not_yet_cleaned.txt has b/"] {
            assert!(found.iter().any(|f| f.starts_with(start)), "{start}: {found:?}");
        }
        run(&["add", "."]);
        run(&["commit", "-qm", "b"]);
        let sorted = |found: Vec<String>| found.into_iter().collect::<BTreeSet<_>>();
        assert_eq!(sorted(problems_in(&dir)), sorted(found.clone()));
        assert_eq!(found.len(), 4);

        run(&["checkout", "-qb", BRANCHES_FROM_BEFORE_THE_RULE[0]]);
        write(NOT_YET_CLEANED, "a/\n");
        fs::create_dir_all(dir.join("new")).unwrap();
        write("new/one.rs", "// five");
        let found = problems_in(&dir);
        assert!(found.len() == 1 && found[0].starts_with("new/one.rs:1 "), "it can't leave main with a part that isn't listed: {found:?}");
        write(NOT_YET_CLEANED, "a/\nnew/\n");
        assert_eq!(problems_in(&dir), [""; 0]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
