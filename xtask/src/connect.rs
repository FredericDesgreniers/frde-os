pub use crate::web::base64;
use crate::web;
use fos_json::{json, Value};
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

const ONLY_FOR_READING: &str = "https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/gmail.readonly";
const SITES_THAT_MAY_SEE_THE_TOKEN: [&str; 2] = ["www.googleapis.com", "gmail.googleapis.com"];
const WHERE_TOKENS_ARE_MADE: &str = "https://oauth2.googleapis.com/token";

type UsableUntil = Instant;
type Token = (String, UsableUntil);

pub struct Google {
    id: String,
    secret: String,
    makes_new_tokens: String,
    token: Mutex<Option<Token>>,
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config/frde-os/google.json")
}

// WHY: no error here quotes Google's answer, because that holds the tokens.
fn ask_for_tokens(form: &[(&str, &str)]) -> Result<Value, String> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).http_status_as_error(false).build();
    let mut r = ureq::Agent::from(config).post(WHERE_TOKENS_ARE_MADE).send_form(form.iter().copied()).map_err(|e| format!("Google can't be reached: {e}"))?;
    let text = r.body_mut().read_to_string().map_err(|e| format!("Google's answer was cut off: {e}"))?;
    let v: Value = fos_json::from_str(&text).unwrap_or_default();
    match v["error"].as_str() {
        Some("invalid_grant") => Err("the sign-in to Google has expired or was taken back. Run `./os connect google` again on the computer that runs this one".into()),
        Some(why) => Err(format!("Google refused to sign in: {why}")),
        None if v["access_token"].is_string() => Ok(v),
        None => Err("Google's answer had no token in it".into()),
    }
}

fn token(v: &Value) -> Token {
    const SO_IT_DOES_NOT_EXPIRE_ON_ITS_WAY: u64 = 120;
    let secs = v["expires_in"].as_u64().unwrap_or(0).saturating_sub(SO_IT_DOES_NOT_EXPIRE_ON_ITS_WAY);
    (v["access_token"].as_str().unwrap_or("").into(), Instant::now() + Duration::from_secs(secs))
}

impl Google {
    pub fn that_connect_left() -> Option<Google> {
        let v: Value = fos_json::from_str(&fs::read_to_string(file()).ok()?).ok()?;
        let text = |name: &str| v[name].as_str().map(String::from);
        Some(Google { id: text("client_id")?, secret: text("client_secret")?, makes_new_tokens: text("refresh_token")?, token: Mutex::new(None) })
    }

    pub fn pretend_for_tests(token: &str) -> Google {
        let year = Duration::from_secs(31_536_000);
        Google { id: String::new(), secret: String::new(), makes_new_tokens: String::new(), token: Mutex::new(Some((token.into(), Instant::now() + year))) }
    }

    pub fn pass_for_one_request(&self) -> Result<Value, String> {
        let mut kept = self.token.lock().unwrap();
        if kept.as_ref().is_none_or(|(_, until)| Instant::now() >= *until) {
            let form = [("client_id", &*self.id), ("client_secret", &self.secret), ("refresh_token", &self.makes_new_tokens), ("grant_type", "refresh_token")];
            *kept = Some(token(&ask_for_tokens(&form)?));
        }
        Ok(json!({"token": kept.as_ref().map(|(t, _)| t), "sites": SITES_THAT_MAY_SEE_THE_TOKEN}))
    }
}

fn name_and_secret_from_googles_file(path: Option<&str>) -> Result<(String, String), String> {
    let at = path.map_or_else(file, PathBuf::from);
    let help = "First make Google let this program ask, once:\n\n\
        1. On https://console.cloud.google.com make a project, and enable the Google Calendar API and the Gmail API.\n\
        2. Under \"Google Auth Platform\", set it up with the audience Personal if Google offers it.\n   \
        Otherwise take External and add your own address as a test user. Google then ends the sign-in after 7 days,\n   \
        until you publish it, and that needs a home page.\n\
        3. Under Clients, make one of the type \"Desktop app\" and download its JSON file.\n\
        4. Run: ./os connect google path/to/that/file.json";
    let text = fs::read_to_string(&at).map_err(|e| if path.is_some() { format!("{}: {e}", at.display()) } else { help.into() })?;
    let v: Value = fos_json::from_str(&text).map_err(|e| format!("{} isn't JSON: {e}", at.display()))?;
    let v = if v["installed"].is_object() { &v["installed"] } else { &v };
    match (v["client_id"].as_str(), v["client_secret"].as_str()) {
        (Some(id), Some(secret)) => Ok((id.into(), secret.into())),
        _ => Err(format!("{} isn't the file of a client of the type \"Desktop app\"", at.display())),
    }
}

fn value_in_address(address: &str, name: &str) -> Option<String> {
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

pub fn keep_secret(at: &Path, what: &Value) -> Result<(), String> {
    fs::create_dir_all(at.parent().unwrap()).map_err(|e| e.to_string())?;
    let new = at.with_extension("new");
    let _ = fs::remove_file(&new);
    // WHY: it may never be readable by others, not even for a moment, so it has these rights from the start.
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new).map_err(|e| e.to_string())?;
    f.write_all(what.to_string().as_bytes()).and_then(|_| f.sync_all()).and_then(|_| fs::rename(&new, at)).map_err(|e| e.to_string())
}

