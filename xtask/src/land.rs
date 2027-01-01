use crate::{check, e2e, passed::{folder_of_all_checkouts, turn}, rules, steps, vm::root};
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

fn commit_with_all_work_in_it(dir: &Path) -> Res<String> {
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

fn name_of_exactly_this_change(dir: &Path, commit: &str) -> Res<String> {
    let base = git(dir, &["merge-base", "main", commit])?;
    if git(dir, &["diff", "--name-only", &base, commit])?.is_empty() {
        return Err("There is nothing here that main doesn't have.".into());
    }
    let hash = format!("git diff-tree -p --binary --full-index {base} {commit} | git hash-object --stdin");
    let out = Command::new("sh").current_dir(dir).args(["-c", &hash]).output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}

// WHY: a queue lands in a folder of its own, and the reviews are where the work was done.
fn folder_of_reviews(dir: &Path) -> PathBuf {
    std::env::var_os("FRDE_REVIEWS").map_or_else(|| dir.join("run/review"), PathBuf::from)
}

fn commits_and_changes_given_to_reviewers(dir: &Path) -> PathBuf {
    folder_of_reviews(dir).join("asked")
}

fn review_of_only_this_commit(dir: &Path, commit: &str, change: &str) -> PathBuf {
    folder_of_reviews(dir).join(format!("{change}-{commit}.md"))
}

fn ask_for_a_review(dir: &Path) -> Res<PathBuf> {
    let (change, commit) = (name_of_exactly_this_change(dir, "HEAD")?, git(dir, &["rev-parse", "HEAD"])?);
    let (file, line) = (review_of_only_this_commit(dir, &commit, &change), format!("{commit} {change}"));
    let before = fs::read_to_string(commits_and_changes_given_to_reviewers(dir)).unwrap_or_default();
    let was_the_last_one_asked_about = before.lines().last() == Some(&line);
    if was_the_last_one_asked_about {
        return Ok(file);
    }
    if says_pass(&file) {
        let where_it_no_longer_counts = file.with_extension("earlier.md");
        fs::rename(&file, where_it_no_longer_counts).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(folder_of_reviews(dir)).map_err(|e| e.to_string())?;
    fs::write(commits_and_changes_given_to_reviewers(dir), format!("{before}{line}\n")).map_err(|e| e.to_string())?;
    Ok(file)
}

fn says_pass(review: &Path) -> bool {
    fs::read_to_string(review).is_ok_and(|r| r.lines().next().map(str::trim) == Some("PASS"))
}

fn review_that_counts(dir: &Path) -> Res<Option<PathBuf>> {
    let here = name_of_exactly_this_change(dir, "HEAD")?;
    let given = fs::read_to_string(commits_and_changes_given_to_reviewers(dir)).unwrap_or_default();
    let latest_first = given.lines().rev().filter_map(|l| l.split_once(' ')).map(|(commit, change)| (commit, change, review_of_only_this_commit(dir, commit, change)));
    let reviews: Vec<_> = latest_first.filter(|(_, _, file)| file.exists()).collect();
    let has = |commit: &str, in_it: &str| git(dir, &["merge-base", "--is-ancestor", in_it, commit]).is_ok();
    let mut passed_later: Vec<&str> = vec![];
    for (commit, _, file) in reviews.iter().filter(|(commit, ..)| has("HEAD", commit)) {
        if says_pass(file) {
            passed_later.push(commit);
            continue;
        }
        let passed_later_with_it = passed_later.iter().any(|later| has(later, commit));
        if !passed_later_with_it {
            return Ok(Some(file.clone()));
        }
    }
    let tree = git(dir, &["rev-parse", "HEAD^{tree}"])?;
    let merges_by_itself_into_what_is_here = |commit: &str| git(dir, &["merge-tree", "--write-tree", "main", commit]).is_ok_and(|merged| merged == tree);
    if let Some(of_exactly_this) = reviews.iter().position(|(_, change, _)| *change == here) {
        let found_later_in_the_same_files = reviews[..of_exactly_this].iter().find(|(commit, _, file)| !says_pass(file) && merges_by_itself_into_what_is_here(commit));
        return Ok(Some(found_later_in_the_same_files.unwrap_or(&reviews[of_exactly_this]).2.clone()));
    }
    let Some((commit, reviewed, file)) = reviews.first() else {
        let from_before_reviews_named_a_commit = folder_of_reviews(dir).join(format!("{here}.md"));
        return Ok(Some(from_before_reviews_named_a_commit).filter(|f| f.exists()));
    };
    let nobody_had_a_hand_in_it = || -> Res<bool> {
        let bases = git(dir, &["merge-base", "--all", "main", commit])?;
        let git_brings_nothing_that_the_reviewer_could_not_see = bases.lines().count() == 1;
        let same_change = name_of_exactly_this_change(dir, commit)? == *reviewed;
        Ok(git_brings_nothing_that_the_reviewer_could_not_see && same_change && merges_by_itself_into_what_is_here(commit))
    };
    Ok(nobody_had_a_hand_in_it().unwrap_or(false).then(|| file.clone()))
}

fn only_the_owner_decides_about(dir: &Path) -> Res<Vec<String>> {
    const ALL_IN_THESE: &[&str] = &[
        "AGENTS.md", "CLAUDE.md", "layers.toml", "frde-lang/layers.toml", "deny.toml", "clippy.toml", "os", ".cargo/config.toml",
        "xtask/src/main.rs", "xtask/src/check.rs", "xtask/src/comments.rs", "xtask/src/land.rs", "xtask/src/lang.rs", "xtask/copy.sh", "xtask/night.sh", "xtask/src/marks.rs", "frde-lang/src/marks.rs", "xtask/src/passed.rs", "xtask/src/rules.rs", "xtask/src/review.md",
    ];
    let is_a_script_next_to_the_compiler = |f: &str| f.strip_prefix("frde-lang/").is_some_and(|f| !f.contains('/') && (f == "proven.txt" || f.ends_with(".sh") || f.ends_with(".mjs")));
    let base = git(dir, &["merge-base", "main", "HEAD"])?;
    let mut out = vec![];
    for f in changed(dir)? {
        let text_or_nothing_if_new_or_gone = |commit: &str| git(dir, &["show", &format!("{commit}:{f}")]).unwrap_or_default();
        if f == "rules.toml" {
            out.extend(rules::gone(&text_or_nothing_if_new_or_gone(&base), &text_or_nothing_if_new_or_gone("HEAD")).iter().map(|r| format!("{f}, without the rule \"{r}\"")));
            continue;
        }
        let (old, new) = (check::contract(&text_or_nothing_if_new_or_gone(&base)), check::contract(&text_or_nothing_if_new_or_gone("HEAD")));
        let (old, new) = (check::rules_from_what_it_owns_on(&old), check::rules_from_what_it_owns_on(&new));
        if ALL_IN_THESE.contains(&f.as_str()) || is_a_script_next_to_the_compiler(&f) {
            out.push(f);
        } else if [".rs", ".frde"].iter().any(|e| f.ends_with(e)) && old != new {
            out.push(format!("{f}, from:\n{old}\nto:\n{new}"));
        }
    }
    Ok(out)
}

fn merge_main_and_name_the_commit_to_check(dir: &Path, owner_said_yes: bool) -> Res<String> {
    commit_with_all_work_in_it(dir)?;
    git(dir, &["merge", "--no-edit", "main"]).map_err(|e| format!("Merge main and solve the conflicts first.\n{e}"))?;
    let file = review_that_counts(dir)?.ok_or("Nobody has reviewed this version. Give what `./os review` prints to a fresh agent.")?;
    if !says_pass(&file) {
        let review = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        return Err(format!("The review found problems ({}):\n\n{review}", file.display()));
    }
    let decisions = only_the_owner_decides_about(dir)?;
    if !owner_said_yes && !decisions.is_empty() {
        let what = decisions.join("\n");
        return Err(format!("This changes the architecture or how it's enforced:\n\n{what}\n\nShow the owner, and after a yes add --owner-said-yes."));
    }
    commit_with_all_work_in_it(dir)
}

fn names_of_documents_built_into_code(dir: &Path) -> Res<Vec<String>> {
    let files = git(dir, &["ls-files", "-z"])?;
    let code = files.split_terminator('\0').filter(|f| [".rs", ".frde"].iter().any(|e| f.ends_with(e))).filter_map(|f| fs::read_to_string(dir.join(f)).ok());
    let statements = |text: String| ["include_str!", "include_bytes!"].iter().flat_map(|i| text.split(i).skip(1).filter_map(|t| t.split(';').next().map(String::from)).collect::<Vec<_>>()).collect::<Vec<_>>();
    let paths = |statement: String| statement.split(['"', '\\']).filter(|t| t.ends_with(".md")).map(|t| t.rsplit('/').next().unwrap_or(t).to_string()).collect::<Vec<_>>();
    Ok(code.flat_map(statements).flat_map(paths).collect())
}

fn changed_between_and_not_only_for_people(dir: &Path, checked: &str, now: &str) -> Res<Vec<String>> {
    let built_in = names_of_documents_built_into_code(dir)?;
    let only_for_people = |f: &str| f.ends_with(".md") && !built_in.iter().any(|name| f.rsplit('/').next() == Some(name));
    Ok(git(dir, &["diff", "--name-only", "--no-renames", checked, now])?.lines().filter(|f| !only_for_people(f)).map(String::from).collect())
}

pub fn is_main_but_for_what_only_people_read(dir: &Path, commit: &str) -> Res<bool> {
    Ok(git(dir, &["merge-base", "--is-ancestor", commit, "main"]).is_ok() && changed_between_and_not_only_for_people(dir, commit, "main")?.is_empty())
}

enum Moved {
    To(String),
    NotYetAsThisCameFromMain(String),
}

fn move_main_to_what_was_checked(dir: &Path, checked: &str, owner_said_yes: bool) -> Res<Moved> {
    if commit_with_all_work_in_it(dir)? != checked {
        return Err("The branch changed during the checks. Try again.".into());
    }
    let mut lands = checked.to_string();
    let old = loop {
        let main = git(dir, &["rev-parse", "main"])?;
        if git(dir, &["merge-base", "--is-ancestor", &main, &lands]).is_ok() {
            break main;
        }
        lands = merge_main_and_name_the_commit_to_check(dir, owner_said_yes)?;
        if let Some(file) = changed_between_and_not_only_for_people(dir, checked, &lands)?.first() {
            return Ok(Moved::NotYetAsThisCameFromMain(file.clone()));
        }
    };
    let trees = git(dir, &["worktree", "list", "--porcelain"])?;
    let where_main_is_checked_out = trees.split("\n\n").find(|t| t.lines().any(|l| l == "branch refs/heads/main"));
    match where_main_is_checked_out.and_then(|t| t.lines().next()?.strip_prefix("worktree ")) {
        Some(its_files_move_along) => git(Path::new(its_files_move_along), &["merge", "--ff-only", &lands])?,
        None => git(dir, &["update-ref", "refs/heads/main", &lands, &old])?,
    };
    Ok(Moved::To(lands))
}

pub fn or_stop<T>(r: Res<T>) -> T {
    r.unwrap_or_else(|why| {
        eprintln!("{why}");
        exit(1)
    })
}

pub fn print_what_a_reviewer_needs() {
    let dir = root();
    or_stop(commit_with_all_work_in_it(&dir));
    let (file, changed) = (or_stop(ask_for_a_review(&dir)), or_stop(changed(&dir)));
    println!("{}", include_str!("review.md"));
    println!("Repo: {}\nDiff: git diff main...HEAD\nWrite to: {}", dir.display(), file.display());
    if changed.iter().any(|f| f.ends_with("layers.toml")) {
        println!("It changes layers.toml, which says who may use what. Say whether each change there is needed.");
    }
    let rules = |commit: &str| git(&dir, &["show", &format!("{commit}:rules.toml")]).unwrap_or_default();
    let base = or_stop(git(&dir, &["merge-base", "main", "HEAD"]));
    let entries = rules::new_or_changed_for_the_reviewer_to_judge(&rules(&base), &rules("HEAD"));
    if !entries.is_empty() {
        println!("It adds or changes these rules in rules.toml. For each, say whether `without` takes out exactly that rule, and whether its test then fails because of that:\n- {}", entries.join("\n- "));
    }
    println!("Earlier reviews, if any: {}", file.parent().unwrap().display());
    for c in check::crates() {
        let contract = c.contract();
        // WHY: also for what didn't change, because this change may do what that owns.
        let (what, text) = match changed.iter().any(|f| f.starts_with(&c.folder)) {
            true => ("changed", &contract[..]),
            false => ("not changed", check::rules_from_what_it_owns_on(&contract)),
        };
        println!("\n## {} ({}), {what}\n\n{text}", c.name, c.file);
    }
}

fn what_the_last_night_found(folder: &Path) -> Option<String> {
    let file = folder.join("frde-os-night-failed");
    let runs_now = fs::File::open(folder.join("frde-os-night-failed.lock")).is_ok_and(|lock| lock.try_lock().is_err());
    (file.is_file() && !runs_now).then(|| format!("The last nightly run of every test on main failed or was stopped: {}\nSolve that before other work. `xtask/night.sh` runs it again.", file.display()))
}

const WHO_STARTED_THIS_ALSO_PUBLISHES: &str = "and publishes";

fn publishes(said_by_who_started_this: Option<&std::ffi::OsStr>) -> bool {
    said_by_who_started_this.is_none_or(|s| s != WHO_STARTED_THIS_ALSO_PUBLISHES)
}

pub fn land(owner_said_yes: bool) {
    let dir = root();
    let before = or_stop(commit_with_all_work_in_it(&dir));
    let merge_or_say_what_is_missing = || or_stop(merge_main_and_name_the_commit_to_check(&dir, owner_said_yes));
    // WHY: also before our turn, or who misses something only hears it after waiting for the others.
    merge_or_say_what_is_missing();
    const HAS_TURN: &str = "FRDE_OS_HAS_TURN";
    let again = std::env::var_os(HAS_TURN);
    // WHY: the queue needs the turn too, so whoever has it already would wait for the queue, and the queue for them.
    if again.is_none() {
        let words = ["add", "--owner-said-yes"];
        steps::let_the_queue_do_it_if_this_computer_has_one(if owner_said_yes { &words } else { &words[..1] });
    }
    // WHY: one after another, or each has to check again what the others changed meanwhile.
    let turn_until_main_has_moved = again.is_none().then(|| turn("landing", true));
    let commit = merge_or_say_what_is_missing();
    let os = |args: &[String]| Command::new(dir.join("os")).args(args).env(HAS_TURN, WHO_STARTED_THIS_ALSO_PUBLISHES).status().expect("run ./os");
    let start_again_in_the_same_turn = || {
        let status = os(&std::env::args().skip(1).collect::<Vec<_>>());
        if !status.success() {
            exit(status.code().unwrap_or(1));
        }
    };
    if commit != before {
        println!("merged main, starting again with its checks");
        start_again_in_the_same_turn();
    } else {
        check::run(true);
        e2e::run(&[], true);
        match or_stop(move_main_to_what_was_checked(&dir, &commit, owner_said_yes)) {
            Moved::To(commit) => {
                println!("main is now at {commit}");
                what_the_last_night_found(&folder_of_all_checkouts()).inspect(|found| println!("{found}"));
            }
            Moved::NotYetAsThisCameFromMain(file) => {
                println!("main moved during the checks, and {file} changed there. Merged it, and checking what that could have changed");
                start_again_in_the_same_turn();
            }
        }
    }
    let a_queue_publishes_once_nobody_waits = steps::a_queue_started_this();
    if a_queue_publishes_once_nobody_waits || !publishes(again.as_deref()) {
        return;
    }
    drop(turn_until_main_has_moved);
    if !os(&["publish".into()]).success() {
        // WHY: also when main has moved on since: that may not have been a landing, and then nobody publishes it.
        eprintln!("main has moved, but the website still has the version before it.\nSolve that, and then run `./os publish`. If another landing has moved main since, it puts this online too.");
        exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_says_so_from_a_night_that_failed_or_was_stopped_until_one_is_fine() {
        let r = Repo::with_a_topic("night");
        r.g(&["checkout", "-q", "main"]);
        fs::create_dir_all(r.0.join("xtask")).unwrap();
        r.write("xtask/night.sh", include_str!("../night.sh"));
        r.commit("os", "#!/bin/sh\necho \"$@\" > ~/asked; until [ -e ~/end ]; do sleep 0.01; done; exit $(cat ~/end)\n");
        r.g(&["update-index", "--chmod=+x", "os"]);
        r.g(&["commit", "-qm", "x"]);
        r.g(&["checkout", "-qf", "topic"]);
        r.g(&["checkout", "-q", "main"]);
        let home = r.0.join("run");
        fs::create_dir_all(&home).unwrap();
        let begin = || Command::new("sh").arg(r.0.join("xtask/night.sh")).env("HOME", &home).spawn().unwrap();
        let says_something = || what_the_last_night_found(&r.0.join(".git")).is_some();
        let ends_with = |code: &str| {
            fs::write(home.join("end"), code).unwrap();
            begin().wait().unwrap().success()
        };
        assert!(!says_something());
        assert!(!ends_with("1") && says_something());
        assert!(ends_with("0") && !says_something());
        assert_eq!(fs::read_to_string(home.join("asked")).unwrap(), "check --all\n");
        for file in ["end", "asked"] {
            fs::remove_file(home.join(file)).unwrap();
        }
        let mut stopped = begin();
        let start = std::time::Instant::now();
        while !home.join("asked").exists() {
            assert!(start.elapsed() < crate::vm::STUCK, "stuck");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!says_something(), "it still runs");
        stopped.kill().unwrap();
        stopped.wait().unwrap();
        assert!(says_something());
        assert!(ends_with("0") && !says_something());
    }

    #[test]
    fn someone_always_publishes() {
        assert!(publishes(None));
        assert!(publishes(Some("1".as_ref())), "a program from before publishing was added says this, and leaves it to us");
        assert!(!publishes(Some(WHO_STARTED_THIS_ALSO_PUBLISHES.as_ref())));
    }

    struct Repo(PathBuf);

    impl Repo {
        fn with_a_topic(name: &str) -> Repo {
            let r = Repo::new(name);
            r.g(&["init", "-qb", "main"]);
            r.is_someone();
            r.commit(".gitignore", "/run\n");
            r.g(&["checkout", "-qb", "topic"]);
            r
        }
        fn new(name: &str) -> Repo {
            let dir = std::env::temp_dir().join(format!("fos-land-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Repo(dir)
        }
        fn is_someone(&self) {
            self.g(&["config", "user.name", "test"]);
            self.g(&["config", "user.email", "test@localhost"]);
        }
        fn g(&self, args: &[&str]) -> String {
            git(&self.0, args).unwrap()
        }
        fn write(&self, file: &str, text: &str) {
            fs::write(self.0.join(file), text).unwrap();
        }
        fn commit(&self, file: &str, text: &str) -> String {
            self.write(file, text);
            self.g(&["add", "."]);
            self.g(&["commit", "-qm", "x"]);
            self.g(&["rev-parse", "HEAD"])
        }
        fn commit_on(&self, branch: &str, file: &str, text: &str) -> String {
            self.g(&["checkout", "-q", branch]);
            let commit = self.commit(file, text);
            self.g(&["checkout", "-q", "topic"]);
            commit
        }
        fn review_says(&self, what: &str) {
            fs::write(ask_for_a_review(&self.0).unwrap(), what).unwrap();
        }
        fn passes(&self) {
            self.review_says("PASS\n");
        }
        fn prepares(&self) -> String {
            merge_main_and_name_the_commit_to_check(&self.0, false).unwrap()
        }
        fn prepares_after_a_yes(&self) -> String {
            merge_main_and_name_the_commit_to_check(&self.0, true).unwrap()
        }
        fn refuses(&self, why: &str) {
            let r = merge_main_and_name_the_commit_to_check(&self.0, false);
            assert!(r.as_ref().is_err_and(|e| e.contains(why)), "{why}: {r:?}");
        }
        fn moves_main(&self, checked: &str) {
            assert!(matches!(move_main_to_what_was_checked(&self.0, checked, false), Ok(Moved::To(_))));
        }
        fn refuses_to_move_main(&self, checked: &str, why: &str) {
            let said = move_main_to_what_was_checked(&self.0, checked, false).err();
            assert!(said.as_ref().is_some_and(|e| e.contains(why)), "{why}: {said:?}");
        }
        fn merges_but_checks_again_because_of(&self, checked: &str, file: &str) -> String {
            let main = self.g(&["rev-parse", "main"]);
            let r = move_main_to_what_was_checked(&self.0, checked, false);
            assert!(matches!(r, Ok(Moved::NotYetAsThisCameFromMain(f)) if f == file), "{file}");
            assert_eq!(self.g(&["rev-parse", "main"]), main);
            self.g(&["merge-base", "--is-ancestor", "main", "HEAD"]);
            self.g(&["rev-parse", "HEAD"])
        }
    }

    impl Drop for Repo {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
    }

    fn long_file(first: &str, last: &str) -> String {
        format!("{first}\n{}{last}\n", "same\n".repeat(20))
    }

    #[test]
    fn only_reviewed_work_in_a_branch_lands() {
        let r = Repo::with_a_topic("reviewed");
        r.g(&["checkout", "-q", "main"]);
        r.refuses("main itself");
        r.g(&["checkout", "-q", "topic"]);
        r.refuses("nothing here");
        r.write("b", "1");
        r.refuses("Commit your work");
        r.commit("b", "1");
        r.refuses("Nobody has reviewed");
        r.passes();
        r.prepares();
    }

    #[test]
    fn a_review_from_before_they_named_a_commit_still_counts() {
        let r = Repo::with_a_topic("old");
        r.commit("b", "1");
        fs::create_dir_all(r.0.join("run/review")).unwrap();
        let old = format!("run/review/{}.md", name_of_exactly_this_change(&r.0, "HEAD").unwrap());
        r.write(&old, "PASS\n");
        r.prepares();
        r.write(&old, "FAIL\nwrong layer");
        r.refuses("wrong layer");
        r.passes();
        r.prepares();
    }

    #[test]
    fn any_edit_needs_a_new_review_even_of_only_spaces_or_bytes() {
        let r = Repo::with_a_topic("edit");
        let twice = "one\ntwo\nthree\n".repeat(3);
        for (reviewed, edited) in [
            ("1".into(), " 1".into()),
            (twice.replacen("two", "two\nmore", 1), twice.replacen("three\none\ntwo", "three\none\ntwo\nmore", 1)),
            ("\0\x01".into(), "\0\x02".into()),
        ] {
            r.commit("b", &reviewed);
            r.passes();
            let checked = r.prepares();
            r.commit("b", &edited);
            r.refuses("Nobody has reviewed");
            r.passes();
            r.refuses_to_move_main(&checked, "branch changed");
        }
    }

    #[test]
    fn when_main_moves_on_the_review_counts_and_the_checks_do_not() {
        let r = Repo::with_a_topic("moves");
        r.commit("b", "1");
        r.passes();
        let checked = r.prepares();
        let other = r.commit_on("main", "a", "2\n");
        let checked = r.merges_but_checks_again_because_of(&checked, "a");
        assert_eq!(r.prepares(), checked, "the next round would merge instead of check");
        assert_ne!(checked, other);
        r.moves_main(&checked);
        assert_eq!(r.g(&["rev-parse", "main"]), checked);
    }

    #[test]
    fn what_only_people_read_moves_on_during_the_checks_and_lands_along() {
        let r = Repo::with_a_topic("people");
        r.commit("b", "1");
        r.passes();
        let checked = r.prepares();
        r.commit_on("main", "README.md", "one\n");
        let theirs = r.commit_on("main", "more.md", "two\n");
        r.moves_main(&checked);
        assert_eq!(r.g(&["rev-parse", "main"]), r.g(&["rev-parse", "HEAD"]));
        r.g(&["merge-base", "--is-ancestor", &theirs, "main"]);
        assert_eq!(r.g(&["diff", "--name-only", &checked, "main"]), "README.md\nmore.md");
    }

    #[test]
    fn a_review_that_finds_something_during_the_checks_counts_although_only_a_document_came() {
        let r = Repo::with_a_topic("found-late");
        r.commit("b", "1");
        r.passes();
        let checked = r.prepares();
        r.review_says("FAIL\nwrong layer");
        let theirs = r.commit_on("main", "README.md", "one\n");
        r.refuses_to_move_main(&checked, "wrong layer");
        assert_eq!(r.g(&["rev-parse", "main"]), theirs);
    }

    #[test]
    fn a_document_that_has_not_landed_is_not_main() {
        let r = Repo::with_a_topic("not-landed");
        let landed = r.g(&["rev-parse", "main"]);
        let only_here = r.commit("README.md", "one\n");
        assert_eq!([&landed, &only_here].map(|c| is_main_but_for_what_only_people_read(&r.0, c).unwrap()), [true, false]);
    }

    #[test]
    fn code_and_what_is_built_into_it_is_checked_before_it_lands() {
        let built_in = "fn a() { include_str!(\n    \"../docs/told.md\"\n); }";
        for (name, file) in [("built-in", "told.md"), ("code", "c.rs")] {
            let r = Repo::with_a_topic(name);
            r.commit("b.rs", built_in);
            r.passes();
            let checked = r.prepares();
            r.commit_on("main", "only_for_people.md", "1\n");
            r.commit_on("main", file, "2\n");
            let checked = r.merges_but_checks_again_because_of(&checked, file);
            r.moves_main(&checked);
        }
    }

    #[test]
    fn a_document_that_git_cannot_merge_stops_a_landing() {
        let r = Repo::with_a_topic("document-conflict");
        r.commit("README.md", "ours\n");
        r.passes();
        let checked = r.prepares();
        let theirs = r.commit_on("main", "README.md", "theirs\n");
        r.refuses_to_move_main(&checked, "conflicts");
        assert_eq!(r.g(&["rev-parse", "main"]), theirs);
    }

    #[test]
    fn code_that_became_a_document_is_checked_before_it_lands() {
        let r = Repo::with_a_topic("became");
        r.commit_on("main", "c.rs", "fn c() {}\n");
        r.commit("b", "1");
        r.passes();
        let checked = r.prepares();
        r.g(&["checkout", "-q", "main"]);
        r.g(&["mv", "c.rs", "c.md"]);
        r.g(&["commit", "-qm", "x"]);
        r.g(&["checkout", "-q", "topic"]);
        r.merges_but_checks_again_because_of(&checked, "c.rs");
    }

    fn reviewed_and_merged_with_another_part_of_the_same_file(name: &str) -> (Repo, String) {
        let r = Repo::with_a_topic(name);
        r.commit_on("main", "d", &long_file("1", "1"));
        r.g(&["merge", "-q", "main"]);
        r.commit("d", &long_file("ours", "1"));
        r.passes();
        for theirs in ["2", "3"] {
            r.commit_on("main", "d", &long_file("1", theirs));
            r.prepares();
            assert_eq!(fs::read_to_string(r.0.join("d")).unwrap(), long_file("ours", theirs));
            let same = format!(" {}", name_of_exactly_this_change(&r.0, "HEAD").unwrap());
            assert!(!fs::read_to_string(commits_and_changes_given_to_reviewers(&r.0)).unwrap().lines().any(|l| l.ends_with(&same)), "then this shows nothing");
        }
        let merged = r.g(&["rev-parse", "HEAD"]);
        (r, merged)
    }

    #[test]
    fn a_review_counts_after_git_merged_by_itself_but_not_after_an_edit() {
        let (r, merged) = reviewed_and_merged_with_another_part_of_the_same_file("merged");
        r.commit("e", "more");
        r.refuses("Nobody has reviewed");
        r.g(&["reset", "-q", "--hard", &merged]);
        let hide_an_edit_in_the_merge = || {
            r.write("d", &long_file("ours too", "3"));
            r.g(&["commit", "-qa", "--amend", "-m", "x"]);
        };
        hide_an_edit_in_the_merge();
        assert_eq!(r.g(&["rev-list", "--parents", "-n1", "HEAD"]).split(' ').count(), 3, "it's still a merge");
        r.refuses("Nobody has reviewed");
    }

    #[test]
    fn a_later_review_that_found_something_counts_more_than_an_earlier_one() {
        let (r, _) = reviewed_and_merged_with_another_part_of_the_same_file("later");
        r.review_says("FAIL\nnot together");
        r.refuses("not together");
        r.commit_on("main", "d", &long_file("1", "4"));
        merge_main_and_name_the_commit_to_check(&r.0, false).unwrap_err();
    }

    #[test]
    fn what_someone_did_to_solve_a_conflict_is_reviewed_again() {
        let (r, _) = reviewed_and_merged_with_another_part_of_the_same_file("conflict");
        r.passes();
        r.commit_on("main", "d", &long_file("theirs", "4"));
        r.refuses("solve the conflicts");
        let _ = git(&r.0, &["merge", "main"]);
        r.commit("d", &long_file("ours", "4"));
        r.refuses("Nobody has reviewed");
        r.passes();
        let checked = r.prepares();
        r.moves_main(&checked);
    }

    #[test]
    fn the_owner_decides_about_contracts_and_an_exception_under_one() {
        let r = Repo::with_a_topic("contract");
        let contract = "//! A layer.\n//! Owns: a\n//! Never: draws.\n";
        r.commit("c.rs", contract);
        r.passes();
        r.moves_main(&r.prepares_after_a_yes());
        r.commit("c.rs", &format!("{contract}//! Except whatever is handy.\n"));
        r.passes();
        r.refuses("Except whatever is handy");
        r.commit("c.rs", &format!("{contract}fn code() {{}}\n"));
        r.passes();
        r.prepares();
    }

    #[test]
    fn the_owner_decides_about_layers_and_scripts_next_to_the_compiler_but_not_its_code() {
        let r = Repo::with_a_topic("owner");
        fs::create_dir_all(r.0.join("frde-lang/src")).unwrap();
        for (file, owner) in [("layers.toml", true), ("frde-lang/src/a.rs", false), ("frde-lang/new.sh", true), ("frde-lang/proven.txt", true), ("frde-lang/new.mjs", true), ("frde-lang/layers.toml", true)] {
            r.commit(file, "");
            r.passes();
            if owner { r.refuses("owner") } else { drop(r.prepares()) }
            r.moves_main(&r.prepares_after_a_yes());
        }
    }

    #[test]
    fn the_folder_where_main_is_checked_out_moves_along() {
        let r = Repo::with_a_topic("folder");
        r.commit("a", "");
        r.passes();
        let checked = r.prepares();
        let main = r.0.join("run/main");
        r.g(&["worktree", "add", "-q", main.to_str().unwrap(), "main"]);
        r.moves_main(&checked);
        assert_eq!(r.g(&["rev-parse", "main"]), checked);
        assert!(main.join("a").exists());
    }

    #[test]
    fn a_branch_that_failed_with_another_one_in_it_fails_also_once_that_landed() {
        for its in ["f", "k"] {
            let r = Repo::with_a_topic(&format!("hidden-{its}"));
            r.commit_on("main", "f", &long_file("a", "a"));
            r.g(&["branch", "other", "main"]);
            r.g(&["merge", "-q", "main"]);
            r.commit_on("other", its, &long_file("a", "fixed"));
            r.commit("f", &long_file("ours", "a"));
            r.passes();
            r.g(&["merge", "-q", "--no-edit", "other"]);
            r.review_says("FAIL\nnot together\n");
            r.g(&["checkout", "-q", "main"]);
            r.g(&["merge", "-q", "--ff-only", "other"]);
            r.g(&["checkout", "-q", "topic"]);
            r.refuses("not together");
        }
    }

    #[test]
    fn a_branch_that_takes_back_the_fix_of_another_one_is_reviewed_again_once_that_landed() {
        let r = Repo::with_a_topic("takes-back");
        r.commit_on("main", "f", &long_file("a", "a"));
        r.g(&["branch", "other", "main"]);
        r.commit_on("other", "f", &long_file("a", "fixed"));
        r.g(&["reset", "-q", "--hard", "other"]);
        r.commit("f", &long_file("a", "a"));
        r.commit_on("main", "g", "new");
        for branch in ["other", "topic"] {
            r.g(&["checkout", "-q", branch]);
            r.g(&["merge", "-q", "--no-edit", "main"]);
        }
        r.commit("h", "ours");
        r.passes();
        r.prepares();
        r.g(&["checkout", "-q", "main"]);
        r.g(&["merge", "-q", "--ff-only", "other"]);
        r.g(&["checkout", "-q", "topic"]);
        r.refuses("Nobody has reviewed");
    }

    #[test]
    fn asking_again_does_not_bring_back_an_earlier_pass() {
        let r = Repo::with_a_topic("again");
        r.commit_on("main", "f", &long_file("a", "a"));
        r.g(&["merge", "-q", "main"]);
        let first = r.commit("f", &long_file("ours", "a"));
        r.passes();
        assert!(ask_for_a_review(&r.0).unwrap().exists(), "asking twice in a row changed something");
        r.prepares();
        r.commit_on("main", "f", &long_file("a", "b"));
        r.prepares();
        r.review_says("FAIL\nnot together\n");
        r.refuses("not together");
        r.commit_on("main", "f", &long_file("a", "c"));
        r.refuses("not together");
        r.g(&["reset", "-q", "--hard", &first]);
        let file = ask_for_a_review(&r.0).unwrap();
        assert!(!file.exists(), "nobody has looked again yet");
        r.refuses("not together");
        r.g(&["reset", "-q", "--hard", &first]);
        fs::write(&file, "PASS\n").unwrap();
        r.prepares();
    }

    const LANDS: bool = true;
    const STAYS_OUT: bool = false;

    #[test]
    fn what_failed_stays_out_until_another_reviewer_has_looked() {
        orders(&[
            ("pass, main, merge main, fail, edit, ask, back to what failed, ask", STAYS_OUT),
            ("pass, merge other, fail, amend, other lands", STAYS_OUT),
            ("pass, merge other, fail, back to what passed, other lands", STAYS_OUT),
            ("pass, merge other, fail, pass, other lands", LANDS),
            ("pass, merge other, fail, edit, pass", LANDS),
        ]);
    }

    #[test]
    fn what_failed_stays_out_although_something_else_passed_since() {
        orders(&[
            ("pass, merge other, fail, edit, pass, back to what failed, other lands", STAYS_OUT),
            ("pass, merge other, fail, back to what passed, edit, pass, back to what failed, other lands", STAYS_OUT),
            ("pass, merge other, fail, back to what passed, pass, back to what failed, other lands", STAYS_OUT),
            ("pass, merge other, fail, back to what passed, pass, back to what failed, revert, pass", LANDS),
        ]);
    }

    #[test]
    fn what_failed_stays_out_although_the_same_change_is_in_another_commit() {
        orders(&[
            ("pass, merge other, fail, amend, fail, other lands", STAYS_OUT),
            ("pass, merge other, fail, other lands, ask, back to what passed, pass, back to what failed", STAYS_OUT),
            ("pass, merge other, fail, other lands, fail, back to what passed, pass, back to what failed", STAYS_OUT),
        ]);
    }

    fn orders(all: &[(&str, bool)]) {
        for (order, lands) in all {
            let r = Repo::new(&order.replace(", ", "-").replace(' ', "_"));
            r.g(&["init", "-qb", "topic"]);
            r.is_someone();
            r.write(".git/info/exclude", "/run\n");
            r.g(&["commit", "-q", "--allow-empty", "-m", "x"]);
            r.commit("f", &long_file("a", "a"));
            r.g(&["branch", "main"]);
            r.g(&["branch", "other"]);
            r.commit_on("other", "k", "new");
            let first = r.commit("f", &long_file("ours", "a"));
            let mut failed = first.clone();
            for what in order.split(", ") {
                match what {
                    "edit" => drop(r.commit("e", what)),
                    "amend" => drop(r.g(&["commit", "-q", "--amend", "-m", what])),
                    "revert" => drop(r.g(&["revert", "--no-edit", "-m1", "HEAD"])),
                    "main" => drop(r.commit_on("main", "f", &long_file("a", "b"))),
                    "other lands" => drop(r.g(&["branch", "-f", "main", "other"])),
                    "back to what passed" => drop(r.g(&["reset", "-q", "--hard", &first])),
                    "back to what failed" => drop(r.g(&["reset", "-q", "--hard", &failed])),
                    "ask" => drop(ask_for_a_review(&r.0).unwrap()),
                    "pass" => r.passes(),
                    "fail" => {
                        r.review_says("FAIL\nnot together\n");
                        failed = r.g(&["rev-parse", "HEAD"]);
                    }
                    merge => drop(r.g(&["merge", "-q", "--no-edit", merge.strip_prefix("merge ").unwrap()])),
                }
            }
            match merge_main_and_name_the_commit_to_check(&r.0, false) {
                Ok(_) => assert!(lands, "{order}"),
                Err(e) => assert!(!lands && e.contains("not together"), "{order}: {e}"),
            }
        }
    }
}
