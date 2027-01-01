use crate::{connect::Google, fetch::fetch, lang, image::Image, passed::{each, hash_with, hash_of_what_this_program_does, turn, turn_to_build_unless_all_is_fine, Passed, Results}, site::{self, Packed, Page}, socket::{Message, Nothing, Socket}, steps, viewer, vm::{self, Machine}};
use fos_harness::Moment;
use fos_net::Request;
use fos_sim::{net::make_checksums_right_again, Rng};
use std::{
    collections::VecDeque,
    fs,
    io::Write,
    os::unix::{fs::FileExt, net::UnixDatagram},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{atomic::Ordering::SeqCst, OnceLock},
    thread,
    time::{Duration, Instant},
};

pub type Case = (&'static str, fn(&mut Machine));
const DEPENDS_ON_THE_PAGE_TOO: &str = "approvals";
const DEPENDS_ON_SITES_OF_OTHERS: &str = "internet";
static PAGE_FOR_APPROVALS: OnceLock<Page> = OnceLock::new();
pub const CASES: &[Case] = &[
    ("agent", agent_builds_a_view),
    ("app", app_runs_without_the_model),
    ("thinks", an_app_thinks_while_the_rest_goes_on),
    ("freedom", agent_acts_without_asking),
    ("web", fetches_pages),
    (DEPENDS_ON_SITES_OF_OTHERS, real_https),
    ("account", signs_in),
    ("powercut-a", |m| power_cuts(m, 1)),
    ("powercut-b", |m| power_cuts(m, 2)),
    ("uncertain", interrupted_message_is_never_resent),
    ("offline", works_without_a_model),
    ("bad-disk", damaged_and_foreign_disks),
    ("bad-net", hostile_network),
    ("restart", restart_and_shutdown),
    ("update", asks_for_an_update),
    ("mouse", mouse_presses_a_button),
    ("sharp", a_sharp_screen_is_drawn_sharp),
    ("texts", knows_where_its_texts_are),
    ("elsewhere", a_browser_elsewhere_has_the_same_machine),
    (DEPENDS_ON_THE_PAGE_TOO, someone_approves_in_a_browser),
    ("history", goes_back_in_time),
    ("editing", keys_and_a_drag_edit_text),
    ("busy", input_waits_for_the_processor),
    ("panic", kernel_panic_recovers),
    ("disk-error", failed_flush_recovers),
    ("registers", interrupts_leave_the_registers),
    ("spaces", nothing_leaves_its_space),
];
// WHY: each needs a core and about 700 MB.
const MACHINES_AT_ONCE: usize = 4;
const DISK_BYTES: u64 = 64 << 20;

pub fn run(only: &[String], landing_goes_first: bool) {
    // WHY: a copy, because the next build in this checkout replaces it.
    let efi = vm::root().join(format!("run/e2e/kernel-{}.efi", std::process::id()));
    fs::create_dir_all(efi.parent().unwrap()).unwrap();
    // WHY: this ends before we wait for the turn for e2e, or two checkouts could wait for each other.
    let build = turn_to_build_unless_all_is_fine(landing_goes_first);
    fs::copy(vm::build(None, false), &efi).unwrap();
    no_registers_that_interrupts_do_not_save(&efi);
    fs::copy(lang::kernel(&vm::root().join("extensions/computer.frde"), true, false).unwrap_or_else(|e| panic!("{e}")), kernel_with_tests_inside()).unwrap();
    let page = PAGE_FOR_APPROVALS.get_or_init(|| site::page_for_this_same_machine().unwrap_or_else(|e| panic!("{e}")));
    drop(build);
    // WHY: we look at what passed only once it's our turn, because a case can fail for someone else while we wait.
    let turn = turn("e2e", landing_goes_first);
    let passed = Passed::shared_by_checkouts_that_decide_the_same_about(Results::Boots);
    let system = hash_with(&[&efi, &kernel_with_tests_inside()], &(hash_of_what_this_program_does() + &vm::hash_of_qemu_and_its_firmware()));
    let with_page = system.clone() + &page.version;
    let hash = |name: &str| if name == DEPENDS_ON_THE_PAGE_TOO { &with_page } else { &system };
    let wanted = |name: &str| match only {
        [] => !passed.has(&format!("e2e-{name}"), hash(name)),
        some => some.iter().any(|o| name.starts_with(o.as_str())),
    };
    let cases: Vec<Case> = CASES.iter().filter(|c| wanted(c.0)).copied().collect();
    if only.is_empty() && cases.len() < CASES.len() {
        println!("{} cases passed before with this same system. To repeat one, name it.", CASES.len() - cases.len());
    }
    let all = each(&cases, MACHINES_AT_ONCE, Some(&turn), |(name, case)| {
        let dir = vm::root().join("run/e2e").join(name);
        let _ = fs::remove_dir_all(&dir);
        passed.forget_as_it_runs_again(&format!("e2e-{name}"), hash(name));
        let step = format!("boots/{name}");
        steps::begins(&step);
        let mut m = Machine::create(dir, &efi, DISK_BYTES);
        let t = Instant::now();
        let ok = catch_unwind(AssertUnwindSafe(|| case(&mut m))).is_ok();
        println!("{} {name} ({:.1}s)", if ok { "ok    " } else { "FAILED" }, t.elapsed().as_secs_f32());
        steps::ends(&step, ok, if ok { "" } else { "what the machine said is in the log" });
        if ok && *name != DEPENDS_ON_SITES_OF_OTHERS {
            passed.add(&format!("e2e-{name}"), hash(name));
        }
        ok
    });
    let _ = fs::remove_file(&efi);
    let _ = fs::remove_file(kernel_with_tests_inside());
    let failed = all.iter().filter(|ok| !**ok).count();
    println!("{} passed, {failed} failed", cases.len() - failed);
    if failed > 0 {
        std::process::exit(1);
    }
}

// WHY: interrupts only save the first 128 bits of the vector registers (`interrupt` in `frde-lang/layers/code/src/emit.frde`), so whatever uses
// more could spoil its own results, or keys. Our own compiler can't, so only what
// rustc makes is looked at: before that, a table between two functions can look like anything.
fn no_registers_that_interrupts_do_not_save(efi: &Path) {
    let out = Command::new("objdump").arg("-d").arg(efi).output().expect("run objdump, from binutils");
    let code = String::from_utf8_lossy(&out.stdout);
    let what_rustc_made = code.rsplit_once("Disassembly of section .text:").map_or("", |(_, last)| last);
    assert!(out.status.success() && what_rustc_made.contains("rdrand"), "objdump can't read the kernel");
    if let Some(l) = what_rustc_made.lines().find(|l| ["%ymm", "%zmm"].iter().any(|r| l.contains(r))) {
        eprintln!("The kernel uses larger registers than interrupts save. A crate probably renamed its switch in frde-lang/vault.sh:\n{l}");
        std::process::exit(1);
    }
}

fn boot(m: &mut Machine) {
    m.start();
    m.expect("READY");
}

fn skip_the_tour(m: &mut Machine) {
    let (x, y) = if m.has_a_sharp_screen { (2 * 511, 2 * -376) } else { (511, -376) };
    m.move_mouse(x, y);
    m.click();
    m.expect("the tour ended");
    m.move_mouse(-x, -y);
}

fn boot_online(m: &mut Machine) {
    boot(m);
    m.expect("network up, address 10.0.2.15");
}

fn agent_builds_a_view(m: &mut Machine) {
    boot_online(m);
    m.screenshot("1-home");
    m.type_line("plan my day");
    m.expect("view Today opened");
    m.expect("turn 1 ended");
    thread::sleep(Duration::from_millis(400));
    m.screenshot("2-generated-view");

    let (to_its_input, to_save_as_note) = (["tab", "tab"], ["tab", "tab"]);
    for k in to_its_input.into_iter().chain(["s", "h", "i", "p"]).chain(to_save_as_note).chain(["ret"]) {
        m.keys(&[k]);
    }
    m.expect("press:Today wrote update.md (4 B)");

    m.kill();
    let calls = m.outside.model_calls.load(SeqCst);
    boot_online(m);
    m.screenshot("3-after-power-cut");
    assert_eq!(m.outside.model_calls.load(SeqCst), calls, "showing a saved view must not call the model");
}

fn app_runs_without_the_model(m: &mut Machine) {
    boot_online(m);
    m.type_line("make a game");
    m.expect("view Ring opened");
    m.expect("turn 1 ended");
    let calls = m.outside.model_calls.load(SeqCst);
    let what_the_agent_said_has_faded_in = Duration::from_millis(1500);
    thread::sleep(what_the_agent_said_has_faded_in);
    let shots = ["9-app", "9-app-later"].map(|name| {
        let path = m.screenshot(name);
        thread::sleep(Duration::from_millis(200));
        fs::read(path).unwrap()
    });
    assert!(shots[0] != shots[1], "nothing in the app moved");
    for n in 1..=3 {
        m.keys(&["spc"]);
        m.expect(&format!("view:Ring wrote presses ({n} B)"));
    }
    let the_pill_has_made_room = Duration::from_millis(2500);
    thread::sleep(the_pill_has_made_room);
    m.screenshot("9-app-playing");
    m.kill();
    boot_online(m);
    m.keys(&["spc"]);
    m.expect("view:Ring wrote presses (4 B)");
    assert_eq!(m.outside.model_calls.load(SeqCst), calls, "playing must not call the model");
}

fn an_app_thinks_while_the_rest_goes_on(m: &mut Machine) {
    boot_online(m);
    m.type_line("think hard");
    m.expect("view Counter opened");
    m.expect("turn 1 ended");
    thread::sleep(Duration::from_millis(2500));
    m.keys(&["spc"]);
    m.expect("requested: go on in Counter");
    let it_shows_that_it_still_works = Duration::from_millis(1200);
    thread::sleep(it_shows_that_it_still_works);
    m.screenshot("9-app-thinks");
    let away_from_the_app_that_takes_all_keys = "f1";
    m.keys(&[away_from_the_app_that_takes_all_keys]);
    m.type_line("/write other things");
    m.expect("wrote other (6 B)");
    assert!(!m.said_since_the_last_start.iter().any(|l| l.contains("wrote counted")), "it was too quick to show anything");
    m.kill();
    boot(m);
    let begun_again = "view:Counter wrote counted";
    m.expect(begun_again);
}

fn real_https(m: &mut Machine) {
    use std::net::ToSocketAddrs;
    if ("example.com", 443).to_socket_addrs().is_err() {
        return println!("skipped internet: this computer is offline");
    }
    m.reaches_the_real_internet = true;
    boot_online(m);
    m.type_line("look at example.com");
    m.expect("wrote web page");
    m.expect("view Web opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("9-internet");
    m.type_line("/install Maps");
    m.expect("view Maps saved");
    // WHY: the streets could be here before we have looked at the map without them.
    m.plug_the_network_cable(false);
    m.type_line("/open Maps");
    m.expect("view Maps opened");
    thread::sleep(Duration::from_millis(300));
    let without_streets = m.pixels_that_only_change_with_the_view();
    m.plug_the_network_cable(true);
    let end = Instant::now() + vm::STUCK;
    while Instant::now() < end {
        thread::sleep(Duration::from_millis(500));
        if m.pixels_that_only_change_with_the_view() != without_streets {
            m.screenshot("9-map");
            return;
        }
    }
    panic!("no streets came for the map");
}

fn signs_in(m: &mut Machine) {
    const TOKEN: &str = "ya29.only-in-this-test";
    boot_online(m);
    m.type_line("/install Calendar");
    m.expect("Calendar: heard web, changed state");
    m.type_line("/open Calendar");
    m.expect("view Calendar opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("16-no-account");
    let from = m.said_since_the_last_start.len();
    assert!(m.outside.google.set(Google::pretend_for_tests(TOKEN)).is_ok());
    m.type_line("/install Calendar");
    m.expect_after(from, "Calendar: heard web, changed state");
    m.kill();
    let path = m.dir.join("disk.img");
    let disk = fs::read(&path).unwrap();
    assert!(!disk.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()), "the token is on the disk");
    let rt = fos_sim::open(Image(fs::OpenOptions::new().read(true).write(true).open(&path).unwrap()), 0, fos_sim::EXTENSIONS).ok().unwrap().0;
    let error = rt.state().views["Calendar"].vars["state"]["error"].as_str().unwrap().to_string();
    assert!(error.contains("www.googleapis.com"), "with a token, only the internet is missing: {error}");
}

fn agent_acts_without_asking(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write secret plans");
    m.expect("wrote secret");
    m.type_line("send a message to sam");
    m.expect("finished: ok");
    m.expect("turn 1 ended");
    let from = m.said_since_the_last_start.len();
    m.type_line("delete a file");
    m.expect_after(from, "deleted secret");
    // WHY: the message goes out alongside the end of the turn, so it can take longer.
    let end = Instant::now() + vm::STUCK;
    while m.outside.delivered.lock().unwrap().is_empty() && Instant::now() < end {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1);
}

fn fetches_pages(m: &mut Machine) {
    boot_online(m);
    m.type_line("/get http://10.0.2.100/page local");
    m.expect("wrote local (34 B)");
    m.type_line("/get http://10.0.2.100/large");
    m.expect("wrote 10.0.2.100/large (60000 B)");
    m.type_line("/get http://10.0.2.100/none");
    m.expect("answered 404");
    m.type_line("/get http://no-such-site.invalid/");
    m.expect("failed");
    m.type_line("look at http://10.0.2.100/page please");
    m.expect("wrote web page (34 B)");
    m.expect("view Web opened");
    thread::sleep(Duration::from_millis(300));
    m.screenshot("4-web-page");
}

fn power_cuts(m: &mut Machine, seed: u64) {
    const THE_BOOT_ITSELF: u64 = 1;
    let mut rng = Rng::new(seed);
    let mut saved = 0;
    for round in 0..8 {
        m.start();
        let open = m.expect("OPEN events=");
        let events: u64 = open["OPEN events=".len()..].split(' ').next().unwrap().parse().unwrap();
        assert!(events >= saved + THE_BOOT_ITSELF, "round {round}: had {saved} events, recovered {events}");
        let more_than_it_had_told_us = events > saved + THE_BOOT_ITSELF;
        assert!(open.contains("repaired=0") || more_than_it_had_told_us, "round {round}: had {saved} events, {open}");
        if rng.below(4) > 0 {
            m.expect("READY");
            for i in 0..1 + rng.below(4) {
                m.type_line(&format!("/write f{i} round {round}"));
            }
        }
        thread::sleep(Duration::from_millis(rng.below(120)));
        m.kill();
        saved = m.last_event_it_saved().max(events);
    }
    assert!(saved > 20, "only {saved} events were written");
}

fn interrupted_message_is_never_resent(m: &mut Machine) {
    m.outside.delivers_without_confirming.store(true, SeqCst);
    boot_online(m);
    m.type_line("/send sam hello");
    m.expect("effect 1 started");
    thread::sleep(Duration::from_millis(500));
    m.kill();
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1, "it was delivered, and the machine never heard so");
    m.outside.delivers_without_confirming.store(false, SeqCst);
    boot_online(m);
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1, "resent without asking");
    m.screenshot("5-uncertain");
    let the_second_button_on_home_drops_it = ["tab", "tab", "ret"];
    the_second_button_on_home_drops_it.iter().for_each(|k| m.keys(&[k]));
    m.expect("effect 1 dropped");
    assert_eq!(m.outside.delivered.lock().unwrap().len(), 1);
}

