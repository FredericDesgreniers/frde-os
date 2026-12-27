//! Build, run and test the OS in QEMU.
//!
//!   cargo xtask run [--fresh] [--name=x] [--model=x] [--edition=file] [--web | --headless]   boot it
//!   cargo xtask connect google [file]        let the system read your calendar and mail
//!   cargo xtask eval [model...]              score real models on everyday requests
//!   cargo xtask e2e [name...]                boot real VMs and break them
//!   cargo xtask build [--edition=file]       just build the EFI file
//!   cargo xtask site <folder>                build it for a web page, into a checkout of the website
//!   cargo xtask check                        layers, clippy and simulated tests
//!   cargo xtask rules                        take out each rule in rules.toml, to see that a test notices
//!   cargo xtask review                       print what a reviewer needs for this branch
//!   cargo xtask land                         check everything, move main to this branch, and publish it
//!   cargo xtask publish                      put main on the website, if landing couldn't
//!
//! Owns: building, running and testing the system on a computer with Linux, and putting it on the website.
//! Never: holds behaviour of the system itself.
//! Instead: that goes in the library it belongs to, and what tests share in `sim`. The eval's own pages and player stay here.
//! Distrusts: whoever connects to the viewer.
mod check;
mod rules;
mod connect;
mod e2e;
mod eval;
mod land;
mod migrate;
mod model;
mod picture;
mod site;
mod viewer;
mod vm;
mod web;

/// Room for years of history. The file only takes up what is used.
const DISK_BYTES: u64 = 4 << 30;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    // Which extensions to offer: a file like `extensions/computer.rs`, also from outside this repo.
    let edition = args.iter().find_map(|a| a.strip_prefix("--edition="));
    match args.first().map(String::as_str) {
        Some("build") => println!("{}", vm::build(edition).display()),
        Some("run") => {
            // Each name is a separate computer with its own disk.
            let name = args.iter().find_map(|a| a.strip_prefix("--name=")).unwrap_or("main");
            let model = args.iter().find_map(|a| a.strip_prefix("--model="));
            run(name, edition, model, has("--fresh"), has("--web"), has("--headless"))
        }
        Some("connect") if args.get(1).is_some_and(|a| a == "google") => connect::run(args.get(2).map(String::as_str)),
        Some("site") if args.len() == 2 => land::or_stop(site::build(args[1].as_ref())),
        Some("publish") => land::or_stop(site::publish()),
        Some("check") => check::run(),
        Some("rules") => check::rules_only(),
        Some("review") => land::review(),
        Some("land") => land::land(has("--owner-said-yes")),
        Some("bridge") if args.len() == 2 => vm::bridge(&args[1]),
        Some("e2e") => e2e::run(&args[1..]),
        Some("eval") => eval::run(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask run [--fresh] [--name=x] [--model=x] [--edition=file] [--web | --headless] | connect google [file] | e2e [name...] | eval [model...] | build [--edition=file] | site <folder> | check | rules | review | land | publish");
            std::process::exit(2);
        }
    }
}

fn run(name: &str, edition: Option<&str>, model: Option<&str>, fresh: bool, web: bool, headless: bool) {
    let model = model::Model::choose(model).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let efi = vm::build(edition);
    let dir = vm::root().join("run").join(name);
    if fresh {
        let _ = std::fs::remove_file(dir.join("disk.img"));
    }
    let display = ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
    if let Err(why) = migrate::migrate(&dir.join("disk.img"), DISK_BYTES) {
        eprintln!("{why}. Nothing was changed.");
        std::process::exit(1);
    }
    let mut m = vm::Machine::create(dir, &efi, DISK_BYTES);
    m.window = display && !web && !headless;
    m.internet = true;
    m.echo = true;
    println!("disk: {}\nmessages go to: {}", m.dir.join("disk.img").display(), m.dir.join("outbox.txt").display());
    match model {
        Some(model) => {
            println!("model: {}, through OpenRouter (--model=simulated for the free script)", model.name);
            let _ = m.outside.model.set(model);
        }
        None => println!("model: simulated"),
    }
    if let Some(google) = connect::Google::open() {
        println!("Google: signed in, for reading the calendar and mail");
        let _ = m.outside.google.set(google);
    }
    m.share_memory = !m.window && !headless;
    m.start();
    if m.share_memory {
        m.expect("READY");
        let address = viewer::start(&m);
        println!("\n  There's no display here, so open the screen in your browser:\n\n    {address}\n\n  Ctrl+C here turns the computer off.\n");
    }
    m.wait_exit();
}
