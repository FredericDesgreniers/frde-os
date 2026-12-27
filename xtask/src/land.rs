//! The way into main: up to date, reviewed, checked, and only then moved.
use crate::{check, e2e, vm::root};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{exit, Command},
};

type Res<T> = Result<T, String>;

fn git(dir: &Path, args: &[&str]) -> Res<String> {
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

/// Where the review of this change goes. The name comes from the change alone,
/// so it stays the same when main moves on, and any edit needs a new review.
fn review_file(dir: &Path) -> Res<PathBuf> {
    let base = git(dir, &["merge-base", "main", "HEAD"])?;
    let hash = format!("git diff-tree -p --binary --full-index {base} HEAD | git patch-id --verbatim");
    let out = Command::new("sh").current_dir(dir).args(["-c", &hash]).output().map_err(|e| e.to_string())?;
    let out = String::from_utf8_lossy(&out.stdout);
    let id = out.split(' ').next().filter(|id| !id.is_empty()).ok_or("There is nothing here that main doesn't have.")?;
    Ok(dir.join("run/review").join(format!("{id}.md")))
}

/// Bring the branch up to date, and return the commit to check.
fn prepare(dir: &Path, layers_approved: bool) -> Res<String> {
    head(dir)?;
    git(dir, &["merge", "--no-edit", "main"]).map_err(|e| format!("Merge main and solve the conflicts first.\n{e}"))?;
    let file = review_file(dir)?;
    let review = fs::read_to_string(&file)
        .map_err(|_| "Nobody has reviewed this version. Give what `./os review` prints to a fresh agent.".to_string())?;
    if review.lines().next().map(str::trim) != Some("PASS") {
        return Err(format!("The review found problems ({}):\n\n{review}", file.display()));
    }
    if !layers_approved && changed(dir)?.iter().any(|f| f == "layers.toml") {
        return Err("This changes layers.toml. Show the owner that change, and after a yes add --layers-approved.".into());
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

fn or_stop<T>(r: Res<T>) -> T {
    r.unwrap_or_else(|why| {
        eprintln!("{why}");
        exit(1)
    })
}

/// Print everything a reviewer needs.
pub fn review() {
    let dir = root();
    or_stop(head(&dir));
    let (file, changed) = (or_stop(review_file(&dir)), or_stop(changed(&dir)));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    println!("{}", include_str!("review.md"));
    println!("Repo: {}\nDiff: git diff main...HEAD\nWrite to: {}", dir.display(), file.display());
    if changed.iter().any(|f| f == "layers.toml") {
        println!("It changes layers.toml, which says who may use what. Say whether each change there is needed.");
    }
    for c in check::crates() {
        if changed.iter().any(|f| f.starts_with(&c.folder)) {
            println!("\n## {} ({})\n\n{}", c.name, c.file, c.contract());
        }
    }
}

pub fn land(layers_approved: bool) {
    let dir = root();
    let commit = or_stop(prepare(&dir, layers_approved));
    check::run();
    e2e::run(&[]);
    or_stop(advance(&dir, &commit));
    println!("main is now at {commit}");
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
        let f = review_file(&dir).unwrap();
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, "PASS\n").unwrap();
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
    fs::write(review_file(&dir).unwrap(), "FAIL\nwrong layer").unwrap();
    refused(prepare(&dir, false), "wrong layer");
    pass();
    let first = prepare(&dir, false).unwrap();

    // Any edit needs a new review, even one that only changes spaces or bytes.
    commit("b", " 1");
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

    // The owner decides about the layers. Main moves its own folder along.
    commit("layers.toml", "");
    pass();
    refused(prepare(&dir, false), "owner");
    let checked = prepare(&dir, true).unwrap();
    let main = dir.join("run/main");
    g(&["worktree", "add", "-q", main.to_str().unwrap(), "main"]);
    advance(&dir, &checked).unwrap();
    assert_eq!(g(&["rev-parse", "main"]), checked);
    assert!(main.join("layers.toml").exists());
    fs::remove_dir_all(&dir).unwrap();
}
