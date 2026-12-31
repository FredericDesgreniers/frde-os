//! Build, run and test the OS in QEMU.
//!
//!   cargo xtask run [--fresh] [--name=x] [--model=x] [--edition=file] [--updates=folder] [--web | --port=n | --headless]   boot it
//!   cargo xtask connect google [file]        let the system read your calendar and mail
//!   cargo xtask connect t3 [link]            pair with T3 Code on one of your computers
//!   cargo xtask eval [model...]              score real models on everyday requests
//!   cargo xtask gallery [model] [--only=x,y] let a real model design screens, and take pictures of them
//!   cargo xtask e2e [name...]                boot real VMs and break them
//!   cargo xtask build [--edition=file]       just build it: the EFI file, and the page for browsers
//!   cargo xtask site <folder>                build it for a web page, into a checkout of the website
//!   cargo xtask check [--all]                layers, clippy and simulated tests: a tenth of the long random ones, or all
//!   cargo xtask rules                        take out each rule in rules.toml, to see that a test notices
//!   cargo xtask review                       print what a reviewer needs for this branch
//!   cargo xtask land                         check everything, move main to this branch, and publish it
//!   cargo xtask publish                      put main on the website, if landing couldn't
//!
//! Owns: building, running and testing the system on a computer with Linux, putting it on the website,
//! and what the machine asks of the outside: the model, signing in, the files of pictures, the connections to T3 Code with their keys, and passing on that an update is wanted.
//! Never: holds behaviour of the system itself.
//! Instead: that goes in the library it belongs to, and what tests share in `sim`. The eval's own pages and player stay here.
//! Distrusts: whoever connects to the viewer, what the machine asks, and what the servers it talks to answer.
mod check;
mod comments;
mod rules;
mod connect;
mod e2e;
mod eval;
mod lang;
mod gallery;
#[cfg(test)]
mod hostile;
mod land;
mod marks;
mod migrate;
mod model;
mod names;
mod passed;
mod picture;
mod pictures;
mod relay;
mod site;
mod t3;
mod updates;
mod viewer;
mod vm;
mod web;

/// Room for years of history. The file only takes up what is used.
const DISK_BYTES: u64 = 4 << 30;

fn main() {
    // `cargo run` says which package this is. The cargo that we start would pass that
    // on, and then build `ring`, and all that uses it, again after every `cargo test`.
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("CARGO_MANIFEST_") || n.starts_with("CARGO_PKG_")) {
            std::env::remove_var(name);
        }
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    // Which extensions to offer: a file like `extensions/computer.frde`, also from outside this repo.
    let edition = args.iter().find_map(|a| a.strip_prefix("--edition="));
    match args.first().map(String::as_str) {
        Some("build") => {
            println!("{}", vm::build(edition, false).display());
            // `run` needs this too, and then has it at once.
            land::or_stop(site::linked());
        }
        Some("run") => {
            // Each name is a separate computer with its own disk.
            let name = args.iter().find_map(|a| a.strip_prefix("--name=")).unwrap_or("main");
            let model = args.iter().find_map(|a| a.strip_prefix("--model="));
            // For a machine that others reach through something that lets only them in.
            let port = args.iter().find_map(|a| a.strip_prefix("--port=")).map(|p| {
                p.parse().unwrap_or_else(|_| {
                    eprintln!("{p} isn't a port");
                    std::process::exit(2);
                })
            });
            let screen = if has("--headless") { Screen::Nowhere } else if port.is_some() || has("--web") { Screen::Browser(port) } else { Screen::Any };
            // Where something else says which versions there are, and hears when to install one.
            let updates = args.iter().find_map(|a| a.strip_prefix("--updates="));
            run(name, edition, model, updates, has("--fresh"), screen)
        }
        Some("connect") if args.get(1).is_some_and(|a| a == "google") => connect::run(args.get(2).map(String::as_str)),
        Some("connect") if args.get(1).is_some_and(|a| a == "t3") => t3::run(&args[2..]),
        Some("site") if args.len() == 2 => land::or_stop(site::build(args[1].as_ref())),
        Some("publish") => land::or_stop(site::publish()),
        Some("check") => {
            passed::TRY_ALL_AGAIN.store(has("--all"), std::sync::atomic::Ordering::Relaxed);
            check::run(false)
        }
        Some("rules") => check::rules_only(false),
        Some("review") => land::print_what_a_reviewer_needs(),
        Some("land") => land::land(has("--owner-said-yes")),
        Some("bridge") if args.len() == 2 => vm::bridge(&args[1]),
        Some("e2e") => e2e::run(&args[1..], false),
        Some("eval") => eval::run(&args[1..]),
        Some("gallery") => gallery::run(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask run [--fresh] [--name=x] [--model=x] [--edition=file] [--updates=folder] [--web | --port=n | --headless] | connect google [file] | connect t3 [link] | e2e [name...] | eval [model...] | gallery [model] [--only=x,y] | build [--edition=file] | site <folder> | check [--all] | rules | review | land | publish");
            std::process::exit(2);
        }
    }
}

/// Where the machine's screen goes.
enum Screen {
    /// A window, or the browser if there's no display.
    Any,
    Browser(Option<u16>),
    Nowhere,
}

fn run(name: &str, edition: Option<&str>, model: Option<&str>, updates: Option<&str>, fresh: bool, screen: Screen) {
    let model = model::Model::choose(model).unwrap_or_else(|why| {
        eprintln!("{why}");
        std::process::exit(2);
    });
    let efi = vm::build(edition, true);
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
    let (window, port) = match screen {
        Screen::Any if display => (true, None),
        Screen::Any => (false, Some(None)),
        Screen::Browser(port) => (false, Some(port)),
        Screen::Nowhere => (false, None),
    };
    m.window = window;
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
    m.outside.t3.paired_in(t3::file());
    if let Some(folder) = updates {
        m.outside.updates.are_in(folder.into());
    }
    m.share_memory = port.is_some();
    // Before the machine is on, because building can take a while.
    let page = port.map(|_| land::or_stop(site::linked()));
    m.start();
    if let (Some(port), Some(page)) = (port, page) {
        m.expect("READY");
        let address = viewer::start(&m, page, port).unwrap_or_else(|e| {
            eprintln!("The screen can't be shown in a browser: {e}");
            m.kill();
            std::process::exit(1);
        });
        println!("\n  Open the screen in your browser:\n\n    {address}\n\n  Ctrl+C here turns the computer off.\n");
    }
    m.wait_exit();
}
