//! Pictures in a conversation: those that someone sent with a message, and those that an agent names in
//! its answer. T3 Code gives out an address for each that works for an hour without a sign-in. So
//! that is only for whoever holds the connections, and never part of an answer to an app.
use crate::{ask::{decode, No}, Bridge, Reading, Ticket};
use alloc::{string::{String, ToString}, vec::Vec};
use fos_json::{json, Value};

const PLACE: &str = "/api/assets/";
/// What can be shown. Others only have their name.
const SHOWN: &[&str] = &["image/gif", "image/jpeg", "image/png"];

/// A file to get from this path of a computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub machine: usize,
    pub path: String,
}

/// An address that stays on that computer: only what comes after this start may be anything.
fn is_path(s: &str) -> bool {
    let plain = s.len() <= 16 << 10 && s.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'?' | b'#'));
    let steps = |rest: &str| rest.split('/').count() == 2 && rest.split('/').all(|s| !s.is_empty() && !matches!(&*s.to_ascii_lowercase().replace("%2e", "."), "." | ".."));
    plain && s.strip_prefix(PLACE).is_some_and(steps)
}

/// The pictures that came with a message, as an app asks for them.
pub(crate) fn sent(files: &Value) -> Vec<Value> {
    let shown = |a: &&Value| a["mimeType"].as_str().is_some_and(|m| SHOWN.contains(&m));
    files.as_array().into_iter().flatten().take(20).filter(shown).filter_map(|a| {
        let id = a["id"].as_str().filter(|i| (1..=256).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_graphic()))?;
        Some(json!({"id": id, "name": crate::clip(a["name"].as_str().unwrap_or("").lines().next().unwrap_or(""), 100)}))
    }).collect()
}

impl Bridge {
    /// Ask where a picture is: `t3://threads/<thread>/pictures/<one that was sent>`, or `…/pictures?path=<a file>`.
    /// The answer comes from `shown`, with the number that this returns.
    pub fn picture(&mut self, now: u64, from: &str) -> u64 {
        self.next += 1;
        let ticket = self.find_picture(now, from).unwrap_or_else(|(status, why)| Ticket::Answer(status, why));
        self.tickets.insert(self.next, ticket);
        self.send_calls();
        self.next
    }

    fn find_picture(&mut self, now: u64, from: &str) -> Result<Ticket, No> {
        let wrong = || (400, "that isn't the address of a picture".to_string());
        let path = from.strip_prefix("t3://threads/").ok_or_else(wrong)?;
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let steps: Vec<String> = path.split('/').map(decode).collect::<Option<_>>().ok_or_else(wrong)?;
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        let (thread, resource) = match (&steps[..], query.strip_prefix("path=").and_then(decode)) {
            ([thread, "pictures", id], None) if (1..=256).contains(&id.len()) => (thread, json!({"_tag": "attachment", "attachmentId": id})),
            ([thread, "pictures"], Some(file)) if (1..=1000).contains(&file.len()) => (thread, json!({"_tag": "media-file", "threadId": thread, "path": file})),
            _ => return Err(wrong()),
        };
        let machine = self.place(thread)?;
        Ok(self.wait(now, machine, "assets.createUrl", json!({"resource": resource}), Reading::Picture))
    }

    /// Where it is, once T3 Code said so, or why it can't be shown.
    pub fn shown(&mut self, now: u64, ticket: u64) -> Option<Result<Shown, String>> {
        let (status, text) = self.answer(now, ticket)?;
        if status != 200 {
            return Some(Err(text));
        }
        let v: Value = fos_json::from_str(&text).unwrap_or_default();
        let found = v["machine"].as_u64().zip(v["path"].as_str()).map(|(m, p)| Shown { machine: m as usize, path: p.into() });
        Some(found.ok_or("T3 Code named no place for it".into()))
    }
}

/// What T3 Code answered. An address that leads anywhere else is none.
pub(crate) fn placed(machine: usize, answer: &Value) -> (u16, String) {
    match answer["relativeUrl"].as_str().filter(|p| is_path(p)) {
        Some(path) => (200, json!({"machine": machine, "path": path}).to_string()),
        None => (422, "T3 Code named no place for it".into()),
    }
}
