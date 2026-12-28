//! Code in more than one file. Before it runs, what a file imports is put in
//! front of it, so an app stays one piece of code that needs no file later.
use crate::{parse::{parse, Import, Names, MAX_MEMORY, PER_TOKEN}, run::Host, start, MAX_WHY};
use alloc::{collections::{BTreeMap, BTreeSet}, format, rc::Rc, string::{String, ToString}, vec, vec::Vec};

/// Comes before each file in the whole, so that errors can say where they are.
const MARK: &str = "//# file ";
/// What code that isn't from a file is called there, before its folder if it has one.
const LOOSE_IN: &str = "the code in ";
/// Imports inside imports. The machine's stack has to hold them.
const MAX_DEPTH: usize = 64;
/// Longer than any path and what comes before it.
const MAX_NAME: usize = 200;
/// What reading a byte of code costs, in steps.
pub const PARSING: u64 = 4;

/// The code with everything it imports. Without imports it's returned as it is.
/// `path` is the file it's from, which decides what `./` means. For code that
/// isn't in a file it's empty, or a folder with a `/` at the end.
pub fn bundle(path: &str, code: &str, host: &dyn Host) -> Result<String, String> {
    // What is wrong may quote any name in it.
    join(path, code, host).map_err(|e| start(&e, MAX_WHY))
}

fn join(path: &str, code: &str, host: &dyn Host) -> Result<String, String> {
    fits(code.len(), 0)?;
    // It has been put together before, and may have been changed since.
    if code.starts_with(MARK) {
        return again(code, host);
    }
    let mut b = Bundle { host, done: BTreeMap::new(), taken: BTreeMap::new(), size: (0, 0), out: String::new() };
    b.add(path, code, 0)?;
    if b.done.len() < 2 {
        return Ok(code.into());
    }
    if marks(&b.out).len() != b.done.len() {
        return Err(format!("a line starts with {MARK:?}, which is only for code that was put together from files"));
    }
    let mut names = Names::default();
    host.spent(PARSING * b.out.len() as u64);
    let whole = parse(&b.out, &mut names);
    // Each file was fine by itself, so only this can go wrong between them.
    if whole.is_err() || names.declares.len() != b.done.values().map(|(count, _)| count).sum::<usize>() {
        return Err("a /* comment is missing its */ in one of the files".into());
    }
    Ok(b.out)
}

/// Reading code takes hundreds of times the memory of its text, so nothing may be read before this.
/// `size` is how many words and signs there are, as far as that's known.
pub fn fits(len: usize, size: usize) -> Result<(), String> {
    if len * 5 + size * PER_TOKEN > MAX_MEMORY {
        return Err("this is too much code for one app, with everything it imports: keep data in files, and the rest in more apps".into());
    }
    Ok(())
}

/// All that such code imports is in it already, and what else it needs can't be
/// added: a file's name there no longer says where it is.
fn again(code: &str, host: &dyn Host) -> Result<String, String> {
    host.spent(PARSING * code.len() as u64);
    let marks = marks(code);
    if marks.iter().any(|(_, file)| file.len() > MAX_NAME) {
        return Err(format!("lines that start with {MARK:?} are only for code that was put together from files"));
    }
    let there: BTreeSet<&str> = marks.iter().map(|(_, file)| &**file).collect();
    let known = |i: &Import| {
        let importer = marks[..marks.partition_point(|(start, _)| *start < i.line)].last().map_or("", |(_, file)| file);
        let importer = importer.strip_prefix(LOOSE_IN).filter(|f| f.ends_with('/')).unwrap_or(importer);
        resolve(importer, &i.from).is_ok_and(|p| there.contains(&*p) || there.contains(&*format!("{p}.js")))
    };
    let mut names = Names::default();
    parse(code, &mut names).map_err(|(line, why)| format!("{}: {why}", place(&marks, line)))?;
    match names.imports.iter().find(|i| !known(i)) {
        Some(i) => Err(format!("{}: this code was put together from files, so it can't import another. Put that code in here", place(&marks, i.line))),
        None => Ok(code.into()),
    }
}

