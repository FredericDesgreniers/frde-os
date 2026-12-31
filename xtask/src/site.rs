//! Builds the machine for a web page, into a checkout of the website that shows it,
//! and puts what is on main on that website.
use crate::{lang, land::{git, Res}, passed::turn, viewer::with_sheets, vm::root, web};
use fos_ui::Theme;
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::{Arc, OnceLock},
    thread,
    time::Duration,
};

/// A push to its main puts it online.
const WEBSITE: &str = "https://github.com/FredericDesgreniers/frde-me.git";
const PAGE: &str = "https://frde.me/os";

fn run(dir: &Path, c: &mut Command) -> Res<()> {
    let ok = c.current_dir(dir).status().map_err(|e| format!("{c:?}: {e}"))?.success();
    if ok { Ok(()) } else { Err(format!("{c:?} failed")) }
}

/// What a browser gets to show a machine on this computer.
#[derive(Clone, Default)]
pub struct Page {
    pub html: Packed,
    pub worker: Packed,
    pub program: Packed,
    pub version: String,
}

#[derive(Clone, Default)]
pub struct Packed {
    plain: Vec<u8>,
    gzip: Vec<u8>,
    zstd_once_made: Arc<OnceLock<Vec<u8>>>,
}

impl Packed {
    pub fn new(plain: Vec<u8>) -> Res<Packed> {
        let gzip = piped_through(Command::new("gzip").arg("-9nc"), &plain)?;
        let zstd_once_made = Arc::<OnceLock<_>>::default();
        let (to, from) = (zstd_once_made.clone(), plain.clone());
        thread::spawn(move || piped_through(Command::new("zstd").args(["-19", "-qc"]), &from).map(|small| to.set(small)));
        Ok(Packed { plain, gzip, zstd_once_made })
    }

    pub fn answer(&self, to: impl Write, asked: &web::Request, kind: &str, keep: &str) {
        let (how, body) = match self.zstd_once_made.get() {
            Some(zstd) if asked.accepts("zstd") => ("Content-Encoding: zstd\r\n", zstd),
            _ if asked.accepts("gzip") => ("Content-Encoding: gzip\r\n", &self.gzip),
            _ => ("", &self.plain),
        };
        web::answer_with(to, "200 OK", kind, &format!("{how}Cache-Control: {keep}"), body);
    }
}

fn piped_through(c: &mut Command, from: &[u8]) -> Res<Vec<u8>> {
    let mut program = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{c:?}: {e}"))?;
    let mut to = program.stdin.take().expect("it was asked for");
    let done = thread::scope(|t| {
        t.spawn(move || to.write_all(from));
        program.wait_with_output()
    });
    done.ok().filter(|o| o.status.success()).map(|o| o.stdout).ok_or(format!("{c:?} failed"))
}

/// The line in the page that says where it comes from, and what it is here.
const HOME: [&str; 2] = ["const HOME = \"/os/\", LINKED = false;", "const HOME = \"./\", LINKED = true;"];

fn page(name: &str) -> String {
    let text = fs::read_to_string(root().join("crates/web/page").join(name)).unwrap();
    text.replace("/* COLOURS */", &colours()).replace("<!-- SKY -->", &fos_ui::wallpaper_svg()).replace("<!-- MARK -->", &fos_ui::mark_svg())
}

/// What the page shows until the machine is there looks like the machine.
fn colours() -> String {
    let one = |name: &str| {
        let t = Theme::named(name);
        format!(":root[data-theme={name}] {{ color-scheme: {name}; --text: #{:06x}; --behind: #{:06x}; }}\n  #sky .{name} {{ display: none; }} [data-theme={name}] #sky .{name} {{ display: inline; }}", t.text, t.sky_from_the_top_down[1])
    };
    Theme::NAMES.map(one).join("\n  ")
}

/// The same machine as this one has to be behind it, or they don't understand each other.
pub fn linked() -> Res<Page> {
    let program = fs::read(lang::page()?).map_err(|e| e.to_string())?;
    let (html, worker) = (with_sheets(&page("index.html").replace(HOME[0], HOME[1]).replace("GOOGLE_CLIENT", "")), page("worker.js"));
    let version = version(&[&program, html.as_bytes(), worker.as_bytes()]);
    let text = |t: String| Packed::new(t.replace("VERSION", &version).into_bytes());
    Ok(Page { html: text(html)?, worker: text(worker)?, program: Packed::new(program)?, version })
}

