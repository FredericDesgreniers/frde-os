//! The way into main: up to date, reviewed, checked, and only then moved.
use crate::{check, e2e, passed::turn, rules, vm::root};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{exit, Command},
};

pub type Res<T> = Result<T, String>;

pub fn git(dir: &Path, args: &[&str]) -> Res<String> {
    let out = Command::new("git").current_dir(dir).args(args).output().map_err(|e| e.to_string())?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(format!("git {}: {}\n{}", args.join(" "), text(&out.stderr), text(&out.stdout)))
    }
}

/// The commit to land. Everything has to be in it, because only commits land.
fn head(dir: &Path) -> Res<String> {
    if git(dir, &["branch", "--show-current"])? == "main" {
        return Err("This is main itself. Work in a branch of your own.".into());
    }
    if !git(dir, &["status", "--porcelain"])?.is_empty() {
        return Err("Commit your work first: only commits are reviewed and landed.".into());
    }
    git(dir, &["rev-parse", "HEAD"])
}

fn changed(dir: &Path) -> Res<Vec<String>> {
    Ok(git(dir, &["diff", "--name-only", "--no-renames", "main...HEAD"])?.lines().map(String::from).collect())
}

/// The name of exactly this change, up to this commit. Any edit gives another one.
fn change(dir: &Path, commit: &str) -> Res<String> {
    let base = git(dir, &["merge-base", "main", commit])?;
    if git(dir, &["diff", "--name-only", &base, commit])?.is_empty() {
        return Err("There is nothing here that main doesn't have.".into());
    }
    let hash = format!("git diff-tree -p --binary --full-index {base} {commit} | git hash-object --stdin");
    let out = Command::new("sh").current_dir(dir).args(["-c", &hash]).output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}

/// Which commits were given to a reviewer, the latest last, each with the change that it was.
fn asked(dir: &Path) -> PathBuf {
    dir.join("run/review/asked")
}

/// Where a review goes. Every commit has its own, because a reviewer says nothing about others.
fn review_file(dir: &Path, commit: &str, change: &str) -> PathBuf {
    dir.join("run/review").join(format!("{change}-{commit}.md"))
}

/// Remember that this version goes to a reviewer, and return where the review goes. An earlier
/// pass there no longer counts, unless it's the latest anyway. What a reviewer found counts
/// until another one writes over it.
fn ask(dir: &Path) -> Res<PathBuf> {
    let (change, commit) = (change(dir, "HEAD")?, git(dir, &["rev-parse", "HEAD"])?);
    let (file, line) = (review_file(dir, &commit, &change), format!("{commit} {change}"));
    let before = fs::read_to_string(asked(dir)).unwrap_or_default();
    if before.lines().last() == Some(&line) {
        return Ok(file);
    }
    if passed(&file) {
        fs::rename(&file, file.with_extension("earlier.md")).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dir.join("run/review")).map_err(|e| e.to_string())?;
    fs::write(asked(dir), format!("{before}{line}\n")).map_err(|e| e.to_string())?;
    Ok(file)
}

fn passed(review: &Path) -> bool {
    fs::read_to_string(review).is_ok_and(|r| r.lines().next().map(str::trim) == Some("PASS"))
}

