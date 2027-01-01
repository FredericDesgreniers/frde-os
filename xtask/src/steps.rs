use crate::vm::root;
use fos_json::json;
use std::{
    env,
    fs::File,
    io::Write,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{exit, Command},
    time::SystemTime,
};

// WHY: whoever started this from a queue reads each step there, so nothing that is checked has to know a database.
pub const WHERE_A_QUEUE_READS_THEM: &str = "FRDE_STEPS";

pub const HAS_TURN: &str = "FRDE_OS_HAS_TURN";

pub fn a_queue_started_this() -> bool {
    env::var_os(WHERE_A_QUEUE_READS_THEM).is_some()
}

fn line(step: &str, state: &str, said: &str) -> String {
    let at = SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64);
    format!("{}\n", json!({ "step": step, "state": state, "at": at, "said": said }))
}

fn tell(line: impl FnOnce() -> String) {
    let Some(file) = env::var_os(WHERE_A_QUEUE_READS_THEM) else { return };
    let told = File::options().create(true).append(true).open(&file).and_then(|mut f| f.write_all(line().as_bytes()));
    if let Err(e) = told {
        eprintln!("can't say how far it is in {}: {e}", file.display());
    }
}

pub fn begins(step: &str) {
    tell(|| line(step, "runs", ""));
}

pub fn was_tried(step: &str) {
    tell(|| line(step, "tried", ""));
}

pub fn ends(step: &str, ok: bool, said: &str) {
    tell(|| line(step, if ok { "ok" } else { "failed" }, said));
}

#[derive(Clone, Copy, PartialEq)]
enum ComesFrom {
    Someone,
    TheQueue,
    // WHY: the queue needs the turn too. So whoever has it would wait for the queue, and the queue for them.
    ALandingThatHasTheTurn,
}

fn queue_that_answers(program: &Path, this: ComesFrom) -> Option<Command> {
    const SECONDS: &str = "10";
    let answers = || Command::new("timeout").arg(SECONDS).arg(program).arg("status").output().is_ok_and(|o| o.status.success());
    (this == ComesFrom::Someone && answers()).then(|| Command::new(program))
}

// WHY: one worker that does all of them keeps what it built, and lets who waits see why.
pub fn let_the_queue_do_it_if_this_computer_has_one(words: &[&str]) {
    let this = match () {
        () if a_queue_started_this() => ComesFrom::TheQueue,
        () if env::var_os(HAS_TURN).is_some() => ComesFrom::ALandingThatHasTheTurn,
        () => ComesFrom::Someone,
    };
    let program = PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/bin/frde-land");
    if let Some(mut queue) = queue_that_answers(&program, this) {
        let why = queue.args(words).current_dir(root()).exec();
        eprintln!("{}: {why}", program.display());
        exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn a_step_is_one_line_whatever_it_said() {
        let said = line("tests/a", "failed", "two\nlines \"and\" more");
        assert_eq!(said.matches('\n').count(), 1);
        let v: fos_json::Value = fos_json::from_str(&said).unwrap();
        assert_eq!((v["step"].as_str(), v["state"].as_str(), v["said"].as_str()), (Some("tests/a"), Some("failed"), Some("two\nlines \"and\" more")));
    }

    #[test]
    fn only_a_queue_that_answers_gets_it_and_never_what_it_would_wait_for() {
        let dir = env::temp_dir().join(format!("fos-queue-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let program = |name: &str, code: u8| {
            let file = dir.join(name);
            fs::write(&file, format!("#!/bin/sh\nexit {code}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            file
        };
        let (answers, its_database_is_gone) = (program("answers", 0), program("fails", 1));
        assert!(queue_that_answers(&answers, ComesFrom::Someone).is_some());
        assert!(queue_that_answers(&answers, ComesFrom::TheQueue).is_none());
        assert!(queue_that_answers(&answers, ComesFrom::ALandingThatHasTheTurn).is_none());
        assert!(queue_that_answers(&its_database_is_gone, ComesFrom::Someone).is_none());
        assert!(queue_that_answers(&dir.join("missing"), ComesFrom::Someone).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
