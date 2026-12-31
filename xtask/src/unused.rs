use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

// WHY: `frde --used` writes a line for each function with a body: whether the program uses it, whether it was checked, whether a trait
// wants it, its file, its first and last line, and its name.
#[derive(Clone, Copy, Default)]
struct Function {
    used: bool,
    checked: bool,
    of_a_trait: bool,
    last_line: usize,
}
type FileLineAndName = (String, usize, String);

pub fn lists_next_to(program: &Path) -> Vec<PathBuf> {
    let (folder, name) = (program.parent().unwrap(), program.file_name().unwrap().to_string_lossy());
    let mut all: Vec<PathBuf> = fs::read_dir(folder).map(|all| all.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
    all.retain(|f| f.file_name().is_some_and(|f| f.to_string_lossy().strip_prefix(&*name).is_some_and(|f| f.starts_with('.') && f.ends_with(".used"))));
    all.sort();
    all
}

pub fn forget_lists_next_to(program: &Path) -> Result<(), String> {
    lists_next_to(program).iter().try_for_each(|f| fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display())))
}

fn without_dots(path: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for part in path.split('/') {
        match part {
            ".." if out.last().is_some_and(|p| !p.is_empty()) => drop(out.pop()),
            "." => {}
            _ => out.push(part),
        }
    }
    out.join("/")
}

