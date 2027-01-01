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
mod steps;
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
mod unused;
mod updates;
mod viewer;
mod vm;
mod web;

const ROOM_FOR_YEARS_OF_HISTORY: u64 = 4 << 30;

// WHY: the cargo that we start would pass it on, and then build `ring`, and all that uses it, again after every `cargo test`.
fn forget_which_package_cargo_runs() {
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("CARGO_MANIFEST_") || n.starts_with("CARGO_PKG_")) {
            std::env::remove_var(name);
        }
    }
}

fn main() {
    forget_which_package_cargo_runs();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let edition_with_its_extensions = args.iter().find_map(|a| a.strip_prefix("--edition="));
    match args.first().map(String::as_str) {
        Some("build") => {
            println!("{}", vm::build(edition_with_its_extensions, false).display());
            land::or_stop(site::page_for_this_same_machine());
        }
        Some("run") => {
            let name = args.iter().find_map(|a| a.strip_prefix("--name=")).unwrap_or("main");
            let model = args.iter().find_map(|a| a.strip_prefix("--model="));
            let port = args.iter().find_map(|a| a.strip_prefix("--port=")).map(|p| {
                p.parse().unwrap_or_else(|_| {
                    eprintln!("{p} isn't a port");
                    std::process::exit(2);
                })
            });
            let screen = if has("--headless") { Screen::Nowhere } else if port.is_some() || has("--web") { Screen::Browser(port) } else { Screen::WindowOrBrowser };
            let folder_of_the_updater = args.iter().find_map(|a| a.strip_prefix("--updates="));
            run(name, edition_with_its_extensions, model, folder_of_the_updater, has("--fresh"), screen)
        }
        Some("connect") if args.get(1).is_some_and(|a| a == "google") => connect::run(args.get(2).map(String::as_str)),
        Some("connect") if args.get(1).is_some_and(|a| a == "t3") => t3::run(&args[2..]),
        Some("site") if args.len() == 2 => land::or_stop(site::build(args[1].as_ref())),
        Some("publish") => land::or_stop(site::publish()),
        Some("check") => {
            if !has("--all") && check::usual() {
                steps::let_the_queue_do_it_if_this_computer_has_one(&["check"]);
            }
            passed::TRY_ALL_AGAIN.store(has("--all"), std::sync::atomic::Ordering::Relaxed);
            check::run(false)
        }
        Some("rules") => check::rules_only(false),
        Some("review") => land::print_what_a_reviewer_needs(),
        Some("land") => land::land(has("--owner-said-yes")),
        Some("bridge") if args.len() == 2 => vm::bridge_from_a_child_of_qemu(&args[1]),
        Some("e2e") => e2e::run(&args[1..], false),
        Some("eval") => eval::run(&args[1..]),
        Some("gallery") => gallery::run(&args[1..]),
        _ => {
            eprintln!("usage: cargo xtask run [--fresh] [--name=x] [--model=x] [--edition=file] [--updates=folder] [--web | --port=n | --headless] | connect google [file] | connect t3 [link] | e2e [name...] | eval [model...] | gallery [model] [--only=x,y] | build [--edition=file] | site <folder> | check [--all] | rules | review | land | publish");
            std::process::exit(2);
        }
    }
}

enum Screen {
    WindowOrBrowser,
    Browser(PortIfItStaysTheSame),
    Nowhere,
}

type PortIfItStaysTheSame = Option<u16>;

fn run(name: &str, edition: Option<&str>, model: Option<&str>, folder_of_the_updater: Option<&str>, fresh: bool, screen: Screen) {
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
    if let Err(why) = migrate::bring_up_to_date_if_old(&dir.join("disk.img"), ROOM_FOR_YEARS_OF_HISTORY) {
        eprintln!("{why}. Nothing was changed.");
        std::process::exit(1);
    }
    let mut m = vm::Machine::create(dir, &efi, ROOM_FOR_YEARS_OF_HISTORY);
    let (window, port) = match screen {
        Screen::WindowOrBrowser if display => (true, None),
        Screen::WindowOrBrowser => (false, Some(None)),
        Screen::Browser(port) => (false, Some(port)),
        Screen::Nowhere => (false, None),
    };
    m.window = window;
    m.reaches_the_real_internet = true;
    m.echo = true;
    println!("disk: {}\nmessages go to: {}", m.dir.join("disk.img").display(), m.dir.join("outbox.txt").display());
    match model {
        Some(model) => {
            println!("model: {}, through OpenRouter (--model=simulated for the free script)", model.name_and_effort);
            let _ = m.outside.model.set(model);
        }
        None => println!("model: simulated"),
    }
    if let Some(google) = connect::Google::that_connect_left() {
        println!("Google: signed in, for reading the calendar and mail");
        let _ = m.outside.google.set(google);
    }
    m.outside.t3.paired_in(t3::file());
    if let Some(folder) = folder_of_the_updater {
        m.outside.updates.are_in(folder.into());
    }
    m.shares_its_memory_with_us = port.is_some();
    let page_built_before_the_machine_is_on = port.map(|_| land::or_stop(site::page_for_this_same_machine()));
    m.start();
    if let (Some(port), Some(page)) = (port, page_built_before_the_machine_is_on) {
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
