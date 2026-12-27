//! Builds the machine for a web page, into a checkout of the website that shows it.
use crate::vm::root;
use sha1::{Digest, Sha1};
use std::{fs, path::Path, process::Command};

/// What a browser runs.
pub const TARGET: &str = "wasm32-unknown-unknown";

fn run(c: &mut Command) {
    let ok = c.current_dir(root()).status().unwrap_or_else(|e| panic!("{c:?}: {e}")).success();
    assert!(ok, "{c:?} failed");
}

pub fn build(site: &Path) {
    let site = site.canonicalize().expect("a checkout of the website");
    let (public, server) = (site.join("public/os"), site.join("src/os"));
    let home = std::env::var("HOME").unwrap_or_default();
    // Everyone can download this, so it leaves out the names of folders here.
    let quiet = format!("--config=target.{TARGET}.rustflags=['--remap-path-prefix={home}=~']");
    let small = ["--config=profile.release.strip=true", "--config=profile.release.lto=true"];
    run(Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "--quiet", "--release", "-p", "fos-web", "--target", TARGET])
        .args(small)
        .arg(quiet));
    fs::create_dir_all(&public).unwrap();
    fs::create_dir_all(&server).unwrap();
    let machine = public.join("os.wasm");
    // From the package `binaryen`.
    run(Command::new("wasm-opt").args(["-O3", "--all-features", "-o"]).arg(&machine).arg(root().join("target").join(TARGET).join("release/fos_web.wasm")));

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
}