fn works_without_a_model(m: &mut Machine) {
    boot_online(m);
    m.plug_the_network_cable(false);
    m.expect("network down");
    m.type_line("/write todo buy milk");
    m.expect("user      wrote todo (8 B)");
    m.type_line("/timer 1 tea");
    m.expect("fired");
    m.type_line("plan my day");
    m.expect("turn 2 started");
    thread::sleep(Duration::from_millis(500));
    m.screenshot("8-no-network");
    assert_eq!(m.outside.model_calls.load(SeqCst), 0);
    m.plug_the_network_cable(true);
    m.expect("view Today opened");
}

fn damaged_and_foreign_disks(m: &mut Machine) {
    boot(m);
    m.type_line("/write keep this");
    m.expect("wrote keep");
    m.kill();
    let path = m.dir.join("disk.img");
    let disk = fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
    let (first_mirror, second_mirror) = (0, DISK_BYTES / 2);
    let wreck = |mirror| disk.write_all_at(&[0xa5; 65536], mirror).unwrap();
    wreck(first_mirror);
    m.start();
    let open = m.expect("OPEN events=");
    assert!(!open.contains("repaired=0"), "the second mirror didn't fill in: {open}");
    m.expect("READY");
    m.kill();

    wreck(first_mirror);
    wreck(second_mirror);
    let before = fs::read(&path).unwrap();
    m.start();
    m.expect("REFUSED");
    m.expect("READY");
    m.type_line("/write x y");
    m.expect("wrote x");
    thread::sleep(Duration::from_millis(1100));
    m.screenshot("6-damaged-disk");
    m.kill();
    assert!(fs::read(&path).unwrap() == before, "wrote to a disk it refused");

    m.attach_disk = false;
    boot(m);
    m.expect("disk: none found");
}