struct Bundle<'a> {
    host: &'a dyn Host,
    /// How many names each file declares at its top level, and which it exports.
    done: BTreeMap<String, (usize, BTreeSet<Rc<str>>)>,
    /// Which file has a name. They share one top level, so there can be only one.
    taken: BTreeMap<Rc<str>, Rc<str>>,
    /// How long the whole will be with every file that was read so far, and of how many words and signs.
    size: (usize, usize),
    out: String,
}

impl Bundle<'_> {
    fn add(&mut self, path: &str, code: &str, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err(format!("files import each other over {MAX_DEPTH} deep: import some of them from an earlier one"));
        }
        let loose = path.is_empty() || path.ends_with('/');
        let called: &Rc<str> = &match path {
            "" => "the code".into(),
            folder if loose => format!("{LOOSE_IN}{folder}").into(),
            file => file.into(),
        };
        // Before it's read and what it imports is too, because all of that is held at once.
        self.size.0 += MARK.len() + called.len() + code.len() + 2;
        fits(self.size.0, self.size.1)?;
        let mut names = Names::default();
        self.host.spent(PARSING * code.len() as u64);
        parse(code, &mut names).map_err(|(line, why)| match loose {
            true => format!("line {line}: {why}"),
            false => format!("{path} line {line}: {why}"),
        })?;
        // Every name in it is held until all are read.
        self.size.1 += names.size;
        fits(self.size.0, self.size.1)?;
        for (name, _) in &names.declares {
            if let Some(other) = self.taken.insert(name.clone(), called.clone()).filter(|o| o != called) {
                return Err(format!("{name} is declared in both {other} and {called}. Files share their names, so rename one"));
            }
        }
        // Known before its imports are read, so files may import each other.
        let exports = names.declares.iter().filter(|(_, exported)| *exported).map(|(name, _)| name.clone()).collect();
        self.done.insert(path.into(), (names.declares.len(), exports));
        let imports = core::mem::take(&mut names.imports);
        drop(names);
        for i in &imports {
            let place = format!("{called} line {}", i.line);
            let (from, code) = self.find(path, &i.from).map_err(|why| format!("{place}: {why}"))?;
            if let Some(code) = code {
                self.add(&from, &code, depth + 1)?;
            }
            for name in &i.names {
                if !self.done[&from].1.contains(name) {
                    return Err(format!("{place}: {from} doesn't export {name}"));
                }
            }
        }
        self.out += &format!("{MARK}{called}\n{code}\n");
        Ok(())
    }

    /// The file that an import means, with its code if it isn't in the whole yet.
    fn find(&self, importer: &str, from: &str) -> Result<(String, Option<String>), String> {
        let path = resolve(importer, from)?;
        let there = [path.clone(), format!("{path}.js")].into_iter().find_map(|p| {
            if self.done.contains_key(&p) {
                return Some((p, None));
            }
            let code = self.host.read(&p)?;
            Some((p, Some(code)))
        });
        there.ok_or_else(|| format!("there's no file {path}"))
    }
}

/// The path that an import means, though it may leave out the `.js`.
fn resolve(importer: &str, from: &str) -> Result<String, String> {
    let mut at: Vec<&str> = vec![];
    if from.starts_with('.') {
        at = importer.split('/').collect();
        at.pop();
    }
    for part in from.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(at.pop().ok_or("that is above the top folder")?),
            p => at.push(p),
        }
    }
    match at.is_empty() {
        true => Err("say which file to import".into()),
        false => Ok(at.join("/")),
    }
}

/// Where the files start in code that was put together, by line.
pub fn marks(code: &str) -> Vec<(u32, Rc<str>)> {
    if !code.starts_with(MARK) {
        return vec![];
    }
    let marks = code.split('\n').zip(1..).filter_map(|(l, n)| Some((n, l.strip_prefix(MARK)?.into())));
    marks.collect()
}

/// A line of the whole, as whoever wrote the files knows it.
pub fn place(marks: &[(u32, Rc<str>)], line: u32) -> String {
    match marks.iter().rev().find(|(start, _)| *start < line) {
        Some((start, file)) => format!("{file} line {}", line - start),
        None => "line ".to_string() + &line.to_string(),
    }
}
