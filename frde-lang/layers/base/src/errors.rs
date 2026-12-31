use super::{file_of, Span};
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicUsize, Ordering::*},
        Mutex,
    },
};

static ERRORS: Mutex<Vec<(Span, String)>> = Mutex::new(Vec::new());
pub static ERROR_COUNT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static QUIET: Cell<bool> = const { Cell::new(false) };
    static MISTAKES: Cell<usize> = const { Cell::new(0) };
}
pub fn quietly<R>(f: impl FnOnce() -> R) -> R {
    let was = QUIET.replace(true);
    let r = f();
    QUIET.set(was);
    r
}
pub fn error(at: Span, what: impl Into<String>) {
    if QUIET.get() {
        return;
    }
    ERROR_COUNT.fetch_add(1, Relaxed);
    MISTAKES.set(MISTAKES.get() + 1);
    ERRORS.lock().unwrap().push((at, what.into()));
}
pub fn stop_with_error(at: Span, what: String) -> ! {
    QUIET.set(false);
    error(at, what);
    stop_if_failed();
    unreachable!()
}
// WHY: what it needs is wrong, which was already said where that is.
pub fn what_this_thread_makes_is_wrong() {
    if QUIET.get() {
        return;
    }
    assert!(failed(), "something is wrong that nobody was told");
    MISTAKES.set(MISTAKES.get() + 1);
}
pub fn mistakes_of_this_thread() -> usize {
    MISTAKES.get()
}
pub fn failed() -> bool {
    ERROR_COUNT.load(Relaxed) > 0
}
pub fn stop_if_failed() {
    if !failed() {
        return;
    }
    let mut no_other_thread_says_it_again = ERRORS.lock().unwrap();
    let all = &mut *no_other_thread_says_it_again;
    all.sort();
    all.dedup();
    let most = std::env::var("FRDE_ERRORS").ok().and_then(|n| n.parse().ok()).unwrap_or(40);
    for (at, what) in all.iter().take(most) {
        eprintln!("error: {what}\n  --> {at}");
        if let Some(f) = file_of(*at) {
            let (_, line, column) = at.place();
            let text = f.text.lines().nth(line as usize - 1).unwrap_or("");
            eprintln!("  | {text}\n  | {}^", " ".repeat(text[..(column as usize - 1).min(text.len())].chars().count()));
        }
    }
    eprintln!("{} errors", all.len());
    std::process::exit(1);
}