fn hostile_network(m: &mut Machine) {
    let tap = m.dir.join("tap");
    let wire = UnixDatagram::bind(&tap).expect("listen on the cable");
    wire.set_nonblocking(true).unwrap();
    m.shares_its_cable_with_us = true;
    boot_online(m);
    let mut rng = Rng::new(1);
    let (mut heard, mut changed, mut junk) = (VecDeque::new(), 0, 0);
    let mut card = None;
    for round in 0..6 {
        let from = m.said_since_the_last_start.len();
        let real_traffic_to_change = "/get http://10.0.2.100/page local";
        m.type_line(real_traffic_to_change);
        let end = Instant::now() + Duration::from_millis(1000);
        while Instant::now() < end {
            let mut b = [0; 65536];
            while let Ok(n) = wire.recv(&mut b) {
                if n >= 14 {
                    let sender = <[u8; 6]>::try_from(&b[6..12]).unwrap();
                    // WHY: the machine is the first to speak, because it asks everyone for an address.
                    card = card.or(Some(sender));
                    heard.push_back(b[..n].to_vec());
                }
                if heard.len() > 64 {
                    heard.pop_front();
                }
            }
            let known = rng.below(3) > 0 && !heard.is_empty();
            let mut f: Vec<u8> = if known {
                heard[rng.below(heard.len() as u64) as usize].clone()
            } else {
                (0..*rng.pick(&[1, 13, 14, 60, 1514, 1515, 2036, 2037, 4096, 60_000])).map(|_| rng.next() as u8).collect()
            };
            if known {
                for _ in 0..1 + rng.below(4) {
                    let at = 12 + rng.below(f.len().min(80) as u64 - 12) as usize;
                    f[at] = *rng.pick(&[0, 1, 0x7f, 0x80, 0xff]);
                }
                make_checksums_right_again(&mut f);
            }
            if let (Some(to), true) = (card, f.len() >= 6) {
                f[..6].copy_from_slice(&to);
            }
            if wire.send_to(&f, m.dir.join("wire")).is_ok() {
                *if known { &mut changed } else { &mut junk } += 1;
            }
        }
        m.type_line(&format!("/write still {round}"));
        let it_still_works = "wrote still";
        m.expect_after(from, it_still_works);
    }
    assert!(changed > 1000 && junk > 1000, "only {changed} changed packets and {junk} of junk arrived");
    let how_it_is_after_the_junk = m.said_since_the_last_start.iter().rposition(|l| l.contains("network up") || l.contains("network down")).unwrap();
    m.expect_after(how_it_is_after_the_junk, "network up");
    let from = m.said_since_the_last_start.len();
    m.plug_the_network_cable(false);
    m.expect_after(from, "network down");
    m.plug_the_network_cable(true);
    m.expect_after(from, "network up, address 10.0.2.15");
    m.type_line("/get http://10.0.2.100/page after");
    m.expect_after(from, "wrote after (34 B)");
    assert_eq!(m.said_since_the_last_start.iter().filter(|l| l.contains("READY")).count(), 1, "it had to restart");
}