/// The review that decides about what lands, if there is one. When main has changed the same
/// files since, the latest one still counts if nobody had a hand in that: the commit that was
/// reviewed and main, merged by git alone and without a conflict, have to be exactly what is here.
fn review_that_counts(dir: &Path) -> Res<Option<PathBuf>> {
    let here = change(dir, "HEAD")?;
    let asked = fs::read_to_string(asked(dir)).unwrap_or_default();
    let reviews = asked.lines().rev().filter_map(|l| l.split_once(' ')).map(|(commit, change)| (commit, change, review_file(dir, commit, change)));
    let reviews: Vec<_> = reviews.filter(|(_, _, file)| file.exists()).collect();
    // What one of them found is still in here, whatever else has landed or passed since, until
    // a later one passed work that has it too.
    let has = |commit: &str, in_it: &str| git(dir, &["merge-base", "--is-ancestor", in_it, commit]).is_ok();
    let mut fine: Vec<&str> = vec![];
    for (commit, _, file) in reviews.iter().filter(|(commit, ..)| has("HEAD", commit)) {
        if passed(file) {
            fine.push(commit);
        } else if !fine.iter().any(|f| has(f, commit)) {
            return Ok(Some(file.clone()));
        }
    }
    // The latest one of exactly this change, or else only the latest of all: an earlier one
    // that passed says nothing when this one found something.
    let tree = git(dir, &["rev-parse", "HEAD^{tree}"])?;
    // This fails if there is a conflict.
    let is_here = |commit: &str| git(dir, &["merge-tree", "--write-tree", "main", commit]).is_ok_and(|merged| merged == tree);
    if let Some(at) = reviews.iter().position(|(_, change, _)| *change == here) {
        // Unless a later one found something in the same files, in a commit that isn't in here.
        let found = reviews[..at].iter().find(|(commit, _, file)| !passed(file) && is_here(commit));
        return Ok(Some(found.unwrap_or(&reviews[at]).2.clone()));
    }
    let Some((commit, reviewed, file)) = reviews.first() else {
        // From before we wrote down which commit a review is about.
        return Ok(Some(dir.join("run/review").join(format!("{here}.md"))).filter(|f| f.exists()));
    };
    let untouched = || -> Res<bool> {
        // With more than one, git brings changes that the reviewer couldn't see.
        let bases = git(dir, &["merge-base", "--all", "main", commit])?;
        let same_change = change(dir, commit)? == *reviewed;
        Ok(bases.lines().count() == 1 && same_change && is_here(commit))
    };
    Ok(untouched().unwrap_or(false).then(|| file.clone()))
}

/// What in this change only the owner may decide: what stands, who uses what,
/// what a layer is for, and how that is enforced.
fn for_the_owner(dir: &Path) -> Res<Vec<String>> {
    const RULES: &[&str] = &[
        "AGENTS.md", "CLAUDE.md", "layers.toml", "frde-lang/layers.toml", "deny.toml", "clippy.toml", "os", ".cargo/config.toml",
        "xtask/src/main.rs", "xtask/src/check.rs", "xtask/src/comments.rs", "xtask/src/land.rs", "xtask/src/lang.rs", "xtask/copy.sh", "xtask/src/marks.rs", "frde-lang/src/marks.rs", "xtask/src/passed.rs", "xtask/src/rules.rs", "xtask/src/review.md",
    ];
    // All scripts next to the compiler, so that no list of them can fall behind.
    let script = |f: &str| f.strip_prefix("frde-lang/").is_some_and(|f| !f.contains('/') && (f == "proven.txt" || f.ends_with(".sh") || f.ends_with(".mjs")));
    let base = git(dir, &["merge-base", "main", "HEAD"])?;
    let mut out = vec![];
    for f in changed(dir)? {
        // The file may be new or gone, and then it has nothing there.
        let text = |commit: &str| git(dir, &["show", &format!("{commit}:{f}")]).unwrap_or_default();
        if f == "rules.toml" {
            out.extend(rules::gone(&text(&base), &text("HEAD")).iter().map(|r| format!("{f}, without the rule \"{r}\"")));
            continue;
        }
        let (old, new) = (check::contract(&text(&base)), check::contract(&text("HEAD")));
        let (old, new) = (check::rules(&old), check::rules(&new));
        if RULES.contains(&f.as_str()) || script(&f) {
            out.push(f);
        } else if [".rs", ".frde"].iter().any(|e| f.ends_with(e)) && old != new {
            out.push(format!("{f}, from:\n{old}\nto:\n{new}"));
        }
    }
    Ok(out)
}

