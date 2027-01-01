use crate::{lang, land::{git, is_main_but_for_what_only_people_read, Res}, passed::turn, viewer::with_sheets, vm::root, web};
use fos_ui::Theme;
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, OnceLock},
    thread,
    time::Duration,
};

const WEBSITE_THAT_A_PUSH_PUTS_ONLINE: &str = "https://github.com/FredericDesgreniers/frde-me.git";
const PAGE: &str = "https://frde.me/os";

fn run(dir: &Path, c: &mut Command) -> Res<()> {
    let ok = c.current_dir(dir).status().map_err(|e| format!("{c:?}: {e}"))?.success();
    if ok { Ok(()) } else { Err(format!("{c:?} failed")) }
}

#[derive(Clone, Default)]
pub struct Page {
    pub html: Packed,
    pub worker: Packed,
    pub database: Packed,
    pub looks_for_it: Packed,
    pub programs: Vec<(String, Packed)>,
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

const SAYS_IT_IS_ONLINE: &str = "const HOME = \"/os/\", LINKED = false;";
const SAYS_IT_IS_ON_THIS_COMPUTER: &str = "const HOME = \"./\", LINKED = true;";

fn page(name: &str) -> String {
    let read = |name| fs::read_to_string(root().join("crates/web/page").join(name)).unwrap();
    read(name).replace("/* OPENS */", read("opens.js").trim_end()).replace("/* COLOURS */", &colours_of_the_machine()).replace("<!-- SKY -->", &fos_ui::wallpaper_svg()).replace("<!-- MARK -->", &fos_ui::mark_svg())
}

fn page_of_the_database() -> Res<String> {
    let made = lang::page_of_the_database()?;
    let read = |end: &str| fs::read_to_string(made.with_extension(end)).map_err(|e| format!("{}: {e}", made.display()));
    let (html, style, script) = (read("html")?, read("css")?, read("js")?);
    let (_, tags) = html.split_once("<body>").ok_or("the page of the database has no body")?;
    let (tags, _) = tags.split_once("<script ").ok_or("the page of the database has no script")?;
    for (text, would_end_it) in [(&script, "</script"), (&style, "</style")] {
        if text.contains(would_end_it) {
            return Err(format!("the page of the database has {would_end_it} in it, which would end it there"));
        }
    }
    Ok(page("db.html").replace("/* STYLE */", &style).replace("<!-- PAGE -->", &format!("{tags}<script type=\"module\">{script}</script>")))
}

fn colours_of_the_machine() -> String {
    let one = |name: &str| {
        let t = Theme::named(name);
        format!(":root[data-theme={name}] {{ color-scheme: {name}; --text: #{:06x}; --behind: #{:06x}; }}\n  #sky .{name} {{ display: none; }} [data-theme={name}] #sky .{name} {{ display: inline; }}", t.text, t.sky_from_the_top_down[1])
    };
    Theme::NAMES.map(one).join("\n  ")
}

pub fn page_for_this_same_machine() -> Res<Page> {
    let program = lang::page()?;
    let programs = programs_by_what_is_in_them(&[("rest", lang::rest_of(&program)), ("os", program), ("apps", lang::what_runs_apps()?)])?;
    let here = |page: String| page.replace(SAYS_IT_IS_ONLINE, SAYS_IT_IS_ON_THIS_COMPUTER);
    let all = [with_sheets(&here(page("index.html")).replace("GOOGLE_CLIENT", "")), page("worker.js"), here(page_of_the_database()?), page("look.js")].map(|t| with_programs(t, &programs));
    let version = version_of_exactly_these(&all.each_ref().map(|t| t.as_bytes()));
    let [html, worker, database, looks_for_it] = all;
    let text = |t: String| Packed::new(t.replace("VERSION", &version).into_bytes());
    let programs = programs.into_iter().map(|p| Ok((p.name, Packed::new(p.all)?))).collect::<Res<_>>()?;
    Ok(Page { html: text(html)?, worker: text(worker)?, database: text(database)?, looks_for_it: text(looks_for_it)?, programs, version })
}

impl Page {
    pub fn program(&self, path: &str) -> Option<&Packed> {
        let name = path.strip_prefix('/')?;
        self.programs.iter().find(|(n, _)| n == name).map(|(_, p)| p)
    }
}

struct Program {
    stands_for: &'static str,
    name: String,
    all: Vec<u8>,
}

fn programs_by_what_is_in_them(files: &[(&'static str, PathBuf)]) -> Res<Vec<Program>> {
    files.iter().map(|(stands_for, from)| {
        let all = fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
        // WHY: what Cloudflare keeps close to visitors depends on the end of the name, and `.wasm` isn't included.
        Ok(Program { stands_for, name: format!("{stands_for}.{}.bin", version_of_exactly_these(&[&all])), all })
    }).collect()
}

fn with_programs(page: String, programs: &[Program]) -> String {
    programs.iter().fold(page, |page, p| {
        let word = p.stands_for.to_uppercase();
        page.replace(&format!("{word}_NAME"), &p.name).replace(&format!("{word}_BYTES"), &p.all.len().to_string())
    })
}

fn version_of_exactly_these(files: &[&[u8]]) -> String {
    let mut hash = Sha1::new();
    files.iter().for_each(|f| hash.update(f));
    hash.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

pub fn build(site: &Path) -> Res<()> {
    let site = site.canonicalize().map_err(|e| format!("{}: {e}", site.display()))?;
    let (public, server) = (site.join("public/os"), site.join("src/os"));
    let model_that_people_are_told: fos_json::Value = fos_json::from_str(&page("model.json")).unwrap();
    let asked = fs::read_to_string(server.join("model.ts")).unwrap_or_default();
    if !asked.contains(&format!("const MODEL = {};", model_that_people_are_told["id"])) {
        return Err(format!("the website asks another model than {}, which crates/web/page/model.json names", model_that_people_are_told["id"]));
    }
    let program = lang::page_in_which_the_whole_system_ran()?;
    fs::create_dir_all(&server).unwrap();

    // WHY: without this, nobody can sign in there with Google.
    let public_name_at_google = fs::read_to_string(server.join("google-client-id")).unwrap_or_default();
    let version = write_all_that_browsers_get(&public, &program, &public_name_at_google)?;
    let put_before_every_question_by_the_server = [fos_harness::INSTRUCTIONS, fos_harness::IN_A_PAGE].concat();
    fs::write(server.join("instructions.md"), put_before_every_question_by_the_server).unwrap();
    println!("built version {version} into {}", public.display());
    Ok(())
}

pub fn write_all_that_browsers_get(public: &Path, program: &Path, public_name_at_google: &str) -> Res<String> {
    fs::create_dir_all(public).unwrap();
    let programs = programs_by_what_is_in_them(&[("os", program.to_path_buf()), ("rest", lang::rest_of(program)), ("apps", lang::what_runs_apps()?), ("vault", lang::vault_that_locks_the_disk_of_the_page()?)])?;
    for p in &programs {
        fs::write(public.join(&p.name), &p.all).map_err(|e| e.to_string())?;
    }
    let mut all = vec![public_name_at_google.as_bytes().to_vec()];
    let mut files = ["index.html", "worker.js", "signed-in.html", "look.js"].map(|name| (name, with_programs(page(name), &programs))).to_vec();
    files.push(("db.html", page_of_the_database()?));
    all.extend(files.iter().map(|(_, text)| text.clone().into_bytes()));
    let version = version_of_exactly_these(&all.iter().map(Vec::as_slice).collect::<Vec<_>>());
    for (name, text) in &files {
        fs::write(public.join(name), text.replace("VERSION", &version).replace("GOOGLE_CLIENT", public_name_at_google.trim())).unwrap();
    }
    Ok(version)
}

pub fn publish() -> Res<()> {
    let _nobody_else_replaces_what_we_wait_to_see = turn("publishing", false);
    let copy = root().join("run/site");
    push(&root(), WEBSITE_THAT_A_PUSH_PUTS_ONLINE, &copy, &|site| {
        let remove_what_we_no_longer_build = || fs::remove_dir_all(site.join("public/os"));
        remove_what_we_no_longer_build().map_err(|e| e.to_string())?;
        build(site)?;
        let whether_its_own_half_fits_this_version = [&["install", "--frozen-lockfile"][..], &["test"], &["run", "build"]];
        for args in whether_its_own_half_fits_this_version {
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

fn push(dir: &Path, website: &str, new_copy: &Path, make: &dyn Fn(&Path) -> Res<()>) -> Res<()> {
    let commit = git(dir, &["rev-parse", "HEAD"])?;
    let is_main = || is_main_but_for_what_only_people_read(dir, &commit);
    if !is_main()? || !git(dir, &["status", "--porcelain"])?.is_empty() {
        return Err("Only what is on main goes online, and this is something else.".into());
    }
    if new_copy.exists() {
        fs::remove_dir_all(new_copy).map_err(|e| e.to_string())?;
    }
    git(dir, &["clone", "--quiet", "--depth=1", "--branch=main", website, &new_copy.to_string_lossy()])?;
    let who_we_are_may_only_be_known_here = ["user.name", "user.email"];
    for key in who_we_are_may_only_be_known_here {
        if let Ok(who) = git(dir, &["config", key]) {
            git(new_copy, &["config", key, &who])?;
        }
    }
    make(new_copy)?;
    git(new_copy, &["add", "--all", "public/os", "src/os"])?;
    if git(new_copy, &["diff", "--cached", "--name-only"])?.is_empty() {
        return Ok(());
    }
    if !is_main()? {
        return Err("Main moved in the meantime. Landing that puts it online too.".into());
    }
    let what = git(dir, &["log", "-1", "--format=%h: %s"])?;
    git(new_copy, &["commit", "--quiet", "-m", &format!("Update frde_os to {what}")])?;
    git(new_copy, &["push", "--quiet", "origin", "main"]).map(drop)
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

#[cfg(test)]
#[test]
fn every_change_gets_new_addresses_as_browsers_keep_files_for_good() {
    let all = [&["a", "b"][..], &["a", "c"], &["c", "b"]].map(|files| version_of_exactly_these(&files.iter().map(|f| f.as_bytes()).collect::<Vec<_>>()));
    assert!(all[0] != all[1] && all[0] != all[2] && all[1] != all[2]);
}

#[cfg(test)]
#[test]
fn a_page_only_ever_gets_the_programs_that_it_was_made_with() {
    let program = |stands_for, all: &str| Program { stands_for, name: format!("{stands_for}.{}.bin", version_of_exactly_these(&[all.as_bytes()])), all: all.into() };
    let made_with = |machine: &str| ["index.html", "worker.js"].map(|name| with_programs(page(name), &[program("os", machine), program("rest", "comes later"), program("apps", "runs apps"), program("vault", "locks")]));
    let [one, other] = ["one", "another"].map(made_with);
    assert!(one[0] != other[0], "what is online could be another program than the page names");
    for text in one {
        assert!(!["_NAME\"", "_BYTES\""].iter().any(|word| text.contains(word)), "a program has no name");
        assert!(text.contains(&program("apps", "runs apps").name));
    }
}

#[cfg(test)]
#[test]
fn any_version_fits_the_page() {
    for name in ["index.html", "worker.js", "db.html"] {
        let text = fs::read_to_string(root().join("crates/web/page").join(name)).unwrap();
        let after: Vec<&str> = text.split("VERSION").skip(1).collect();
        assert!(!after.is_empty() && after.iter().all(|t| t.starts_with('"')), "{name}: a version can start with a digit, so it only fits at the end of a text");
    }
}

#[cfg(test)]
#[test]
fn the_page_starts_with_the_sky_of_the_machine() {
    let page = page("index.html");
    for part in [colours_of_the_machine(), fos_ui::wallpaper_svg(), fos_ui::mark_svg()] {
        assert_eq!(page.matches(&part).count(), 1);
    }
}

#[cfg(test)]
#[test]
fn the_page_can_be_told_where_it_comes_from() {
    for name in ["index.html", "db.html"] {
        assert_eq!(page(name).matches(SAYS_IT_IS_ONLINE).count(), 1);
    }
}

#[cfg(test)]
#[test]
fn only_extensions_from_this_repo_go_online() {
    let web = fs::read_to_string(root().join("extensions/web.frde")).unwrap();
    for file in web.split("include").skip(1) {
        let name = file.strip_prefix("_str!(\"").and_then(|f| f.split_once('"')).expect("only `include_str!(\"name.js\")`").0;
        assert!(git(&root(), &["ls-files", "--error-unmatch", &format!("extensions/{name}")]).is_ok(), "{name} isn't in this repo, and everyone can download the machine");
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

    refused(push(&os, url, &copy, &|_| Err("tests failed".into())), "tests failed");
    fs::write(os.join("a"), "2").unwrap();
    refused(push(&os, url, &copy, &make), "Only what is on main");
    git(&os, &["checkout", "-q", "a"]).unwrap();
    let main_moves_while_it_is_built = |file: &'static str| {
        let (os, make) = (&os, &make);
        move |site: &Path| {
            make(site)?;
            fs::write(os.join(file), "2").unwrap();
            git(os, &["add", "."])?;
            git(os, &["commit", "-q", "-m", "Next"]).map(drop)
        }
    };
    refused(push(&os, url, &copy, &main_moves_while_it_is_built("b")), "Main moved");
    assert_eq!(shown(), "public/os/old.js");
    let someone_changes_the_website_meanwhile = |copy: &Path| {
        make(copy)?;
        git(&site, &["-c", "user.name=t", "-c", "user.email=t@localhost", "commit", "-q", "--allow-empty", "-m", "Theirs"])?;
        git(&site, &["push", "-q", url, "main"]).map(drop)
    };
    refused(push(&os, url, &copy, &someone_changes_the_website_meanwhile), "push");
    assert_eq!(shown(), "public/os/old.js");

    push(&os, url, &copy, &main_moves_while_it_is_built("README.md")).unwrap();
    assert_eq!((shown(), count()), ("public/os/new\nsrc/os/new".into(), "3".into()));
    push(&os, url, &copy, &make).unwrap();
    assert_eq!(count(), "3", "the same again changed something");
    fs::remove_dir_all(&dir).unwrap();
}