fn restart_and_shutdown(m: &mut Machine) {
    boot(m);
    m.type_line("/write a b");
    m.expect("wrote a");
    let from = m.said_since_the_last_start.len();
    m.type_line("/reboot");
    let open = m.expect_after(from, "OPEN events=");
    assert!(open.contains("boots=2"), "{open}");
    m.expect_after(from, "READY");
    m.type_line("/off");
    m.wait_exit();
}

fn asks_for_an_update(m: &mut Machine) {
    let folder = m.dir.join("updates");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    m.outside.updates.are_in(folder.clone());
    let says = |text: &str| fs::write(folder.join("versions.json"), text).unwrap();
    says(r#"{"now": {"name": "one"}}"#);
    boot_online(m);
    m.expect("runs version one");
    skip_the_tour(m);
    says(r#"{"now": {"name": "one"}, "ready": {"name": "two", "news": ["Threads load faster", "Maps remember where you were", "A new sound for timers"], "more": 4}}"#);
    m.expect("version two is ready");
    thread::sleep(Duration::from_secs(1));
    m.screenshot("17-update");
    assert!(!folder.join("wanted").exists());
    let the_button_on_home = ["tab", "ret"];
    the_button_on_home.iter().for_each(|k| m.keys(&[k]));
    m.expect("requested: update");
    m.expect("finished: ok");
    assert!(folder.join("wanted").exists());
    m.kill();
    says(r#"{"now": {"name": "two", "news": ["Threads load faster"]}}"#);
    boot_online(m);
    m.expect("runs version two");
    thread::sleep(Duration::from_secs(1));
    m.screenshot("17-updated");
}

fn goes_back_in_time(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write todo first");
    m.expect("wrote todo (5 B)");
    m.type_line("plan my day");
    m.expect("turn 1 ended");
    m.type_line("/undo");
    m.expect("went back to event");
    m.kill();
    boot(m);
    m.type_line("/write secret hunter2");
    let line = m.expect("wrote secret");
    let secret = line.split_whitespace().skip_while(|w| *w != "EV").nth(1).expect("each event has its number");
    m.type_line("/write todo second try");
    m.expect("wrote todo (10 B)");
    m.type_line(&format!("go back to event {secret}"));
    m.expect("everything went back to event");
    m.kill();
    boot(m);
    m.type_line("/erase secret");
    m.expect("erased secret from history");
    m.kill();

    let what_is_really_on_the_disk = Image(fs::File::options().read(true).write(true).open(m.dir.join("disk.img")).unwrap());
    let mut rt = fos_sim::open(what_is_really_on_the_disk, 0, fos_sim::EXTENSIONS).ok().expect("the disk opens").0;
    assert_eq!(&*rt.state().files["todo"].content, "first");
    assert!(!rt.state().files.contains_key("secret"));
    assert!(rt.state().views.is_empty(), "undo left the view");
    let mut second = false;
    for n in 1..=rt.state().events {
        let was = rt.past(Moment::Event(n)).expect("all of it is still there");
        assert!(!format!("{was:?}").contains("hunter2"), "event {n} still has the secret");
        second |= was.files.get("todo").is_some_and(|f| &*f.content == "second try");
    }
    assert!(second, "what was undone must stay in history");
}

fn mouse_presses_a_button(m: &mut Machine) {
    boot_online(m);
    skip_the_tour(m);
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(400));
    let from_the_middle_to_the_button_of_the_pill = (193, 350);
    m.move_mouse(from_the_middle_to_the_button_of_the_pill.0, from_the_middle_to_the_button_of_the_pill.1);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.screenshot("7-conversation");
    m.move_mouse(-463, -206);
    m.click();
    thread::sleep(Duration::from_millis(900));
    m.screenshot("7-mouse");
    m.move_mouse(-226, -190);
    let from = m.said_since_the_last_start.len();
    m.move_and_press_in_one_packet(0, -200);
    m.button(false);
    m.expect_after(from, "user      view Today opened");
    a_quick_turn_of_the_wheel_goes_all_the_way(m);
}

fn a_quick_turn_of_the_wheel_goes_all_the_way(m: &mut Machine) {
    m.type_line("/help");
    thread::sleep(Duration::from_millis(900));
    let shot = |m: &mut Machine| {
        let path = m.dir.join("wheel.ppm");
        m.qmp("screendump", fos_json::json!({"filename": path.to_str()}));
        fs::read(path).unwrap()
    };
    let before = shot(m);
    let notch = |down: bool| fos_json::json!({"type": "btn", "data": {"button": "wheel-down", "down": down}});
    let turn: Vec<_> = (0..15).flat_map(|_| [notch(true), notch(false)]).collect();
    let in_one_report = fos_json::json!({"events": turn});
    m.qmp("input-send-event", in_one_report);
    thread::sleep(Duration::from_millis(900));
    let after = shot(m);
    let moved = before.iter().zip(&after).filter(|(a, b)| a.abs_diff(**b) > 40).count();
    assert!(moved > 50_000, "only {moved} colours changed");
}

fn a_sharp_screen_is_drawn_sharp(m: &mut Machine) {
    m.has_a_sharp_screen = true;
    m.shares_its_memory_with_us = true;
    boot_online(m);
    skip_the_tour(m);
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(900));
    let picture = m.picture.lock().unwrap().unwrap();
    assert_eq!((picture.width, picture.height), (2560, 1600));
    m.screenshot("7-sharp");
    let colours_as_they_are_after_a_short_header = "sharp.ppm";
    let path = m.dir.join(colours_as_they_are_after_a_short_header);
    m.qmp("screendump", fos_json::json!({"filename": path.to_str()}));
    let shot = fs::read(path).unwrap();
    let colours = &shot[shot.len() - 3 * 2560 * 1600..];
    let at = |x: usize, y: usize| &colours[3 * (2560 * y + x)..][..3];
    // WHY: if it was drawn for one pixel and then doubled, every block of two by two would be of one colour.
    let blocks = (0..800).flat_map(|y| (0..1280).map(move |x| (2 * x, 2 * y)));
    let mixed = blocks.filter(|&(x, y)| at(x, y) != at(x + 1, y)).count();
    assert!(mixed > 5000, "only {mixed} blocks are sharp");
    let twice_as_far_as_on_a_plain_screen = |m: &mut Machine, x: i32, y: i32| m.move_mouse(2 * x, 2 * y);
    twice_as_far_as_on_a_plain_screen(m, 193, 350);
    m.click();
    thread::sleep(Duration::from_millis(900));
    twice_as_far_as_on_a_plain_screen(m, -463, -206);
    m.click();
    thread::sleep(Duration::from_millis(900));
    twice_as_far_as_on_a_plain_screen(m, -226, -390);
    let from = m.said_since_the_last_start.len();
    m.click();
    m.expect_after(from, "user      view Today opened");
}

// WHY: the page brings up a phone's keyboard for a tap in these places, and nowhere else.
fn knows_where_its_texts_are(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    let texts = |m: &Machine| m.picture.lock().unwrap().unwrap().places_to_type_in(m.memory.as_ref().unwrap());
    let inside = |all: &[vm::XYWidthHeight], x, y| all.iter().any(|t| (t[0]..t[0] + t[2]).contains(&x) && (t[1]..t[1] + t[3]).contains(&y));
    m.type_line("plan my day");
    m.expect("view Today opened");
    thread::sleep(Duration::from_millis(900));
    let closed = texts(m);
    assert!(inside(&closed, 640, 750), "the prompt: {closed:?}");
    assert!(!inside(&closed, 833, 750), "the button at its end: {closed:?}");
    assert!(!inside(&closed, 640, 20), "the status line: {closed:?}");
    m.type_text(&"many words ".repeat(12));
    thread::sleep(Duration::from_millis(900));
    let long = texts(m);
    assert!(long != closed && inside(&long, 640, 750), "a long prompt takes more room: {long:?}");
}

const LONGEST_MESSAGE_OF_A_MACHINE: usize = 64 << 20;

fn bytes_of(m: Message) -> Vec<u8> {
    match m {
        Message::Text(t) => t.into_bytes(),
        Message::Bytes(b) => b,
        Message::Ping | Message::Pong | Message::Close => vec![],
    }
}

struct PageOverASocket {
    tab: fos_web::Tab<Image>,
    socket: Socket<std::net::TcpStream>,
    parts: Vec<u8>,
    began: Instant,
}

impl PageOverASocket {
    fn new(port: u16, path: &str) -> Self {
        let s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let socket = Socket::connect(s, "127.0.0.1", path, LONGEST_MESSAGE_OF_A_MACHINE).unwrap();
        socket.pipe.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
        let mut e = Self { tab: fos_web::Tab::of_a_machine_on_another_computer("elsewhere".into(), None, fos_sim::spaces()), socket, parts: vec![], began: Instant::now() };
        e.tab.event(0, fos_web::Event::PageSize(800, 600), b"").unwrap();
        e
    }
    fn comes_to(&mut self, what: &str, done: impl Fn(&fos_harness::State) -> bool) -> bool {
        while !self.tab.state_as_far_as_it_knows().is_some_and(&done) {
            let up = self.began.elapsed().as_millis() as u64;
            assert!(self.began.elapsed() < vm::STUCK, "never got to: {what}");
            self.tab.step(1_800_000_000_000 + up, up).unwrap();
            for note in self.tab.notes_for_other_tabs() {
                if self.socket.send(&Message::Text(fos_json::to_string(&note))).is_err() {
                    return false;
                }
            }
            match self.socket.read() {
                Ok(m) => {
                    self.parts.extend(bytes_of(m));
                    if self.parts.ends_with(b"\n") {
                        self.tab.event(0, fos_web::Event::NoteOfAnotherTab, &std::mem::take(&mut self.parts)).unwrap();
                    }
                }
                Err(Nothing::Yet) => {}
                Err(Nothing::Ever) => return false,
            }
        }
        true
    }
    fn is_told(&mut self, n: u64, seen: u64) -> (u64, String) {
        let note = fos_json::json!({"ask": {"tab": "looks", "n": n, "seen": seen, "question": {"things": {"under": "f/", "known": null, "most": 99}}}});
        self.socket.send(&Message::Text(fos_json::to_string(&note))).unwrap();
        self.socket.pipe.set_read_timeout(Some(vm::STUCK)).unwrap();
        let mut all = vec![];
        while !all.ends_with(b"\n") {
            all.extend(bytes_of(self.socket.read().unwrap()));
        }
        let told = fos_json::from_slice::<fos_json::Value>(&all).unwrap();
        assert_eq!(told["told"]["n"], n, "{told:?}");
        (told["told"]["looked"]["upto"].as_u64().unwrap(), told.to_string())
    }
    fn type_line(&mut self, text: &str) {
        for k in text.chars().map(String::from).chain(["Enter".into()]) {
            self.tab.event(0, fos_web::Event::KeyOrEdit(k), b"").unwrap();
        }
    }
}

fn a_browser_elsewhere_has_the_same_machine(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    m.type_line("/get http://10.0.2.100/large");
    m.expect("wrote 10.0.2.100/large (60000 B)");
    // WHY: one of these is more than fits in one piece on the way, and all together are more than the way to the relay holds at
    // once, which is about 200 KB on Linux.
    for n in 1..9 {
        m.type_line(&format!("/get http://10.0.2.100/large more{n}"));
        m.expect(&format!("wrote more{n} (60000 B)"));
    }
    let page = Page { html: Packed::new("the page".into()).unwrap(), database: Packed::new("the page of the database".into()).unwrap(), version: "1".into(), ..Page::default() };
    let address = viewer::start(m, page, Some(0)).unwrap();
    let (port, key) = address.strip_prefix("http://localhost:").unwrap().split_once('/').unwrap();
    let (port, path) = (port.parse().unwrap(), format!("/{key}link?v=1"));
    let get = |path: &str| fetch(&Request::get(&format!("http://127.0.0.1:{port}{path}")), vm::STUCK).ok().filter(|r| r.status == 200).map(|r| String::from_utf8(r.body).unwrap());
    assert_eq!(get(&format!("/{key}")).unwrap(), "the page");
    assert_eq!(get(&format!("/{key}db")).unwrap(), "the page of the database");
    assert!(["/", "/db", "/link?v=1"].iter().all(|path| get(path).is_none()), "it's open to everyone");

    let mut still_connected_under_the_same_name = PageOverASocket::new(port, &path);
    assert!(still_connected_under_the_same_name.comes_to("everything", |s| s.files.contains_key("10.0.2.100/large")));
    const ALSO_WHEN_THE_RELAY_IS_SLOW: usize = 10;
    for _ in 0..ALSO_WHEN_THE_RELAY_IS_SLOW {
        assert!(PageOverASocket::new(port, &path).comes_to("everything, each time", |s| s.files.contains_key("more8")));
    }
    let mut e = PageOverASocket::new(port, &path);
    assert!(e.comes_to("everything", |s| s.files.contains_key("more8")));
    e.type_line("/write there x");
    assert!(e.comes_to("what it wrote", |s| s.files.contains_key("there")));
    m.expect("user      wrote there");
    m.type_line("/write here y");
    assert!(e.comes_to("what was written at the machine", |s| s.files.contains_key("here")));
    e.type_line("plan my day");
    assert!(e.comes_to("a view on its own screen", |s| s.open_on(1) == Some("Today") && s.open_on(0).is_none()));

    let mut looks = PageOverASocket::new(port, &path);
    let files = looks.is_told(1, 0);
    assert!(files.1.contains("f/here") && !files.1.contains("f/later"), "{files:?}");
    m.type_line("/write later z");
    assert!(looks.is_told(2, files.0).1.contains("f/later"));

    // WHY: the kernel hands over the cryptography that looks at keys. Without it the broken one, which comes first, would count.
    let hex = "3059301306072a8648ce3d020106082a8648ce3d03010703420004d642b9ef465e613679c5d930cbc04a4457c480a6eab52a9b32fe1dd0d73151b8976d9ac9b38a17e71516f948c513b654dc838dec30561756b5c7aa05868534a9";
    let key: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..][..2], 16).unwrap()).collect();
    let mut broken = key.clone();
    broken[40] ^= 1;
    for (n, name, key) in [(900, "broken", broken), (901, "whole", key)] {
        let passkey = fos_json::json!({"id": name, "key": fos_app::base64(&key), "site": "localhost", "name": name});
        let note = fos_json::json!({"do": {"tab": "elsewhere", "n": n, "wanted": {"user": {"do": "passkey.add", "passkey": passkey}}}});
        e.socket.send(&Message::Text(fos_json::to_string(&note))).unwrap();
    }
    assert!(e.comes_to("a passkey", |s| !s.permits.passkeys.is_empty()));
    let names: Vec<_> = e.tab.state_as_far_as_it_knows().unwrap().permits.passkeys.iter().map(|p| &p.name).collect();
    assert_eq!(names, ["whole"]);

    let mut old = PageOverASocket::new(port, &path.replace("v=1", "v=0"));
    old.socket.pipe.set_read_timeout(Some(vm::STUCK)).unwrap();
    assert_eq!(bytes_of(old.socket.read().unwrap()), b"old");
    assert!(old.socket.read().is_err(), "a page from another version only hears that it is");

    let from = m.said_since_the_last_start.len();
    m.type_line("/reboot");
    assert!(!e.comes_to("the end", |_| false), "the connection ends with the machine");
    m.expect_after(from, "READY");
    let mut e = PageOverASocket::new(port, &path);
    assert!(e.comes_to("everything again", |s| ["here", "there"].iter().all(|f| s.files.contains_key(*f))));
    // WHY: until here, because a page can come back on a new connection before its old one has ended.
    drop(still_connected_under_the_same_name);
}

