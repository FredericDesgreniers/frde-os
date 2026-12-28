//! Signing in to Google. What proves who you are stays on this computer: the
//! machine gets a token that lasts an hour, for the sites it is for.
pub use crate::web::base64;
use crate::web;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, Read, Write},
    net::TcpListener,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::exit,
    sync::{mpsc::channel, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Only reading. Google refuses anything else with these.
const SCOPES: &str = "https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/gmail.readonly";
/// Where the machine may show its token.
const SITES: [&str; 2] = ["www.googleapis.com", "gmail.googleapis.com"];
const TOKENS: &str = "https://oauth2.googleapis.com/token";

/// A token, and until when it can be used.
type Token = (String, Instant);

pub struct Google {
    id: String,
    secret: String,
    /// What new tokens are made with.
    refresh: String,
    token: Mutex<Option<Token>>,
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/frde-os/google.json")
}

/// Ask Google for tokens. Its answer is never shown, because it holds them.
fn ask(form: &[(&str, &str)]) -> Result<Value, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).http_status_as_error(false).build();
    let mut r = ureq::Agent::from(config).post(TOKENS).send_form(form.iter().copied()).map_err(|e| format!("Google can't be reached: {e}"))?;
    let text = r.body_mut().read_to_string().map_err(|e| format!("Google's answer was cut off: {e}"))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_default();
    match v["error"].as_str() {
        Some("invalid_grant") => Err("the sign-in to Google has expired or was taken back. Run `./os connect google` again on the computer that runs this one".into()),
        Some(why) => Err(format!("Google refused to sign in: {why}")),
        None if v["access_token"].is_string() => Ok(v),
        None => Err("Google's answer had no token in it".into()),
    }
}

fn token(v: &Value) -> Token {
    // Stop using it a little early, so that it doesn't expire on its way.
    let secs = v["expires_in"].as_u64().unwrap_or(0).saturating_sub(120);
    (v["access_token"].as_str().unwrap_or("").into(), Instant::now() + Duration::from_secs(secs))
}

impl Google {
    /// The account that `connect` left, if any.
    pub fn open() -> Option<Google> {
        let v: Value = serde_json::from_str(&fs::read_to_string(file()).ok()?).ok()?;
        let text = |name: &str| v[name].as_str().map(String::from);
        Some(Google { id: text("client_id")?, secret: text("client_secret")?, refresh: text("refresh_token")?, token: Mutex::new(None) })
    }

    /// An account that nobody has, for tests. It never asks Google for anything.
    pub fn pretend(token: &str) -> Google {
        let year = Duration::from_secs(31_536_000);
        Google { id: String::new(), secret: String::new(), refresh: String::new(), token: Mutex::new(Some((token.into(), Instant::now() + year))) }
    }

    /// What the machine needs for one request.
    pub fn pass(&self) -> Result<Value, String> {
        let mut kept = self.token.lock().unwrap();
        if kept.as_ref().is_none_or(|(_, until)| Instant::now() >= *until) {
            let form = [("client_id", &*self.id), ("client_secret", &self.secret), ("refresh_token", &self.refresh), ("grant_type", "refresh_token")];
            *kept = Some(token(&ask(&form)?));
        }
        Ok(json!({"token": kept.as_ref().map(|(t, _)| t), "sites": SITES}))
    }
}

/// The name and secret of the program that asks, from the file that Google gives out for it.
fn client(path: Option<&str>) -> Result<(String, String), String> {
    let at = path.map_or_else(file, PathBuf::from);
    let help = "First make Google let this program ask, once:\n\n\
        1. On https://console.cloud.google.com make a project, and enable the Google Calendar API and the Gmail API.\n\
        2. Under \"Google Auth Platform\", set it up with the audience Personal if Google offers it.\n   \
        Otherwise take External and add your own address as a test user. Google then ends the sign-in after 7 days,\n   \
        until you publish it, and that needs a home page.\n\
        3. Under Clients, make one of the type \"Desktop app\" and download its JSON file.\n\
        4. Run: ./os connect google path/to/that/file.json";
    let text = fs::read_to_string(&at).map_err(|e| if path.is_some() { format!("{}: {e}", at.display()) } else { help.into() })?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{} isn't JSON: {e}", at.display()))?;
    let v = if v["installed"].is_object() { &v["installed"] } else { &v };
    match (v["client_id"].as_str(), v["client_secret"].as_str()) {
        (Some(id), Some(secret)) => Ok((id.into(), secret.into())),
        _ => Err(format!("{} isn't the file of a client of the type \"Desktop app\"", at.display())),
    }
}

/// The part of an address after `name=`, without its encoding.
fn given(address: &str, name: &str) -> Option<String> {
    let query = address.trim().split_once('?')?.1.split('#').next()?;
    let (_, v) = query.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name)?;
    decode(v)
}