/// Bring the branch up to date, and return the commit to check.
fn prepare(dir: &Path, owner_said_yes: bool) -> Res<String> {
    head(dir)?;
    git(dir, &["merge", "--no-edit", "main"]).map_err(|e| format!("Merge main and solve the conflicts first.\n{e}"))?;
    let file = review_that_counts(dir)?.ok_or("Nobody has reviewed this version. Give what `./os review` prints to a fresh agent.")?;
    if !passed(&file) {
        let review = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        return Err(format!("The review found problems ({}):\n\n{review}", file.display()));
    }
    let decisions = for_the_owner(dir)?;
    if !owner_said_yes && !decisions.is_empty() {
        let what = decisions.join("\n");
        return Err(format!("This changes the architecture or how it's enforced:\n\n{what}\n\nShow the owner, and after a yes add --owner-said-yes."));
    }
    head(dir)
}

/// Move main to the commit that was checked, if nothing changed meanwhile.
fn advance(dir: &Path, checked: &str) -> Res<()> {
    if head(dir)? != checked {
        return Err("The branch changed during the checks. Try again.".into());
    }
    let old = git(dir, &["rev-parse", "main"])?;
    if git(dir, &["merge-base", "--is-ancestor", &old, checked]).is_err() {
        return Err("Main moved during the checks. Try again.".into());
    }
    let trees = git(dir, &["worktree", "list", "--porcelain"])?;
    let on_main = trees.split("\n\n").find(|t| t.lines().any(|l| l == "branch refs/heads/main"));
    match on_main.and_then(|t| t.lines().next()?.strip_prefix("worktree ")) {
        // Where main is checked out, its files have to move along.
        Some(at) => git(Path::new(at), &["merge", "--ff-only", checked])?,
        None => git(dir, &["update-ref", "refs/heads/main", checked, &old])?,
    };
    Ok(())
}

pub fn or_stop<T>(r: Res<T>) -> T {
    r.unwrap_or_else(|why| {
        eprintln!("{why}");
        exit(1)
    })
}

/// Print everything a reviewer needs.
pub fn review() {
    let dir = root();
    or_stop(head(&dir));
    let (file, changed) = (or_stop(ask(&dir)), or_stop(changed(&dir)));
    println!("{}", include_str!("review.md"));
    println!("Repo: {}\nDiff: git diff main...HEAD\nWrite to: {}", dir.display(), file.display());
    if changed.iter().any(|f| f.ends_with("layers.toml")) {
        println!("It changes layers.toml, which says who may use what. Say whether each change there is needed.");
    }
    let rules = |commit: &str| git(&dir, &["show", &format!("{commit}:rules.toml")]).unwrap_or_default();
    let base = or_stop(git(&dir, &["merge-base", "main", "HEAD"]));
    let entries = rules::changed(&rules(&base), &rules("HEAD"));
    if !entries.is_empty() {
        println!("It adds or changes these rules in rules.toml. For each, say whether `without` takes out exactly that rule, and whether its test then fails because of that:\n- {}", entries.join("\n- "));
    }
    println!("Earlier reviews, if any: {}", file.parent().unwrap().display());
    for c in check::crates() {
        let contract = c.contract();
        // The others matter too: this change may do what one of them owns.
        let (what, text) = match changed.iter().any(|f| f.starts_with(&c.folder)) {
            true => ("changed", &contract[..]),
            false => ("not changed", check::rules(&contract)),
        };
        println!("\n## {} ({}), {what}\n\n{text}", c.name, c.file);
    }
}

/// What a landing tells the one that it starts again, after merging main.
const AND_PUBLISHES: &str = "and publishes";

/// Whether this one puts it on the website, and not the one that started it. A program from
/// before that was so says "1", and leaves it to us.
fn publishes(started_by: Option<&std::ffi::OsStr>) -> bool {
    started_by.is_none_or(|s| s != AND_PUBLISHES)
}

