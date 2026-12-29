//! Files for a message. The machine never gets what is in one: whoever holds the connections
//! offers a file by its name, an app that knows what is open says which thread it's for, and T3
//! Code gives it a place to go. What an app then sends with a message is only what it's called there.
use crate::{ask::No, text, Bridge, Reading, Ticket, CALL_MS};
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use fos_json::{json, Value};

/// The largest file. A relay or a tunnel on the way to T3 Code doesn't take more.
pub const MAX_FILE: u64 = 50 << 20;
/// The largest picture that T3 Code shows to a model as one. A larger one goes as a file.
const MAX_PICTURE: u64 = 10 << 20;
const PICTURES: &[&str] = &["image/gif", "image/jpeg", "image/png", "image/webp"];
/// Files to know about at once, and to send with one message.
const MAX_FILES: usize = 24;
/// Where T3 Code takes files. An answer that names another place is refused.
const PLACE: &str = "/api/attachments/upload/";

pub(crate) struct File {
    id: String,
    name: String,
    mime: String,
    size: u64,
    state: State,
    /// When it got into this state.
    since: u64,
    pub(crate) version: u64,
}

enum State {
    /// No app has said yet what it's for.
    New,
    /// T3 Code was asked where it can go.
    Asked,
    Ready { machine: usize, path: String, place: String },
    /// On its way there.
    Going { place: String },
    Here { place: String },
    Failed(String),
}

/// A file to send to this path of a computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Upload {
    pub file: String,
    pub path: String,
}

/// What a file is called there: letters, digits, `-` and `_`.
fn is_place(s: &str) -> bool {
    (1..=128).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_path(s: &str) -> bool {
    let token = s.strip_prefix(PLACE).filter(|t| t.len() <= 4000).unwrap_or("");
    !token.trim_matches('.').is_empty() && token.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// The last part of a name, in one line. What comes after its dot says what it is, so that stays.
fn plain_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let last: String = last.chars().filter(|c| !c.is_control()).collect();
    let last = last.trim();
    if last.is_empty() {
        return "file".into();
    }
    if last.len() <= 200 {
        return last.into();
    }
    let end = last.rsplit_once('.').map(|(_, e)| e).filter(|e| e.len() <= 12).map_or(String::new(), |e| format!(".{e}"));
    format!("{}{end}", last[..last.floor_char_boundary(180)].trim_end())
}

fn plain_mime(mime: &str) -> String {
    let mime = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let part = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b));
    let fine = mime.len() <= 100 && mime.split_once('/').is_some_and(|(a, b)| part(a) && part(b));
    if fine { mime } else { "application/octet-stream".into() }
}

fn kind(mime: &str, size: u64) -> &'static str {
    if PICTURES.contains(&mime) && size <= MAX_PICTURE { "image" } else { "file" }
}

/// What an app sends along with a message, in T3 Code's words.
pub(crate) fn attached(body: &Value) -> Result<Vec<Value>, No> {
    let wrong = || (400, "`files` has something that isn't a file which was added".to_string());
    let all = match &body["files"] {
        Value::Null => return Ok(Vec::new()),
        v => v.as_array().ok_or_else(wrong)?,
    };
    if all.len() > MAX_FILES {
        return Err((400, format!("that's more than {MAX_FILES} files for one message")));
    }
    all.iter().map(|f| {
        let size = f["size"].as_u64().filter(|n| (1..=MAX_FILE).contains(n)).ok_or_else(wrong)?;
        let place = f["place"].as_str().filter(|p| is_place(p)).ok_or_else(wrong)?;
        let mime = plain_mime(text(&f["mime"]));
        Ok(json!({"type": kind(&mime, size), "id": place, "name": plain_name(text(&f["name"])), "mimeType": mime, "sizeBytes": size}))
    }).collect()
}

impl File {
    /// How it is, for the app.
    pub(crate) fn news(&self) -> Value {
        let mut v = json!({"id": self.id, "name": self.name, "mime": self.mime, "size": self.size});
        v["state"] = json!(match &self.state {
            State::New => "new",
            State::Asked | State::Ready { .. } | State::Going { .. } => "coming",
            State::Here { place } => {
                v["place"] = json!(place);
                "here"
            }
            State::Failed(why) => {
                v["why"] = json!(why);
                "failed"
            }
        });
        v
    }
}

impl Bridge {
    fn file(&mut self, id: &str) -> Option<&mut File> {
        self.files.iter_mut().find(|f| f.id == id)
    }

    fn becomes(&mut self, id: &str, now: Option<u64>, state: State) {
        self.version += 1;
        let version = self.version;
        if let Some(f) = self.file(id) {
            (f.state, f.version, f.since) = (state, version, now.unwrap_or(f.since));
        }
    }

