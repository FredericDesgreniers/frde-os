//! Whoever keeps this machine up to date has a folder for it. There it writes which versions of the
//! system there are, in `versions.json`, and we leave a file called `wanted` when the machine asks
//! for the newest one. The machine never says which one that is, or anything else.
use fos_json::Value;
use std::{fs, path::PathBuf, sync::OnceLock, thread, time::{Duration, Instant}};

/// How long a question waits for something new.
const WAIT: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Updates {
    folder: OnceLock<PathBuf>,
}

impl Updates {
    pub fn are_in(&self, folder: PathBuf) {
        let _ = self.folder.set(folder);
    }

    fn said(&self) -> Option<String> {
        fs::read_to_string(self.folder.get()?.join("versions.json")).ok()
    }

    /// Which versions there are, as soon as that isn't what was `seen`.
    pub fn versions(&self, seen: &str) -> (&'static str, String) {
        self.versions_within(WAIT, seen)
    }

    fn versions_within(&self, wait: Duration, seen: &str) -> (&'static str, String) {
        if self.folder.get().is_none() {
            return ("404 Not Found", "nobody updates this machine".into());
        }
        let until = Instant::now() + wait;
        loop {
            match self.said() {
                Some(text) if text != seen => return ("200 OK", text),
                _ if Instant::now() >= until => return ("204 No Content", String::new()),
                _ => thread::sleep(LOOK),
            }
        }
    }

    /// The machine wants another version than `from`. If it has one by now, it only asks again because
    /// it never heard the answer.
    pub fn want(&self, from: &str) -> (&'static str, String) {
        let Some(folder) = self.folder.get() else { return ("404 Not Found", "nobody updates this machine".into()) };
        let said: Value = self.said().and_then(|t| fos_json::from_str(&t).ok()).unwrap_or_default();
        let Some(now) = said["now"]["name"].as_str() else {
            return ("503 Service Unavailable", "the updater doesn't say which version this is".into());
        };
        if now != from {
            return ("200 OK", "That was done already.".into());
        }
        match fs::write(folder.join("wanted"), "") {
            Ok(()) => ("200 OK", "Asked.".into()),
            Err(why) => ("500 Internal Server Error", format!("the updater can't be reached: {why}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_asks_for_the_newest() {
        let folder = std::env::temp_dir().join(format!("frde-os-updates-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (u, none) = (Updates::default(), Duration::ZERO);
        assert_eq!((u.versions_within(none, "").0, u.want("one").0), ("404 Not Found", "404 Not Found"));
        u.are_in(folder.clone());
        assert_eq!((u.versions_within(none, "").0, u.want("one").0), ("204 No Content", "503 Service Unavailable"));
        let text = r#"{"now": {"name": "one"}}"#;
        fs::write(folder.join("versions.json"), text).unwrap();
        assert_eq!(u.versions_within(none, ""), ("200 OK", text.into()));
        assert_eq!(u.versions_within(none, text).0, "204 No Content");
        let wanted = folder.join("wanted");
        for from in ["", "zero", "../one"] {
            assert_eq!(u.want(from).0, "200 OK");
            assert!(!wanted.exists(), "{from}");
        }
        assert_eq!(u.want("one"), ("200 OK", "Asked.".into()));
        // Nothing that the machine says is in it.
        assert_eq!(fs::read(&wanted).unwrap(), b"");
        fs::remove_dir_all(folder).unwrap();
    }
}
