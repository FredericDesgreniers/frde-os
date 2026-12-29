//! The kernel: hardware on one side, the harness on the other.
//!
//! One loop feeds input, timers and results into the harness and carries out
//! the effects it asks for. If anything goes badly wrong the machine restarts,
//! because the event log makes that a safe way to recover.
//!
//! Owns: boot, memory, interrupts, drivers, and the order of the main loop.
//! Never: decides what a command, an effect or its result means, or lays out the screen.
//! Instead: rules go in `harness`, requests in `effects`, protocols in `net`, pages in `shell`.
//! Distrusts: what is on the disk, and what the network card and the wire to other screens receive.
#![no_std]
#![no_main]
#![warn(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

#[global_allocator]
static HEAP: heap::Heap = heap::Heap::new();

mod asm;
// These are older than the rule that unsafe code explains itself. Once one does,
// its `expect` fails and has to go. Don't add to them.
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod cpu;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod disk;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod display;
mod efi;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod heap;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod nic;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod ps2;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod serial;
#[expect(clippy::undocumented_unsafe_blocks, reason = "older than the rule")]
mod virtio;
mod wire;

use alloc::{format, string::ToString, vec};
use core::{panic::PanicInfo, sync::atomic::{AtomicBool, Ordering::Relaxed}};
use disk::Disk;
use display::Display;
use efi::Boot;
use fos_harness::{Actor, EffectKind, EffectResult, Fatal, Outcome, Runtime};
use fos_link::Door;
use fos_log::OpenError;
use fos_shell::{Intent, Shell, Status};
use fos_ui::{Fonts, TileId};
use ps2::Input;
use nic::Network;
use wire::Wire;

/// The list that `./os run --edition` names, or else `extensions/computer.rs`.
const EXTENSIONS: &[fos_harness::Extension] = include!(env!("FRDE_OS_EDITION"));
const MEMORY_DISK: usize = 32 << 20;
/// Pixels scrolled per notch of the wheel.
const WHEEL: i32 = 40;
const FRAME_MS: u64 = 16;

