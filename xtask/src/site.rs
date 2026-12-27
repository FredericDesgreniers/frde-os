//! Builds the machine for a web page, into a checkout of the website that shows it,
//! and puts what is on main on that website.
use crate::{land::{git, Res}, vm::root};
use sha1::{Digest, Sha1};
use std::{fs, path::Path, process::Command, thread, time::Duration};

/// What a browser runs.
pub const TARGET: &str = "wasm32-unknown-unknown";

/// A push to its main puts it online.
const WEBSITE: &str = "https://github.com/FredericDesgreniers/frde-me.git";
const PAGE: &str = "https://frde.me/os";

fn run(dir: &Path, c: &mut Command) -> Res<()> {
    let ok = c.current_dir(dir).status().map_err(|e| format!("{c:?}: {e}"))?.success();
    if ok { Ok(()) } else { Err(format!("{c:?} failed")) }
}

pub fn build(site: &Path) -> Res<()> {
    let site = site.canonicalize().map_err(|e| format!("{}: {e}", site.display()))?;
    let (public, server) = (site.join("public/os"), site.join("src/os"));
    let home = std::env::var("HOME").unwrap_or_default();
    // Everyone can download this, so it leaves out the names of folders here.
    // Drawing handles four pixels at once, which every browser since 2023 can.
    let flags = format!("--config=target.{TARGET}.rustflags=['--remap-path-prefix={home}=~', '-Ctarget-feature=+simd128']");
    let small = ["--config=profile.release.strip=true", "--config=profile.release.lto=true", "--config=profile.release.codegen-units=1"];
    run(&root(), Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "--quiet", "--release", "-p", "fos-web", "--target", TARGET])
        .args(small)
        .arg(flags))?;
    fs::create_dir_all(&public).unwrap();
    fs::create_dir_all(&server).unwrap();
    // What Cloudflare keeps close to visitors depends on the end of the name, and `.wasm` isn't included.
    let machine = public.join("os.bin");
    // From the package `binaryen`.
    run(&root(), Command::new("wasm-opt").args(["-O3", "--all-features", "-o"]).arg(&machine).arg(root().join("target").join(TARGET).join("release/fos_web.wasm")))?;

    // The public name of the website at Google. Without it, nobody can sign in there.
    let google = fs::read_to_string(server.join("google-client-id")).unwrap_or_default();
    let page = |name: &str| fs::read_to_string(root().join("crates/web/page").join(name)).unwrap();
    let files = ["index.html", "worker.js", "signed-in.html"].map(|name| (name, page(name)));
    // Browsers keep files for good, so every change needs new addresses.
    let mut hash = Sha1::new();
    hash.update(fs::read(&machine).unwrap());
    files.iter().for_each(|(_, text)| hash.update(text));
    hash.update(page("sites.json"));
    hash.update(&google);
    let version: String = hash.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
    // Many of them ask for a link to where their data is from.
    let sites: Vec<serde_json::Value> = serde_json::from_str(&page("sites.json")).unwrap();
    let link = |s: &serde_json::Value| {
        let text = s["credit"].as_str().or(s["name"].as_str()).unwrap();
        format!("<a href=\"{}\" target=\"_blank\">{text}</a>", s["link"].as_str().unwrap())
    };
    let credits = sites.iter().map(link).collect::<Vec<_>>().join(" ");
    for (name, text) in &files {
        fs::write(public.join(name), text.replace("VERSION", &version).replace("CREDITS", &credits).replace("GOOGLE_CLIENT", google.trim())).unwrap();
    }
    // The server puts these in front of every question, where nobody can change them.
    fs::write(server.join("instructions.md"), [fos_harness::INSTRUCTIONS, fos_harness::IN_A_PAGE].concat()).unwrap();
    println!("built version {version} into {}", public.display());
    Ok(())
}

/// Put main on the website, and wait until it's there.
pub fn publish() -> Res<()> {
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

/// Everyone can download the machine, so only extensions from this repo are in it.
#[cfg(test)]
#[test]
fn nothing_private_goes_online() {
    let web = fs::read_to_string(root().join("extensions/web.rs")).unwrap();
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