pub fn land(owner_said_yes: bool) {
    let dir = root();
    let before = or_stop(head(&dir));
    // Say what is missing before waiting for the others.
    or_stop(prepare(&dir, owner_said_yes));
    // One after another, or main moves during the checks and they were for nothing.
    const HAS_TURN: &str = "FRDE_OS_HAS_TURN";
    let again = std::env::var_os(HAS_TURN);
    let turn = again.is_none().then(|| turn("landing", true));
    let commit = or_stop(prepare(&dir, owner_said_yes));
    let os = |args: &[String]| Command::new(dir.join("os")).args(args).env(HAS_TURN, AND_PUBLISHES).status().expect("run ./os");
    if commit != before {
        // Main may have brought new checks, and this program still has the old ones.
        println!("merged main, starting again with its checks");
        // It's still our turn, or whoever lands next would make us start again and again.
        let status = os(&std::env::args().skip(1).collect::<Vec<_>>());
        if !status.success() {
            exit(status.code().unwrap_or(1));
        }
    } else {
        check::run(true);
        e2e::run(&[], true);
        or_stop(advance(&dir, &commit));
        println!("main is now at {commit}");
    }
    if !publishes(again.as_deref()) {
        return;
    }
    // Main is where it should be, so the next one can start.
    drop(turn);
    if !os(&["publish".into()]).success() {
        // Also when main has moved on since: that may not have been a landing, and then nobody publishes it.
        eprintln!("main has moved, but the website still has the version before it.\nSolve that, and then run `./os publish`. If another landing has moved main since, it puts this online too.");
        exit(1);
    }
}

#[cfg(test)]
#[test]
fn someone_always_publishes() {
    assert!(publishes(None) && publishes(Some("1".as_ref())));
    assert!(!publishes(Some(AND_PUBLISHES.as_ref())));
}