fn someone_approves_in_a_browser(m: &mut Machine) {
    m.shares_its_memory_with_us = true;
    boot_online(m);
    let address = viewer::start(m, PAGE_FOR_APPROVALS.get().unwrap().clone(), Some(0)).unwrap();
    let only_the_finger_is_not_real = include_bytes!("approvals.mjs");
    let out = Command::new("node").args(["--input-type=module", "-", &address]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut out = out.expect("node");
    out.stdin.take().unwrap().write_all(only_the_finger_is_not_real).unwrap();
    let out = out.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    m.expect("passkey Phone added");
    m.expect("the person approved a request");
    m.expect("passkey Tablet added");
    assert!(!m.said_since_the_last_start.iter().any(|l| l.contains("passkey Laptop added")), "a touch counted for a question that was gone");
}

fn keys_and_a_drag_edit_text(m: &mut Machine) {
    boot_online(m);
    skip_the_tour(m);
    let the_prompt_holds = |m: &mut Machine, name: &str| {
        let from = m.said_since_the_last_start.len();
        m.keys(&["home"]);
        m.type_text("/write ");
        m.keys(&["end"]);
        m.type_line(" x");
        m.expect_after(from, &format!("wrote {name} "));
    };
    m.type_text("one two");
    m.keys(&["ctrl", "left"]);
    m.keys(&["ctrl", "backspace"]);
    m.keys(&["end"]);
    m.type_text("six");
    the_prompt_holds(m, "twosix");

    m.type_text("ab");
    m.keys(&["shift", "left"]);
    m.keys(&["ctrl", "x"]);
    m.keys(&["home"]);
    m.keys(&["ctrl", "v"]);
    m.keys(&["ctrl", "a"]);
    m.keys(&["ctrl", "c"]);
    m.keys(&["right"]);
    m.keys(&["ctrl", "v"]);
    m.keys(&["left"]);
    m.keys(&["delete"]);
    the_prompt_holds(m, "bab");

    m.type_text("c d");
    m.keys(&["home"]);
    m.keys(&["ctrl", "delete"]);
    m.keys(&["delete"]);
    m.keys(&["shift", "end"]);
    m.type_text("ef");
    m.keys(&["shift", "home"]);
    m.keys(&["ctrl", "right"]);
    the_prompt_holds(m, "ef");

    let a_new_line_that_sends_nothing = ["shift", "ret"];
    let from = m.said_since_the_last_start.len();
    m.type_text("/write lines a");
    m.keys(&a_new_line_that_sends_nothing);
    m.type_text("b");
    m.keys(&["ret"]);
    m.expect_after(from, "wrote lines (3 B)");

    let (away_from_the_prompt, back_to_what_was_typed) = (["tab"], ["ctrl", "k"]);
    let from = m.said_since_the_last_start.len();
    m.type_text("/write back x");
    m.keys(&away_from_the_prompt);
    m.keys(&back_to_what_was_typed);
    m.keys(&["ret"]);
    m.expect_after(from, "wrote back ");

    m.type_text("gone");
    drag_over_the_whole_prompt(m);
    let without_the_button = (300, 0);
    m.move_mouse(without_the_button.0, without_the_button.1);
    m.type_text("kept");
    the_prompt_holds(m, "kept");
}

fn drag_over_the_whole_prompt(m: &mut Machine) {
    m.move_mouse(100, 350);
    m.button(true);
    m.move_mouse(-400, 0);
    m.button(false);
}

// WHY: the processor stands still for a while when the computer is busy, and if input got lost then, other cases would fail by bad luck.
fn input_waits_for_the_processor(m: &mut Machine) {
    boot(m);
    skip_the_tour(m);
    m.while_its_processor_stands_still(|m| m.type_line("/write typed while nobody was there to take it"));
    m.expect("wrote typed ");
    m.type_text("gone");
    m.while_its_processor_stands_still(drag_over_the_whole_prompt);
    m.type_text("/write dragged");
    m.type_line(" x");
    let without_the_text_that_the_drag_selected = "wrote dragged ";
    m.expect(without_the_text_that_the_drag_selected);
}

fn kernel_panic_recovers(m: &mut Machine) {
    boot_online(m);
    m.type_line("/write keep this");
    m.expect("wrote keep");
    let saved = m.last_event_it_saved();
    let from = m.said_since_the_last_start.len();
    let hardware_fault_that_the_kernel_can_not_handle = "inject-nmi";
    m.qmp(hardware_fault_that_the_kernel_can_not_handle, fos_json::json!({}));
    m.expect_after(from, "PANIC: processor exception 2");
    let open = m.expect_after(from, "OPEN events=");
    assert!(open.contains(&format!("events={} ", saved + 1)), "{open}");
    m.expect_after(from, "READY");
}

// WHY: every interrupt in this kernel spoils all registers, so one that isn't given back can't go unnoticed.
fn kernel_with_tests_inside() -> PathBuf {
    vm::root().join(format!("run/e2e/kernel-registers-{}.efi", std::process::id()))
}

fn interrupts_leave_the_registers(m: &mut Machine) {
    m.install_for_the_next_start(&kernel_with_tests_inside());
    m.start();
    m.expect("REGISTERS kept through");
    m.expect("READY");
}

// WHY: before it's ready, this kernel starts the programs of `space/hostile.frde`, which do what they can't.
fn nothing_leaves_its_space(m: &mut Machine) {
    m.install_for_the_next_start(&kernel_with_tests_inside());
    m.start();
    m.expect("SPACES held");
    m.expect("SPACES work");
    m.expect("SPACES share the memory");
    m.expect("READY");
}

fn failed_flush_recovers(m: &mut Machine) {
    m.fails_the_first_flush_after_power_on = true;
    m.start();
    m.expect("PANIC: the disk failed during setup");
    m.expect("READY");
    // WHY: the power goes off while nothing is being written, or repairing that takes the one error that the next start is to meet.
    m.expect("network up");
    m.type_line("/write keep this");
    m.expect("wrote keep");
    m.kill();
    m.start();
    let while_it_opens_a_disk_with_something_on_it = "trying again";
    m.expect(while_it_opens_a_disk_with_something_on_it);
    let open = m.expect("OPEN events=");
    // WHY: the failed flush was for the boot record, which had in fact reached the disk, and the retry must keep it.
    let all_that_happened = ["the first boot", "the tour", "the memory", "the disk", "the screen", "the network", "the file", "the second boot", "the third boot"].len();
    assert!(open.contains("boots=3") && open.contains(&format!("events={all_that_happened} ")), "{open}");
}
