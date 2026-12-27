//! A stand-in for Google Calendar and Gmail: enough of both for the apps that
//! come with the system.
use serde_json::{json, Value};

/// One mail: id, sender, subject, text, and whether it's unread.
pub type Mail = (&'static str, &'static str, &'static str, &'static str, bool);

pub struct Google {
    /// Titles with a start and an end, as Google writes them.
    pub events: Vec<(&'static str, &'static str, &'static str)>,
    pub mails: Vec<Mail>,
}

impl Default for Google {
    /// Around 27 December 2026, 14:00 in UTC, which is 9:00 for this person.
    fn default() -> Self {
        Google {
            events: vec![
                ("Dentist", "2026-12-28T14:30:00-05:00", "2026-12-28T15:00:00-05:00"),
                ("Holiday", "2026-12-28", "2026-12-29"),
                ("Breakfast", "2026-12-27T07:00:00-05:00", "2026-12-27T08:00:00-05:00"),
                ("Standup", "2026-12-27T08:45:00-05:00", "2026-12-27T09:15:00-05:00"),
            ],
            mails: vec![
                ("m1", "\"Robin Vale\" <robin@a.test>", "Dinner on Friday?", "Shall we try the new place at 7? It's on me.", true),
                ("m2", "Billing <billing@shop.test>", "Your invoice", "Invoice 4471 of 89.20 is due on 3 January.", false),
                ("old", "Kim <kim@a.test>", "Boiler manual", "The code for the boiler is 7305.", false),
            ],
        }
    }
}

fn decode(s: &str) -> String {
    let mut bytes = s.bytes();
    let mut out = vec![];
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let hex: String = [bytes.next(), bytes.next()].into_iter().flatten().map(char::from).collect();
                u8::from_str_radix(&hex, 16).unwrap_or(b'?')
            }
            b => b,
        });
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(s: &str) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bits: String = s.bytes().map(|b| format!("{b:08b}")).collect();
    let letter = |c: &[u8]| {
        let c: String = c.iter().map(|b| *b as char).chain(std::iter::repeat('0')).take(6).collect();
        LETTERS[usize::from_str_radix(&c, 2).unwrap()] as char
    };
    bits.as_bytes().chunks(6).map(letter).collect()
}

impl Google {
    /// What it answers to a GET: a status and a body.
    pub fn answer(&self, url: &str) -> (u16, String) {
        let (path, query) = url.split_once('?').unwrap_or((url, ""));
        let given = |name: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).map(|(_, v)| decode(v));
        let ok = |v: Value| (200, v.to_string());
        let id = path.rsplit('/').next().unwrap_or("");
        if path.ends_with("/calendarList") {
            return ok(json!({"items": [
                {"id": "me@a.test", "summary": "Me", "primary": true, "selected": true},
                {"id": "hidden", "summary": "Birthdays"}
            ]}));
        }
        if path.ends_with("/calendars/me%40a.test/events") {
            let (from, to) = (given("timeMin").unwrap_or_default(), given("timeMax").unwrap_or_default());
            let day = |s: &str| s.chars().take(10).collect::<String>();
            let shown = self.events.iter().filter(|(_, start, end)| day(end) >= day(&from) && day(start) <= day(&to));
            let time = |s: &str| if s.len() == 10 { json!({"date": s}) } else { json!({"dateTime": s, "timeZone": "America/Toronto"}) };
            let items: Vec<Value> = shown.map(|(t, a, b)| json!({"summary": t, "status": "confirmed", "start": time(a), "end": time(b)})).collect();
            return ok(json!({"items": items}));
        }
        if id == "messages" {
            let q = given("q").unwrap_or_default().to_lowercase();
            let fits = |(id, from, subject, text, unread): &&Mail| {
                q.split(' ').all(|w| match w {
                    "in:inbox" => *id != "old",
                    "is:unread" => *unread,
                    w => format!("{from} {subject} {text}").to_lowercase().contains(w),
                })
            };
            let ids: Vec<Value> = self.mails.iter().filter(fits).map(|m| json!({"id": m.0})).collect();
            // As Google does, leave out a list with nothing in it.
            return ok(if ids.is_empty() { json!({}) } else { json!({"messages": ids}) });
        }
        let Some((_, from, subject, text, _)) = self.mails.iter().find(|m| m.0 == id && path.contains("/messages/")) else {
            return (404, json!({"error": {"code": 404}}).to_string());
        };
        if given("format").as_deref() == Some("full") {
            let html = format!("<html><style>p {{}}</style><p>{}</p></html>", text.replace('\'', "&#39;"));
            return ok(json!({"id": id, "payload": {"mimeType": "multipart/alternative", "parts": [
                {"mimeType": "text/plain", "body": {"data": base64(text)}},
                {"mimeType": "text/html", "body": {"data": base64(&html)}}
            ]}}));
        }
        let start: String = text.replace('\'', "&#39;").chars().take(60).collect();
        ok(json!({"id": id, "snippet": start, "internalDate": "1798376400000", "payload": {"headers": [
            {"name": "From", "value": from}, {"name": "Subject", "value": subject}
        ]}}))
    }
}