pub fn code_if_about_our_question(address: &str, state: &str) -> Result<String, String> {
    if value_in_address(address, "state").as_deref() != Some(state) {
        return Err("That isn't the address that this sign-in led to.".into());
    }
    value_in_address(address, "code").ok_or_else(|| format!("Google said no: {}", value_in_address(address, "error").unwrap_or_default()))
}

const WARNING: &str = "This is an experimental OS, only connect if you're okay with the data on this account being potentially leaked. Using an account dedicated to this operating system is encouraged.";

fn understood(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("i understand")
}

pub fn the_person_agrees() -> Result<(), String> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
    if understood(&line) { Ok(()) } else { Err("Nothing was connected.".into()) }
}

fn sign_in(path: Option<&str>) -> Result<(), String> {
    let (id, secret) = name_and_secret_from_googles_file(path)?;
    println!("{WARNING}\n\nType \"I understand\" to go on:");
    the_person_agrees()?;
    let mut random = [0; 16];
    fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut random)).map_err(|e| e.to_string())?;
    let state: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let back = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let encoded = |s: &str| s.replace(':', "%3A").replace('/', "%2F").replace(' ', "%20");
    println!(
        "Open this in a browser and sign in:\n\n  https://accounts.google.com/o/oauth2/v2/auth?client_id={id}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={state}\n\n\
         If that browser is on another computer, it ends at a page that can't be opened.\nThen copy the address of that page and paste it here:",
        encoded(&back), encoded(ONLY_FOR_READING)
    );
    let (from_the_person, answers) = channel();
    let (from_the_browser, ours) = (from_the_person.clone(), state.clone());
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let Some(r) = web::read(&s) else { continue };
            let found = code_if_about_our_question(&r.path, &ours);
            web::answer(&s, "200 OK", "text/plain", if found.is_ok() { b"Signed in. You can close this page." } else { b"This page is only for signing in." });
            let is_the_answer_and_not_a_wish_for_an_icon = r.path.contains("state=");
            if is_the_answer_and_not_a_wish_for_an_icon {
                let _ = from_the_browser.send(found);
            }
        }
    });
    let ours = state.clone();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()) {
            let _ = from_the_person.send(code_if_about_our_question(&line, &ours));
        }
    });
    let code = loop {
        match answers.recv().map_err(|e| e.to_string())? {
            Ok(code) => break code,
            Err(why) => println!("{why}"),
        }
    };
    let form = [("client_id", &*id), ("client_secret", &secret), ("code", &code), ("redirect_uri", &back), ("grant_type", "authorization_code")];
    let v = ask_for_tokens(&form)?;
    let granted = v["scope"].as_str().unwrap_or("");
    if let Some(missing) = ONLY_FOR_READING.split(' ').find(|s| !granted.split(' ').any(|g| g == *s)) {
        return Err(format!("Google wasn't allowed to share everything: {missing} is missing. Run this again and tick every box."));
    }
    let refresh = v["refresh_token"].as_str().ok_or("Google gave no lasting sign-in. Run this again.")?;
    let kept = json!({"client_id": id, "client_secret": secret, "refresh_token": refresh});
    keep_secret(&file(), &kept)?;
    println!("Signed in. Start the system again with ./os run, and ask it what's on your calendar or in your mail.");
    Ok(())
}

pub fn run(path: Option<&str>) {
    if let Err(why) = sign_in(path) {
        eprintln!("{why}");
        exit(1);
    }
    exit(0)
}

#[cfg(test)]
#[test]
fn nobody_connects_without_knowing_the_risk() {
    assert!(understood("I understand\n") && understood(" i understand "));
    assert!(["", "\n", "yes", "I understand nothing"].iter().all(|l| !understood(l)));
    assert!(include_str!("../../crates/web/page/index.html").contains(WARNING), "the page doesn't say the same");
}

#[cfg(test)]
#[test]
fn a_secret_is_only_for_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("fos-secret-{}", std::process::id()));
    let at = dir.join("a.json");
    fs::create_dir_all(&dir).unwrap();
    for left_by_someone_else in [&at, &at.with_extension("new")] {
        fs::write(left_by_someone_else, "{}").unwrap();
        fs::set_permissions(left_by_someone_else, fs::Permissions::from_mode(0o666)).unwrap();
    }
    keep_secret(&at, &json!({"secret": 1})).unwrap();
    assert_eq!((fs::read_to_string(&at).unwrap(), fs::metadata(&at).unwrap().permissions().mode() & 0o777), ("{\"secret\":1}".into(), 0o600));
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(test)]
#[test]
fn only_an_answer_to_our_question_counts() {
    let code = code_if_about_our_question;
    let back = "http://127.0.0.1:4000/?state=abc&code=4%2F0Ab_c-d&scope=x%20y";
    assert_eq!(code(back, "abc"), Ok("4/0Ab_c-d".into()));
    assert_eq!(code("/?state=abc&code=4%2F0A", "abc"), Ok("4/0A".into()));
    assert!(code(back, "abd").is_err() && code("nonsense", "abc").is_err() && code("/?code=4", "abc").is_err());
    assert!(code("/?error=access_denied&state=abc", "abc").unwrap_err().contains("access_denied"));
    assert!(code("/?state=abc&code=%f", "abc").is_err());
}