fn read(lists: &[String], root: &str) -> Result<BTreeMap<FileLineAndName, Function>, String> {
    let mut all = BTreeMap::<_, Function>::new();
    for line in lists.iter().flat_map(|l| l.lines()) {
        let [used, checked, of_a_trait, file, first, last, name] = line.split('\t').collect::<Vec<_>>()[..] else { return Err(format!("a line that `frde --used` never writes: {line}")) };
        let whole = if file.starts_with('/') { file.to_string() } else { format!("{root}/frde-lang/{file}") };
        let whole = without_dots(&whole);
        let file = whole.strip_prefix(&format!("{root}/")).unwrap_or(&whole).to_string();
        let number = |n: &str| n.parse::<usize>().map_err(|e| format!("{line}: {e}"));
        let it = all.entry((file, number(first)?, name.to_string())).or_default();
        it.used |= used == "1";
        it.checked |= checked == "1";
        it.of_a_trait |= of_a_trait == "1";
        it.last_line = it.last_line.max(number(last)?);
    }
    Ok(all)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

fn is_ours(file: &str) -> bool {
    ["crates/", "frde-lang/src/", "frde-lang/layers/"].iter().any(|f| file.starts_with(f))
}

// WHY: Rust builds some programs with our layers, and says of nothing in them who uses it. So whatever has its name there counts as used,
// and so does what has its name in such a function.
fn also_used_by_rust(all: &BTreeMap<FileLineAndName, Function>, only_rust_has: &str, text_of: &dyn Fn(&str) -> String) -> BTreeSet<FileLineAndName> {
    let mut left: Vec<_> = all.iter().filter(|((file, ..), f)| !f.used && !f.of_a_trait && is_ours(file)).collect();
    let mut texts = BTreeMap::new();
    let mut named: BTreeSet<String> = words(only_rust_has).map(String::from).collect();
    let mut out = BTreeSet::new();
    loop {
        let (new, others): (Vec<_>, Vec<_>) = left.into_iter().partition(|((_, _, name), _)| named.contains(name));
        if new.is_empty() {
            return out;
        }
        for (at, f) in new {
            let (file, first, _) = at;
            let text = texts.entry(file).or_insert_with(|| text_of(file));
            let its: Vec<&str> = text.lines().skip(first - 1).take(f.last_line + 1 - first).collect();
            named.extend(its.iter().flat_map(|l| words(l)).map(String::from));
            out.insert(at.clone());
        }
        left = others;
    }
}

fn wrong_in(lists: &[String], root: &str, only_rust_has: &str, text_of: &dyn Fn(&str) -> String) -> Vec<String> {
    let all = match read(lists, root) {
        Ok(all) => all,
        Err(why) => return vec![why],
    };
    let rust = also_used_by_rust(&all, only_rust_has, text_of);
    let mut wrong = vec![];
    for (at, f) in &all {
        let (file, line, name) = at;
        if !f.checked {
            wrong.push(format!("`{name}` in {file}:{line} was never checked, because no program uses it, and none that has it was made with `--all`. See `tests` in lang.rs."));
        } else if !f.used && !f.of_a_trait && is_ours(file) && !rust.contains(at) {
            wrong.push(format!("`{name}` in {file}:{line} is used by no program and no test. Remove it, or use it."));
        }
    }
    wrong
}

pub fn problems(root: &Path, programs: &[PathBuf], files: &[String]) -> Vec<String> {
    let mut lists = vec![];
    for p in programs {
        let its = lists_next_to(p);
        if its.is_empty() {
            return vec![format!("{} was made without a list of what it uses.", p.display())];
        }
        for f in its {
            match fs::read_to_string(&f) {
                Ok(list) if !list.is_empty() => lists.push(list),
                Ok(_) => return vec![format!("{} is empty.", f.display())],
                Err(e) => return vec![format!("{}: {e}", f.display())],
            }
        }
    }
    let text_of = |file: &str| fs::read_to_string(root.join(file)).unwrap_or_default();
    let root = root.to_str().expect("a folder with a name that is text");
    let there: BTreeSet<String> = match read(&lists, root) {
        Ok(all) => all.into_keys().map(|(file, ..)| file).collect(),
        Err(why) => return vec![why],
    };
    let only_rust_has = |f: &&String| f.starts_with("xtask/") || f.starts_with("frde-lang/tests/web/") || !there.contains(*f) && is_ours(f) && (f.ends_with(".rs") || f.contains("/examples/"));
    let text: String = files.iter().filter(only_rust_has).map(|f| text_of(f) + "\n").collect();
    wrong_in(&lists, root, &text, &text_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrong(lists: &[&str], rust: &str) -> Vec<String> {
        let text = "fn a() {\n    b()\n}\nfn b() {}\nfn c() { d() }\nfn d() { c() }\nfn e() {}\n";
        let all = wrong_in(&lists.iter().map(|l| l.to_string()).collect::<Vec<_>>(), "/r", rust, &|f| {
            assert_eq!(f, "crates/x/src/lib.frde");
            text.into()
        });
        all.iter().map(|w| w.split('`').nth(1).unwrap().to_string() + if w.contains("never checked") { " unchecked" } else { "" }).collect()
    }
    fn line(used_checked_of_a_trait: [u8; 3], first: usize, last: usize, name: &str) -> String {
        let [u, c, t] = used_checked_of_a_trait;
        format!("{u}\t{c}\t{t}\t../crates/x/src/lib.frde\t{first}\t{last}\t{name}\n")
    }

    #[test]
    fn what_no_program_uses_is_found_also_if_two_only_use_each_other() {
        let one = [line([0, 1, 0], 1, 3, "a"), line([1, 1, 0], 4, 4, "b"), line([0, 1, 0], 5, 5, "c"), line([0, 1, 0], 6, 6, "d"), line([0, 1, 1], 7, 7, "e")].concat();
        assert_eq!(wrong(&[&one], ""), ["a", "c", "d"], "nobody has to use what a trait wants");
        let other = line([1, 1, 0], 1, 3, "a").replace("../crates", "/r/frde-lang/../crates");
        assert_eq!(wrong(&[&one, &other], ""), ["c", "d"], "it's enough if one of them uses it");
    }

    #[test]
    fn what_rust_builds_uses_what_it_names_and_what_that_leads_to() {
        let one = [line([0, 1, 0], 1, 3, "a"), line([0, 1, 0], 4, 4, "b"), line([0, 1, 0], 5, 5, "c")].concat();
        assert_eq!(wrong(&[&one], "x::a(1)"), ["c"]);
        assert_eq!(wrong(&[&one], "x::ab(1)"), ["a", "b", "c"], "only whole names count");
    }

    #[test]
    fn each_function_is_checked_somewhere_also_those_of_others() {
        let (unchecked, checked) = (line([0, 0, 1], 7, 7, "e"), line([0, 1, 1], 7, 7, "e"));
        assert_eq!(wrong(&[&unchecked], ""), ["e unchecked"]);
        assert_eq!(wrong(&[&unchecked, &checked], ""), [""; 0]);
        let of_std = |l: &str| l.replace("../crates/x/src/", "std/");
        assert_eq!(wrong(&[&of_std(&line([0, 0, 0], 7, 7, "e"))], ""), ["e unchecked"]);
        assert_eq!(wrong(&[&of_std(&line([0, 1, 0], 7, 7, "e"))], ""), [""; 0], "std has more than we use");
    }

    #[test]
    fn a_program_has_only_its_own_lists() {
        let dir = std::env::temp_dir().join(format!("fos-used-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        ["a.used", "a.b.used", "ab.used", "a", "a.new"].iter().for_each(|f| fs::write(dir.join(f), "").unwrap());
        assert_eq!(lists_next_to(&dir.join("a")), ["a.b.used", "a.used"].map(|f| dir.join(f)));
        assert_eq!(problems(&dir, &[dir.join("none")], &[]).len(), 1, "without a list nobody knows");
        assert_eq!(problems(&dir, &[dir.join("a")], &[]).len(), 1, "an empty list says nothing");
        forget_lists_next_to(&dir.join("a")).unwrap();
        assert_eq!(lists_next_to(&dir.join("a")), [""; 0].map(PathBuf::from), "one of a layer that isn't in it any more would go on to count");
        assert!(dir.join("ab.used").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