#[no_mangle]
extern "efiapi" fn efi_main(handle: usize, table: usize) -> usize {
    serial::start();
    log!("frde_os {}", env!("CARGO_PKG_VERSION"));
    // SAFETY: the firmware calls this once, with its own handle and table.
    unsafe {
        let boot = efi::take_over(handle, table);
        cpu::start(boot, main)
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    static AGAIN: AtomicBool = AtomicBool::new(false);
    // SAFETY: it only turns interrupts off, and we never return to code that needs them.
    unsafe { core::arch::asm!("cli") };
    if !AGAIN.swap(true, Relaxed) {
        match info.location() {
            Some(l) => log!("PANIC: {} ({}:{})", info.message(), l.file(), l.line()),
            None => log!("PANIC: {}", info.message()),
        }
        log!("restarting");
        // Slow a crash loop down enough to read.
        for _ in 0..2_000_000 {
            // SAFETY: nothing listens to this port. Writing to it only takes time.
            unsafe { cpu::outb(0x80, 0) };
        }
    }
    cpu::power(None, false)
}

fn open(now: u64) -> (Runtime<Disk>, bool, Option<alloc::string::String>) {
    let mut notice = None;
    if let Some(mut dev) = disk::find() {
        // A disk can fail for a moment, so try again before giving up on it.
        for attempt in 0..3 {
            match Runtime::open(dev, now, EXTENSIONS) {
                Ok((rt, r)) => {
                    log!(
                        "OPEN events={} boots={} replayed={} repaired={} torn={}",
                        rt.state().events, rt.state().boots, r.replayed, r.log.repaired, r.log.torn_tail
                    );
                    return (rt, true, None);
                }
                Err((Fatal::Open(OpenError::Blank), Some(d))) => {
                    log!("disk: blank, setting it up");
                    match Runtime::format(d, cpu::cycles() | 1) {
                        Ok(d) => dev = d,
                        Err(_) => panic!("the disk failed during setup"),
                    }
                }
                Err((e @ (Fatal::Open(OpenError::Io) | Fatal::Disk), Some(d))) if attempt < 2 => {
                    log!("disk: {e:?}, trying again");
                    dev = d;
                }
                Err((e, _)) => {
                    // Never write to a disk we don't understand.
                    log!("REFUSED {e:?}");
                    notice = Some(match e {
                        Fatal::Open(OpenError::Foreign) => {
                            "The disk belongs to another system, so I left it alone. Nothing will be saved.".to_string()
                        }
                        Fatal::Open(OpenError::Old) => {
                            "The disk is from an older version. `./os run` on your computer converts it. Nothing will be saved.".to_string()
                        }
                        e => format!("The disk's data is damaged, so I left it alone. Nothing will be saved. ({e:?})"),
                    });
                    break;
                }
            }
        }
    } else {
        log!("disk: none found");
    }
    log!("running from memory");
    let disk = Runtime::format(Disk::Memory(vec![0; MEMORY_DISK]), 1).expect("memory disk");
    match Runtime::open(disk, now, EXTENSIONS) {
        Ok((rt, _)) => (rt, false, notice),
        Err((e, _)) => panic!("memory disk: {e:?}"),
    }
}

extern "efiapi" fn main(boot: &'static Boot) -> ! {
    let clock = || boot.time + cpu::uptime();
    log!("memory: {} MiB free", boot.heap.len >> 20);
    let (mut rt, durable, notice) = open(clock());
    let mut network = Network::start();
    // Whoever runs this computer can show it elsewhere. The first screen is our own.
    let mut wire = Wire::find().map(|w| (w, Door::new(0, durable)));
    let mut input = ps2::Decoder::start();
    let mut fonts = Fonts::new();
    while fonts.warm(boot.screen.map_or(1, |s| s.scale())) {}
    let mut shell = Shell::new(rt.state());
    if let Some(n) = notice {
        shell.notify(n);
    }
    let mut display = boot.screen.map(Display::new);
    let mut mouse: Option<(i32, i32)> = None;
    let in_units = |(x, y): (i32, i32)| boot.screen.map_or((x, y), |s| (x / s.scale(), y / s.scale()));
    let mut glided = cpu::uptime();
    let mut logged = rt.state().events;
    let mut seen = (logged, 0);
    let (mut drawn_second, mut drawn_status) = (0, Status::default());
    let mut dirty = true;
    log!("READY");

    loop {
        cpu::alive();
        let now = clock();

        while let Some(i) = input.next() {
            // The pointer is a layer of its own, so moving it changes nothing else. And the shell itself sees what a wheel moves.
            dirty |= !matches!(i, Input::Move { held: false, .. } | Input::Wheel(_));
            let intent = match i {
                Input::Key(k) => shell.key(k, rt.state()),
                Input::Move { dx, dy, held } => {
                    let (w, h) = boot.screen.map_or((1, 1), |s| (s.width, s.height));
                    let (x, y) = mouse.unwrap_or((w / 2, h / 2));
                    let (x, y) = ((x + dx).clamp(0, w - 1), (y + dy).clamp(0, h - 1));
                    mouse = Some((x, y));
                    let (x, y) = in_units((x, y));
                    if held {
                        shell.drag(x, y);
                    } else {
                        shell.hover(Some((x, y)));
                    }
                    None
                }
                Input::Wheel(notches) => {
                    // Without a pointer, it's for the page.
                    let (x, y) = mouse.map_or((-1, -1), in_units);
                    shell.wheel(x, y, 0, notches * WHEEL);
                    None
                }
                Input::Down => mouse.map(in_units).and_then(|(x, y)| shell.down(x, y, rt.state())),
                Input::Up => mouse.map(in_units).and_then(|(x, y)| shell.up(x, y, rt.state())),
            };
            let outcome = match intent {
                Some(Intent::User(c)) => must(rt.submit(now, Actor::User, c)),
                Some(Intent::View { name, action }) => must(rt.submit_raw(0, now, &name, &action)),
                None => continue,
            };
            if let Outcome::Rejected(why) = outcome {
                shell.notify(why);
            }
        }

        let outcome = shell.left(rt.state()).map(|i| match i {
            Intent::User(c) => must(rt.submit(now, Actor::User, c)),
            Intent::View { name, action } => must(rt.submit_raw(0, now, &name, &action)),
        });
        if let Some(Outcome::Rejected(why)) = outcome {
            shell.notify(why);
        }

        let mut busy = false;
        if let Some(n) = &mut network {
            busy = n.poll(cpu::uptime(), now);
            must(rt.network(now, n.address()));
            for (id, result) in n.finished(cpu::uptime()) {
                must(rt.effect_done(now, id, result));
            }
            // Without an address, it could only fail.
            if let Some(v) = n.address().and_then(|_| n.versions(cpu::uptime())) {
                must(rt.versions(now, v));
            }
            n.keep(cpu::uptime(), |id| rt.state().awaited(id));
        }
        if let Some((wire, door)) = &mut wire {
            let came = if door.listens() { wire.receive() } else { vec![] };
            busy |= !came.is_empty();
            must(door.hear(&mut rt, now, &came));
        }
        for start in must(rt.pump(now)) {
            if let EffectKind::Power { reboot } = start.kind {
                log!("POWER {}", if reboot { "restart" } else { "off" });
                cpu::power(Some(boot), !reboot)
            }
            let started = network.as_mut().is_some_and(|n| n.carry_out(cpu::uptime(), &start));
            if !started {
                must(rt.effect_done(now, start.id, EffectResult::Failed("that can't be done".into())));
            }
            busy = true;
        }

        if let Some((wire, door)) = &mut wire {
            must(door.step(&mut rt, now, cpu::uptime()));
            busy |= wire.send(|most| door.send(most));
        }

        dirty |= shell.recall(&mut rt);
        let events = rt.state().events;
        if (rt.state().showed, rt.beat()) != seen {
            seen = (rt.state().showed, rt.beat());
            dirty = true;
        }
        // Tests rely on these lines being true after a power cut.
        if events != logged && rt.settled() {
            for (n, line) in rt.state().news(logged) {
                log!("EV {n} {line}");
            }
            logged = events;
        }
        // `net` only hands over whole answers.
        let status = Status { durable, saying: None, asks: false };
        let up = cpu::uptime();
        let maps = fonts.maps();
        while let Some(TileId { z, x, y }) = maps.wanted() {
            match &mut network {
                Some(n) => n.part(up, (z, x, y)),
                None => maps.put(TileId { z, x, y }, None),
            }
        }
        for ((z, x, y), data) in network.as_mut().map(Network::parts).unwrap_or_default() {
            maps.put(TileId { z, x, y }, data.as_deref());
        }
        let album = fonts.pictures();
        while let Some(from) = album.wanted() {
            match &mut network {
                Some(n) => n.picture(up, &from),
                None => album.put(&from, None),
            }
        }
        for (from, file) in network.as_mut().map(Network::pictures).unwrap_or_default() {
            album.put(&from, file.as_deref());
        }
        // While something moves, draw it at most this often.
        let mut moved = false;
        if up >= glided + FRAME_MS {
            fonts.maps().pass(up - glided);
            fonts.pictures().pass(up - glided);
            moved = shell.glide(up - glided);
            glided = up;
        }
        dirty |= fonts.maps().is_news() | fonts.pictures().is_news();
        if dirty || now / 1000 != drawn_second && !shell.scrolls_now() || status != drawn_status {
            if let Some(d) = &mut display {
                d.draw(|c| (shell.draw(rt.state(), now, status, c, &mut fonts), shell.texts()));
            }
            (dirty, drawn_second, drawn_status) = (false, now / 1000, status);
        } else if let (true, Some(d)) = (moved, &mut display) {
            d.draw(|c| (shell.draw_moved(rt.state(), c, &mut fonts), shell.texts()));
        }
        if let Some(d) = &mut display {
            d.show(mouse);
        }
        // While packets are flowing, look for more instead of sleeping.
        if !busy {
            cpu::idle();
        }
    }
}

/// A failed disk means we no longer know what is durable. Restarting finds out.
fn must<T>(r: Result<T, Fatal>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{e:?}"),
    }
}