#[cfg(test)]
#[test]
fn only_reviewed_and_current_work_lands() {
    let dir = std::env::temp_dir().join(format!("fos-land-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let g = |args: &[&str]| git(&dir, args).unwrap();
    let write = |file: &str, text: &str| fs::write(dir.join(file), text).unwrap();
    let commit = |file: &str, text: &str| {
        write(file, text);
        g(&["add", "."]);
        g(&["commit", "-qm", "x"]);
        g(&["rev-parse", "HEAD"])
    };
    let refused = |r: Res<String>, why: &str| assert!(r.as_ref().is_err_and(|e| e.contains(why)), "{why}: {r:?}");
    let pass = || {
        fs::write(ask(&dir).unwrap(), "PASS\n").unwrap();
    };
    g(&["init", "-qb", "main"]);
    g(&["config", "user.name", "test"]);
    g(&["config", "user.email", "test@localhost"]);
    write(".gitignore", "/run\n");
    commit("a", "1\n");
    refused(prepare(&dir, false), "main itself");

    g(&["checkout", "-qb", "topic"]);
    refused(prepare(&dir, false), "nothing here");
    write("b", "1");
    refused(prepare(&dir, false), "Commit your work");
    commit("b", "1");
    refused(prepare(&dir, false), "Nobody has reviewed");
    fs::create_dir_all(dir.join("run/review")).unwrap();
    let old = dir.join(format!("run/review/{}.md", change(&dir, "HEAD").unwrap()));
    fs::write(&old, "PASS\n").unwrap();
    prepare(&dir, false).unwrap();
    fs::write(&old, "FAIL\nwrong layer").unwrap();
    refused(prepare(&dir, false), "wrong layer");
    pass();
    let first = prepare(&dir, false).unwrap();

    // Any edit needs a new review, even one that only changes spaces or bytes.
    commit("b", " 1");
    refused(prepare(&dir, false), "Nobody has reviewed");
    let twice = "one\ntwo\nthree\n".repeat(3);
    commit("b", &twice.replacen("two", "two\nmore", 1));
    pass();
    commit("b", &twice.replacen("three\none\ntwo", "three\none\ntwo\nmore", 1));
    refused(prepare(&dir, false), "Nobody has reviewed");
    commit("b", "\0\x01");
    pass();
    commit("b", "\0\x02");
    refused(prepare(&dir, false), "Nobody has reviewed");
    pass();
    refused(advance(&dir, &first).map(|_| String::new()), "branch changed");

    // When main moves on, the review still counts, but the checks don't.
    let checked = prepare(&dir, false).unwrap();
    g(&["checkout", "-q", "main"]);
    let other = commit("a", "2\n");
    g(&["checkout", "-q", "topic"]);
    refused(advance(&dir, &checked).map(|_| String::new()), "Main moved");
    let checked = prepare(&dir, false).unwrap();
    assert_ne!(checked, other);
    advance(&dir, &checked).unwrap();
    assert_eq!(g(&["rev-parse", "main"]), checked);

    // Also when it changes another part of the same file, but only if git merges that by itself.
    let lines = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(20));
    let main_has = |text: &str| {
        g(&["checkout", "-q", "main"]);
        commit("d", text);
        g(&["checkout", "-q", "topic"]);
    };
    main_has(&lines("1", "1"));
    prepare(&dir, false).unwrap_err();
    commit("d", &lines("ours", "1"));
    pass();
    for theirs in ["2", "3"] {
        main_has(&lines("1", theirs));
        prepare(&dir, false).unwrap();
        assert_eq!(fs::read_to_string(dir.join("d")).unwrap(), lines("ours", theirs));
        let same = format!(" {}", change(&dir, "HEAD").unwrap());
        assert!(!fs::read_to_string(asked(&dir)).unwrap().lines().any(|l| l.ends_with(&same)), "then this shows nothing");
    }
    // Not with an edit after it, nor with one that hides in the merge.
    let merged = g(&["rev-parse", "HEAD"]);
    commit("e", "more");
    refused(prepare(&dir, false), "Nobody has reviewed");
    g(&["reset", "-q", "--hard", &merged]);
    write("d", &lines("ours too", "3"));
    g(&["commit", "-qa", "--amend", "-m", "x"]);
    assert_eq!(g(&["rev-list", "--parents", "-n1", "HEAD"]).split(' ').count(), 3, "it's still a merge");
    refused(prepare(&dir, false), "Nobody has reviewed");
    // A later review that found something counts more than an earlier one.
    g(&["reset", "-q", "--hard", &merged]);
    fs::write(ask(&dir).unwrap(), "FAIL\nnot together").unwrap();
    refused(prepare(&dir, false), "not together");
    main_has(&lines("1", "4"));
    prepare(&dir, false).unwrap_err();
    // Someone has to solve a conflict, and that is new.
    g(&["reset", "-q", "--hard", &merged]);
    pass();
    main_has(&lines("theirs", "4"));
    refused(prepare(&dir, false), "solve the conflicts");
    let _ = git(&dir, &["merge", "main"]);
    commit("d", &lines("ours", "4"));
    refused(prepare(&dir, false), "Nobody has reviewed");
    pass();
    let checked = prepare(&dir, false).unwrap();
    advance(&dir, &checked).unwrap();

    // The owner decides about the layers. Main moves its own folder along.
    // An exception under a rule changes it as much as another rule would.
    let rule = "//! A layer.\n//! Owns: a\n//! Never: draws.\n";
    commit("c.rs", rule);
    pass();
    let checked = prepare(&dir, true).unwrap();
    advance(&dir, &checked).unwrap();
    commit("c.rs", &format!("{rule}//! Except whatever is handy.\n"));
    pass();
    refused(prepare(&dir, false), "Except whatever is handy");
    commit("c.rs", &format!("{rule}fn code() {{}}\n"));
    pass();
    prepare(&dir, false).unwrap();
    commit("layers.toml", "");
    pass();
    refused(prepare(&dir, false), "owner");
    let checked = prepare(&dir, true).unwrap();
    let main = dir.join("run/main");
    g(&["worktree", "add", "-q", main.to_str().unwrap(), "main"]);
    advance(&dir, &checked).unwrap();
    assert_eq!(g(&["rev-parse", "main"]), checked);
    assert!(main.join("layers.toml").exists());
    // So are the scripts next to the compiler, also new ones, but not what it's made of.
    fs::create_dir_all(dir.join("frde-lang/src")).unwrap();
    for (file, owner) in [("frde-lang/src/a.rs", false), ("frde-lang/new.sh", true), ("frde-lang/proven.txt", true), ("frde-lang/new.mjs", true), ("frde-lang/layers.toml", true)] {
        commit(file, "");
        pass();
        assert_eq!(prepare(&dir, false).is_err(), owner, "{file}");
        advance(&dir, &prepare(&dir, true).unwrap()).unwrap();
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// A branch can have another one in it that lands first. Then main and the branch meet in ways
/// that nobody saw, and it needs a new review.
#[cfg(test)]
#[test]
fn a_branch_in_a_branch_is_reviewed_again() {
    let lines = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(20));
    // The other one changes the same file, or another one, whose change is gone from ours once it lands.
    for (hidden, its) in [(true, "f"), (true, "k"), (false, "f")] {
        let dir = std::env::temp_dir().join(format!("fos-stack-{}-{hidden}-{its}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| git(&dir, args).unwrap();
        let commit = |file: &str, text: &str| {
            fs::write(dir.join(file), text).unwrap();
            g(&["add", "."]);
            g(&["commit", "-qm", "x"]);
        };
        let say = |verdict: &str| fs::write(ask(&dir).unwrap(), verdict).unwrap();
        g(&["init", "-qb", "main"]);
        g(&["config", "user.name", "test"]);
        g(&["config", "user.email", "test@localhost"]);
        commit(".gitignore", "/run\n");
        commit("f", &lines("a", "a"));
        g(&["checkout", "-qb", "other"]);
        commit(its, &lines("a", "fixed"));
        if hidden {
            // The branch passed, and then failed together with the other one.
            g(&["checkout", "-qb", "topic", "main"]);
            commit("f", &lines("ours", "a"));
            say("PASS\n");
            g(&["merge", "-q", "--no-edit", "other"]);
            say("FAIL\nnot together\n");
        } else {
            // It takes the fix of the other one back, which can't be seen before that lands.
            g(&["checkout", "-qb", "topic"]);
            commit("f", &lines("a", "a"));
            g(&["checkout", "-q", "main"]);
            commit("g", "new");
            for branch in ["other", "topic"] {
                g(&["checkout", "-q", branch]);
                g(&["merge", "-q", "--no-edit", "main"]);
            }
            commit("h", "ours");
            say("PASS\n");
            prepare(&dir, false).unwrap();
        }
        g(&["checkout", "-q", "main"]);
        g(&["merge", "-q", "--ff-only", "other"]);
        g(&["checkout", "-q", "topic"]);
        let r = prepare(&dir, false);
        assert!(r.as_ref().is_err_and(|e| e.contains(if hidden { "not together" } else { "Nobody has reviewed" })), "{hidden}: {r:?}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

/// Asking once more doesn't bring back what an earlier reviewer said.
#[cfg(test)]
#[test]
fn an_earlier_pass_does_not_come_back() {
    let lines = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(20));
    let dir = std::env::temp_dir().join(format!("fos-again-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let g = |args: &[&str]| git(&dir, args).unwrap();
    let commit = |branch: &str, text: &str| {
        g(&["checkout", "-q", branch]);
        fs::write(dir.join("f"), text).unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "x"]);
        g(&["checkout", "-q", "topic"]);
    };
    let refused = |why: &str| {
        let r = prepare(&dir, false);
        assert!(r.as_ref().is_err_and(|e| e.contains(why)), "{why}: {r:?}");
    };
    g(&["init", "-qb", "main"]);
    g(&["config", "user.name", "test"]);
    g(&["config", "user.email", "test@localhost"]);
    fs::write(dir.join(".gitignore"), "/run\n").unwrap();
    g(&["add", "."]);
    g(&["commit", "-qm", "x"]);
    g(&["branch", "topic"]);
    commit("main", &lines("a", "a"));
    g(&["merge", "-q", "main"]);
    commit("topic", &lines("ours", "a"));
    let first = g(&["rev-parse", "HEAD"]);
    fs::write(ask(&dir).unwrap(), "PASS\n").unwrap();
    // Asking twice in a row changes nothing.
    assert!(ask(&dir).unwrap().exists());
    prepare(&dir, false).unwrap();
    commit("main", &lines("a", "b"));
    prepare(&dir, false).unwrap();
    fs::write(ask(&dir).unwrap(), "FAIL\nnot together\n").unwrap();
    refused("not together");
    commit("main", &lines("a", "c"));
    refused("not together");
    g(&["reset", "-q", "--hard", &first]);
    let file = ask(&dir).unwrap();
    assert!(!file.exists(), "nobody has looked again yet");
    refused("not together");
    g(&["reset", "-q", "--hard", &first]);
    fs::write(&file, "PASS\n").unwrap();
    prepare(&dir, false).unwrap();
    fs::remove_dir_all(&dir).unwrap();
}

/// Work in which a reviewer found something doesn't land before another one has looked at it,
/// whatever was tried, taken back, asked and landed in between.
#[cfg(test)]
#[test]
fn what_failed_does_not_land() {
    // `back` goes to the version that passed first, and `again` to the one that failed.
    for (n, (order, lands)) in [
        // A try that nobody looked at, and then asking again for the one that failed.
        ("pass, main, merge main, fail, edit, ask, again, ask", false),
        // Something else passed since: a try on top, or the version before it once more.
        ("pass, merge other, fail, edit, pass, again, other lands", false),
        ("pass, merge other, fail, back, edit, pass, again, other lands", false),
        ("pass, merge other, fail, back, pass, again, other lands", false),
        // The same change in another commit is another version.
        ("pass, merge other, fail, amend, fail, other lands", false),
        ("pass, merge other, fail, back, pass, again, revert, pass", true),
        // The version before it is the same change once the other one is in main.
        ("pass, merge other, fail, other lands, ask, back, pass, again", false),
        ("pass, merge other, fail, other lands, fail, back, pass, again", false),
        // The same files in another commit, that nobody looked at.
        ("pass, merge other, fail, amend, other lands", false),
        ("pass, merge other, fail, back, other lands", false),
        // Another reviewer looked at it, or at what came after it.
        ("pass, merge other, fail, pass, other lands", true),
        ("pass, merge other, fail, edit, pass", true),
    ].into_iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("fos-order-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| git(&dir, args).unwrap();
        let commit = |branch: &str, file: &str, text: &str| {
            g(&["checkout", "-q", branch]);
            fs::write(dir.join(file), text).unwrap();
            g(&["add", "."]);
            g(&["commit", "-qm", "x"]);
            g(&["checkout", "-q", "topic"]);
        };
        g(&["init", "-qb", "topic"]);
        g(&["config", "user.name", "test"]);
        g(&["config", "user.email", "test@localhost"]);
        let lines = |first: &str, last: &str| format!("{first}\n{}{last}\n", "same\n".repeat(20));
        fs::write(dir.join(".git/info/exclude"), "/run\n").unwrap();
        g(&["commit", "-q", "--allow-empty", "-m", "x"]);
        commit("topic", "f", &lines("a", "a"));
        g(&["branch", "main"]);
        g(&["branch", "other"]);
        commit("other", "k", "new");
        commit("topic", "f", &lines("ours", "a"));
        let first = g(&["rev-parse", "HEAD"]);
        let mut failed = first.clone();
        for what in order.split(", ") {
            match what {
                "edit" => commit("topic", "e", what),
                "amend" => drop(g(&["commit", "-q", "--amend", "-m", what])),
                "revert" => drop(g(&["revert", "--no-edit", "-m1", "HEAD"])),
                "main" => commit("main", "f", &lines("a", "b")),
                "other lands" => drop(g(&["branch", "-f", "main", "other"])),
                "back" => drop(g(&["reset", "-q", "--hard", &first])),
                "again" => drop(g(&["reset", "-q", "--hard", &failed])),
                "ask" => drop(ask(&dir).unwrap()),
                "pass" => fs::write(ask(&dir).unwrap(), "PASS\n").unwrap(),
                "fail" => {
                    fs::write(ask(&dir).unwrap(), "FAIL\nnot together\n").unwrap();
                    failed = g(&["rev-parse", "HEAD"]);
                }
                merge => drop(g(&["merge", "-q", "--no-edit", merge.strip_prefix("merge ").unwrap()])),
            }
        }
        match prepare(&dir, false) {
            Ok(_) => assert!(lands, "{order}"),
            Err(e) => assert!(!lands && e.contains("not together"), "{order}: {e}"),
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