/// Browsers keep files for good, so every change needs new addresses.
fn version(files: &[&[u8]]) -> String {
    let mut hash = Sha1::new();
    files.iter().for_each(|f| hash.update(f));
    hash.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

pub fn build(site: &Path) -> Res<()> {
    let site = site.canonicalize().map_err(|e| format!("{}: {e}", site.display()))?;
    let (public, server) = (site.join("public/os"), site.join("src/os"));
    // The machine tells people which model gets their words, so that has to be true.
    let model: fos_json::Value = fos_json::from_str(&page("model.json")).unwrap();
    let asked = fs::read_to_string(server.join("model.ts")).unwrap_or_default();
    if !asked.contains(&format!("const MODEL = {};", model["id"])) {
        return Err(format!("the website asks another model than {}, which crates/web/page/model.json names", model["id"]));
    }
    let program = lang::page_in_which_the_whole_system_ran()?;
    fs::create_dir_all(&server).unwrap();

    // The public name of the website at Google. Without it, nobody can sign in there.
    let google = fs::read_to_string(server.join("google-client-id")).unwrap_or_default();
    let version = write_all_that_browsers_get(&public, &program, &google)?;
    // The server puts these in front of every question, where nobody can change them.
    fs::write(server.join("instructions.md"), [fos_harness::INSTRUCTIONS, fos_harness::IN_A_PAGE].concat()).unwrap();
    println!("built version {version} into {}", public.display());
    Ok(())
}

/// Everything that a browser gets, with this machine, into this folder. Returns its version.
pub fn write_all_that_browsers_get(public: &Path, program: &Path, google: &str) -> Res<String> {
    fs::create_dir_all(public).unwrap();
    // What Cloudflare keeps close to visitors depends on the end of the name, and `.wasm` isn't included.
    let programs = [("os.bin", program.to_path_buf()), ("vault.bin", lang::vault_that_locks_the_disk_of_the_page()?)];
    let mut all = vec![google.as_bytes().to_vec()];
    for (name, from) in &programs {
        fs::copy(from, public.join(name)).map_err(|e| e.to_string())?;
        all.push(fs::read(from).unwrap());
    }
    let files = ["index.html", "worker.js", "signed-in.html"].map(|name| (name, page(name)));
    all.extend(files.iter().map(|(_, text)| text.clone().into_bytes()));
    let version = version(&all.iter().map(Vec::as_slice).collect::<Vec<_>>());
    for (name, text) in &files {
        fs::write(public.join(name), text.replace("VERSION", &version).replace("GOOGLE_CLIENT", google.trim())).unwrap();
    }
    Ok(version)
}

/// Put main on the website, and wait until it's there.
pub fn publish() -> Res<()> {
    // One after another, or the page never shows what the first one waits for.
    let _turn = turn("publishing", false);
    let copy = root().join("run/site");
    push(&root(), WEBSITE, &copy, &|site| {
        // Everything in it is built here, so what we no longer build has to go.
        fs::remove_dir_all(site.join("public/os")).map_err(|e| e.to_string())?;
        build(site)?;
        // The website has its own half, which may not fit this version yet.
        for args in [&["install", "--frozen-lockfile"][..], &["test"], &["run", "build"]] {
            run(site, Command::new("bun").args(args))?;
        }
        Ok(())
    })?;
    let ours = fs::read_to_string(copy.join("public/os/index.html")).map_err(|e| e.to_string())?;
    println!("pushed, waiting for {PAGE}");
    for _ in 0..60 {
        let theirs = ureq::get(PAGE).config().timeout_global(Some(Duration::from_secs(10))).build().call().ok().and_then(|mut r| r.body_mut().read_to_string().ok());
        if theirs.as_ref() == Some(&ours) {
            println!("{PAGE} has this version");
            return Ok(());
        }
        thread::sleep(Duration::from_secs(5));
    }
    Err(format!("{PAGE} doesn't show it after 5 minutes. Look at the deployment."))
}

/// Push what `make` builds to the website. That happens in a new copy of it, so
/// that nobody's unfinished work goes along.
fn push(dir: &Path, website: &str, copy: &Path, make: &dyn Fn(&Path) -> Res<()>) -> Res<()> {
    let commit = git(dir, &["rev-parse", "HEAD"])?;
    let is_main = || Ok::<_, String>(git(dir, &["rev-parse", "main"])? == commit);
    if !is_main()? || !git(dir, &["status", "--porcelain"])?.is_empty() {
        return Err("Only what is on main goes online, and this is something else.".into());
    }
    if copy.exists() {
        fs::remove_dir_all(copy).map_err(|e| e.to_string())?;
    }
    git(dir, &["clone", "--quiet", "--depth=1", "--branch=main", website, &copy.to_string_lossy()])?;
    // A new copy doesn't know who we are, if only this folder says so.
    for key in ["user.name", "user.email"] {
        if let Ok(who) = git(dir, &["config", key]) {
            git(copy, &["config", key, &who])?;
        }
    }
    make(copy)?;
    git(copy, &["add", "--all", "public/os", "src/os"])?;
    if git(copy, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Ok(());
    }
    if !is_main()? {
        return Err("Main moved in the meantime. Landing that puts it online too.".into());
    }
    let what = git(dir, &["log", "-1", "--format=%h: %s"])?;
    git(copy, &["commit", "--quiet", "-m", &format!("Update frde_os to {what}")])?;
    // Refused if the website changed meanwhile, because then this wasn't tested with it.
    git(copy, &["push", "--quiet", "origin", "main"]).map(drop)
}

#[cfg(test)]
#[test]
fn a_browser_gets_the_smallest_that_it_takes() {
    let plain = b"the page, the page, the page".repeat(99);
    let late = Packed { zstd_once_made: Arc::default(), ..Packed::new(plain.clone()).unwrap() };
    let zstd = piped_through(Command::new("zstd").arg("-qc"), &plain).unwrap();
    let file = Packed { zstd_once_made: Arc::new(zstd.into()), ..late.clone() };
    let asks = |file: &Packed, how: &str| {
        let asked = web::read(format!("GET / HTTP/1.1\r\nAccept-Encoding: {how}\r\n\r\n").as_bytes()).unwrap();
        let mut out = vec![];
        file.answer(&mut out, &asked, "text/html", "no-store");
        let end = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        let head = String::from_utf8(out[..end].to_vec()).unwrap();
        (head.split("Content-Encoding: ").nth(1).map(|h| h.lines().next().unwrap().to_string()), out[end..].to_vec())
    };
    assert_eq!(asks(&late, "gzip, br, zstd").0.unwrap(), "gzip");
    assert_eq!(asks(&file, "br"), (None, plain.clone()));
    let packed = asks(&file, "gzip, deflate");
    assert_eq!((packed.0.as_deref(), piped_through(Command::new("gzip").arg("-dc"), &packed.1).unwrap()), (Some("gzip"), plain.clone()));
    let packed = asks(&file, "gzip, deflate, br, zstd");
    assert_eq!((packed.0.as_deref(), piped_through(Command::new("zstd").arg("-dqc"), &packed.1).unwrap()), (Some("zstd"), plain));
}

/// The version can start with a digit, so it only fits at the end of a text, and never in the name of something.
#[cfg(test)]
#[test]
fn any_version_fits_the_page() {
    for name in ["index.html", "worker.js"] {
        let text = fs::read_to_string(root().join("crates/web/page").join(name)).unwrap();
        let after: Vec<&str> = text.split("VERSION").skip(1).collect();
        assert!(!after.is_empty() && after.iter().all(|t| t.starts_with('"')), "{name}");
    }
}

#[cfg(test)]
#[test]
fn the_page_starts_with_the_sky_of_the_machine() {
    let page = page("index.html");
    for part in [colours(), fos_ui::wallpaper_svg(), fos_ui::mark_svg()] {
        assert_eq!(page.matches(&part).count(), 1);
    }
}

#[cfg(test)]
#[test]
fn the_page_knows_where_it_comes_from() {
    assert_eq!(page("index.html").matches(HOME[0]).count(), 1);
}

/// Everyone can download the machine, so only extensions from this repo are in it.
#[cfg(test)]
#[test]
fn nothing_private_goes_online() {
    let web = fs::read_to_string(root().join("extensions/web.frde")).unwrap();
    for file in web.split("include").skip(1) {
        let name = file.strip_prefix("_str!(\"").and_then(|f| f.split_once('"')).expect("only `include_str!(\"name.js\")`").0;
        assert!(git(&root(), &["ls-files", "--error-unmatch", &format!("extensions/{name}")]).is_ok(), "{name} isn't in this repo");
        assert!(!name.contains('/'), "{name} isn't in `extensions`");
    }
}

#[cfg(test)]
#[test]
fn only_main_goes_online() {
    let dir = std::env::temp_dir().join(format!("fos-site-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (os, site, online, copy) = (dir.join("os"), dir.join("site"), dir.join("online.git"), dir.join("copy"));
    let start = |at: &Path, file: &str| {
        fs::create_dir_all(at.join(file).parent().unwrap()).unwrap();
        fs::write(at.join(file), "1").unwrap();
        for args in [&["init", "-qb", "main"][..], &["add", "."], &["-c", "user.name=t", "-c", "user.email=t@localhost", "commit", "-qm", "First"]] {
            git(at, args).unwrap();
        }
    };
    start(&os, "a");
    start(&site, "public/os/old.js");
    git(&os, &["config", "user.name", "t"]).unwrap();
    git(&os, &["config", "user.email", "t@localhost"]).unwrap();
    let url = online.to_str().unwrap();
    git(&dir, &["clone", "-q", "--bare", site.to_str().unwrap(), url]).unwrap();
    let shown = || git(&online, &["ls-tree", "-r", "--name-only", "main"]).unwrap();
    let count = || git(&online, &["rev-list", "--count", "main"]).unwrap();
    let make = |site: &Path| {
        fs::remove_dir_all(site.join("public/os")).unwrap();
        fs::create_dir_all(site.join("public/os")).unwrap();
        fs::create_dir_all(site.join("src/os")).unwrap();
        fs::write(site.join("src/os/new"), "1").unwrap();
        fs::write(site.join("public/os/new"), "1").unwrap();
        fs::write(site.join("elsewhere"), "1").unwrap();
        Ok(())
    };
    let refused = |r: Res<()>, why: &str| assert!(r.as_ref().is_err_and(|e| e.contains(why)), "{why}: {r:?}");

    // What fails the website's tests stays off it, and so does what isn't on main.
    refused(push(&os, url, &copy, &|_| Err("tests failed".into())), "tests failed");
    fs::write(os.join("a"), "2").unwrap();
    refused(push(&os, url, &copy, &make), "Only what is on main");
    git(&os, &["checkout", "-q", "a"]).unwrap();
    // Main moves while it's built, or someone changes the website.
    let moves = |site: &Path| {
        make(site)?;
        git(&os, &["-c", "user.name=t", "-c", "user.email=t@localhost", "commit", "-q", "--allow-empty", "-m", "Next"]).map(drop)
    };
    refused(push(&os, url, &copy, &moves), "Main moved");
    assert_eq!(shown(), "public/os/old.js");
    let races = |copy: &Path| {
        make(copy)?;
        git(&site, &["-c", "user.name=t", "-c", "user.email=t@localhost", "commit", "-q", "--allow-empty", "-m", "Theirs"])?;
        git(&site, &["push", "-q", url, "main"]).map(drop)
    };
    refused(push(&os, url, &copy, &races), "push");
    assert_eq!(shown(), "public/os/old.js");

    push(&os, url, &copy, &make).unwrap();
    assert_eq!((shown(), count()), ("public/os/new\nsrc/os/new".into(), "3".into()));
    // The same again changes nothing.
    push(&os, url, &copy, &make).unwrap();
    assert_eq!(count(), "3");
    fs::remove_dir_all(&dir).unwrap();
}