    /// Someone has a file for a message. Returns how it's called until it arrived.
    pub fn offer(&mut self, now: u64, name: &str, mime: &str, size: u64) -> Result<String, String> {
        let name = plain_name(name);
        if size == 0 {
            return Err(format!("{name} is empty"));
        }
        if size > MAX_FILE {
            return Err(format!("{name} is larger than {} MB", MAX_FILE >> 20));
        }
        if self.files.len() >= MAX_FILES {
            // An app that knows how it ended doesn't need it here.
            let over = self.files.iter().position(|f| matches!(f.state, State::Here { .. } | State::Failed(_)));
            self.files.remove(over.ok_or("Too many files at once. Wait until some have arrived")?);
        }
        self.version += 1;
        // The word tells it from those of another bridge.
        let id = format!("{}-{}", self.word, self.version);
        self.files.push(File { id: id.clone(), name, mime: plain_mime(mime), size, state: State::New, since: now, version: self.version });
        Ok(id)
    }

    /// Whether an app took this file, or doesn't want it. `None` as long as none has said.
    pub fn taken(&self, file: &str) -> Option<bool> {
        match self.files.iter().find(|f| f.id == file) {
            Some(File { state: State::New, .. }) => None,
            found => Some(found.is_some()),
        }
    }

    /// Whether this file is on its way to T3 Code.
    pub fn waits(&self, file: &str) -> bool {
        self.files.iter().any(|f| f.id == file && matches!(f.state, State::Asked | State::Ready { .. } | State::Going { .. }))
    }

    /// Nobody took it, so it's gone.
    pub fn withdraw(&mut self, file: &str) {
        self.files.retain(|f| f.id != file || !matches!(f.state, State::New));
    }

    /// An app says what this file is for, or that it isn't for anything.
    pub(crate) fn take(&mut self, now: u64, file: &str, body: &Value) -> Result<Ticket, No> {
        let gone = || (404, "that file isn't there any more. Add it again".to_string());
        let f = self.file(file).ok_or_else(gone)?;
        if !matches!(f.state, State::New) {
            // Asking again does it once.
            return Ok(Ticket::Answer(200, "{}".into()));
        }
        let payload = json!({"type": kind(&f.mime, f.size), "name": f.name, "mimeType": f.mime, "sizeBytes": f.size});
        let machine = match (body["to"].as_str(), body["project"].as_str()) {
            (Some(thread), _) => self.place(thread)?,
            (_, Some(project)) => self.project(project)?.0,
            _ => {
                self.withdraw(file);
                return Ok(Ticket::Answer(200, "{}".into()));
            }
        };
        self.becomes(file, Some(now), State::Asked);
        Ok(self.wait(now, machine, "attachments.createUploadUrl", payload, Reading::Upload { file: file.into() }))
    }

    /// T3 Code said where it can go, or why it can't.
    pub(crate) fn placed(&mut self, machine: usize, file: &str, answer: Result<&Value, String>) -> (u16, String) {
        let state = match answer {
            Err(why) => State::Failed(why),
            Ok(v) => match (v["attachmentId"].as_str().filter(|p| is_place(p)), v["relativeUrl"].as_str().filter(|p| is_path(p))) {
                (Some(place), Some(path)) => State::Ready { machine, path: path.into(), place: place.into() },
                _ => State::Failed("T3 Code named no place for it".into()),
            },
        };
        if self.file(file).is_some_and(|f| matches!(f.state, State::Asked)) {
            self.becomes(file, None, state);
        }
        // How it goes on comes with the news, also when it fails.
        (200, "{}".into())
    }

    /// Files that can go to this computer now, each once.
    pub fn uploads(&mut self, machine: usize) -> Vec<Upload> {
        let mut out = Vec::new();
        for f in &mut self.files {
            match &f.state {
                State::Ready { machine: m, path, place } if *m == machine => {
                    out.push(Upload { file: f.id.clone(), path: path.clone() });
                    f.state = State::Going { place: place.clone() };
                }
                _ => {}
            }
        }
        out
    }

    /// It arrived, or it never will.
    pub fn uploaded(&mut self, file: &str, done: Result<(), &str>) {
        let state = match (self.file(file).map(|f| &f.state), done) {
            (Some(State::Going { place }), Ok(())) => State::Here { place: place.clone() },
            (Some(State::Asked | State::Ready { .. } | State::Going { .. }), Err(why)) => State::Failed(why.into()),
            _ => return,
        };
        self.becomes(file, None, state);
    }

    /// Without an answer, or without a connection to send it over, it doesn't go later either: nobody
    /// would know why it still waits, and what is in it is kept meanwhile.
    pub(crate) fn tidy_files(&mut self, now: u64) {
        let late: Vec<String> = self.files.iter().filter(|f| matches!(f.state, State::Asked | State::Ready { .. }) && now >= f.since + CALL_MS).map(|f| f.id.clone()).collect();
        for id in late {
            self.becomes(&id, None, State::Failed("T3 Code didn't answer, so that computer may be off".into()));
        }
    }
}