pub fn decode(v: &str) -> Option<String> {
    let mut out = vec![];
    let mut bytes = v.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => (char::from(bytes.next()?).to_digit(16)? * 16 + char::from(bytes.next()?).to_digit(16)?) as u8,
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

pub fn encode(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Keep something secret in a file that only this user can read.
pub fn keep(at: &Path, what: &Value) -> Result<(), String> {
    fs::create_dir_all(at.parent().unwrap()).map_err(|e| e.to_string())?;
    // Never readable by others, not even for a moment.
    let new = at.with_extension("new");
    let _ = fs::remove_file(&new);
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new).map_err(|e| e.to_string())?;
    f.write_all(what.to_string().as_bytes()).and_then(|_| f.sync_all()).and_then(|_| fs::rename(&new, at)).map_err(|e| e.to_string())
}

/// The code in the address that Google sends the browser to, if it is about our question.
pub fn code(address: &str, state: &str) -> Result<String, String> {
    if given(address, "state").as_deref() != Some(state) {
        return Err("That isn't the address that this sign-in led to.".into());
    }
    given(address, "code").ok_or_else(|| format!("Google said no: {}", given(address, "error").unwrap_or_default()))
}

const WARNING: &str = "This is an experimental OS, only connect if you're okay with the data on this account being potentially leaked. Using an account dedicated to this operating system is encouraged.";

/// Whether the person typed that they know what they're doing.
fn understood(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("i understand")
}

pub fn agreed() -> Result<(), String> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
    if understood(&line) { Ok(()) } else { Err("Nothing was connected.".into()) }
}

fn sign_in(path: Option<&str>) -> Result<(), String> {
    let (id, secret) = client(path)?;
    println!("{WARNING}\n\nType \"I understand\" to go on:");
    agreed()?;
    let mut random = [0; 16];
    fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut random)).map_err(|e| e.to_string())?;
    let state: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let back = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let encoded = |s: &str| s.replace(':', "%3A").replace('/', "%2F").replace(' ', "%20");
    println!(
        "Open this in a browser and sign in:\n\n  https://accounts.google.com/o/oauth2/v2/auth?client_id={id}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={state}\n\n\
         If that browser is on another computer, it ends at a page that can't be opened.\nThen copy the address of that page and paste it here:",
        encoded(&back), encoded(SCOPES)
    );
    // The browser comes to us, or the person brings its address.
    let (tx, rx) = channel();
    let (from_browser, ours) = (tx.clone(), state.clone());
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let Some(r) = web::read(&s) else { continue };
            let found = code(&r.path, &ours);
            web::answer(&s, "200 OK", "text/plain", if found.is_ok() { b"Signed in. You can close this page." } else { b"This page is only for signing in." });
            // Browsers also ask for other things, such as an icon.
            if r.path.contains("state=") {
                let _ = from_browser.send(found);
            }
        }
    });
    let ours = state.clone();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
            let _ = tx.send(code(&line, &ours));
        }
    });
    let code = loop {
        match rx.recv().map_err(|e| e.to_string())? {
            Ok(code) => break code,
            Err(why) => println!("{why}"),
        }
    };
    let form = [("client_id", &*id), ("client_secret", &secret), ("code", &code), ("redirect_uri", &back), ("grant_type", "authorization_code")];
    let v = ask(&form)?;
    let granted = v["scope"].as_str().unwrap_or("");
    if let Some(missing) = SCOPES.split(' ').find(|s| !granted.split(' ').any(|g| g == *s)) {
        return Err(format!("Google wasn't allowed to share everything: {missing} is missing. Run this again and tick every box."));
    }
    let refresh = v["refresh_token"].as_str().ok_or("Google gave no lasting sign-in. Run this again.")?;
    let kept = json!({"client_id": id, "client_secret": secret, "refresh_token": refresh});
    keep(&file(), &kept)?;
    println!("Signed in. Start the system again with ./os run, and ask it what's on your calendar or in your mail.");
    Ok(())
}

pub fn run(path: Option<&str>) {
    if let Err(why) = sign_in(path) {
        eprintln!("{why}");
        exit(1);
    }
    // The threads that wait for a browser or a line have nothing left to do.
    exit(0)
}

#[cfg(test)]
#[test]
fn nobody_connects_without_knowing_the_risk() {
    assert!(understood("I understand\n") && understood(" i understand "));
    assert!(["", "\n", "yes", "I understand nothing"].iter().all(|l| !understood(l)));
    // The page says the same.
    assert!(include_str!("../../crates/web/page/index.html").contains(WARNING));
}

#[cfg(test)]
#[test]
fn only_an_answer_to_our_question_counts() {
    let back = "http://127.0.0.1:4000/?state=abc&code=4%2F0Ab_c-d&scope=x%20y";
    assert_eq!(code(back, "abc"), Ok("4/0Ab_c-d".into()));
    assert_eq!(code("/?state=abc&code=4%2F0A", "abc"), Ok("4/0A".into()));
    assert!(code(back, "abd").is_err() && code("nonsense", "abc").is_err() && code("/?code=4", "abc").is_err());
    assert!(code("/?error=access_denied&state=abc", "abc").unwrap_err().contains("access_denied"));
    assert!(code("/?state=abc&code=%f", "abc").is_err());
}
