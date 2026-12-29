//! The border with the page's worker, `page/worker.js`. JavaScript writes into
//! `INBOX` and calls us, and we call the functions it gave us.
//!
//! A panic stops the machine. The worker then starts it again from its disk.
#![warn(clippy::undocumented_unsafe_blocks)]
use crate::{Event, Machine, Tab};
use fos_harness::Fatal;
use fos_shell::{Outside, Read, Role};
use fos_log::{BlockDevice, IoError, OpenError, Sparse, BLOCK};
use std::cell::RefCell;

const MEMORY_DISK: usize = 16 << 20;

#[link(wasm_import_module = "page")]
extern "C" {
    fn log(text: *const u8, len: usize);
    /// These answer 1 if it worked.
    fn disk_read(at: f64, to: *mut u8, len: usize) -> i32;
    fn disk_write(at: f64, from: *const u8, len: usize) -> i32;
    fn disk_flush() -> i32;
    /// Carry out a request, described in JSON.
    fn request(json: *const u8, len: usize);
    /// Show part of the picture: its pixels, size, and the part.
    fn show(pixels: *const u32, w: i32, h: i32, x: i32, y: i32, part_w: i32, part_h: i32);
    /// Where the texts are that can be typed in, where the caret is, and whether the page is at its top and
    /// at its end, in JSON. A place is [x, y, w, h].
    fn texts(json: *const u8, len: usize);
    /// Where the maps are, in JSON.
    fn maps(json: *const u8, len: usize);
    /// The screen in words, for someone who can't see it, in JSON.
    fn words(json: *const u8, len: usize);
    /// How many steps back there are.
    fn depth(n: i32);
    /// Text for the clipboard.
    fn copied(text: *const u8, len: usize);
    /// Open an address in a new tab.
    fn open(url: *const u8, len: usize);
    /// Connect the visitor's Google account, once they've read what that means.
    fn connect();
    /// Erase the disk, if the person is sure.
    fn start_over();
    fn power(reboot: i32);
    /// Tell the other tabs, in JSON.
    fn tell(json: *const u8, len: usize);
    /// Send `Event::Gone` when this tab is closed.
    fn watch(tab: *const u8, len: usize);
    /// Let go of the disk, for this tab.
    fn give(tab: *const u8, len: usize);
    /// Which screen this tab has now.
    fn screen(n: f64);
    /// Say this over the picture, or show the picture again when it's empty.
    fn trouble(text: *const u8, len: usize);
    /// Connect to the other computer again.
    fn reconnect();
}

/// The page's own file, with its size in blocks.
struct File(u64);

impl BlockDevice for File {
    fn blocks(&self) -> u64 {
        self.0
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        // SAFETY: JavaScript writes exactly `len` bytes, into a slice that we hold.
        done(unsafe { disk_read((block * BLOCK as u64) as f64, buf.as_mut_ptr(), buf.len()) })
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        // SAFETY: JavaScript only reads `len` bytes, from a slice that we hold.
        done(unsafe { disk_write((block * BLOCK as u64) as f64, buf.as_ptr(), buf.len()) })
    }
    fn flush(&mut self) -> Result<(), IoError> {
        // SAFETY: it takes nothing and gives a number.
        done(unsafe { disk_flush() })
    }
}

enum Disk {
    File(Box<Sparse<File>>),
    /// From before there was a map of what was written.
    Old(File),
    Memory(Vec<u8>),
}

fn done(ok: i32) -> Result<(), IoError> {
    if ok == 1 { Ok(()) } else { Err(IoError) }
}

impl BlockDevice for Disk {
    fn blocks(&self) -> u64 {
        match self {
            Disk::File(f) => f.blocks(),
            Disk::Old(f) => f.blocks(),
            Disk::Memory(m) => (m.len() / BLOCK) as u64,
        }
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        let at = block as usize * BLOCK;
        match self {
            Disk::File(f) => f.read(block, buf),
            Disk::Old(f) => f.read(block, buf),
            Disk::Memory(m) => {
                buf.copy_from_slice(m.get(at..at + buf.len()).ok_or(IoError)?);
                Ok(())
            }
        }
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        let at = block as usize * BLOCK;
        match self {
            Disk::File(f) => f.write(block, buf),
            Disk::Old(f) => f.write(block, buf),
            Disk::Memory(m) => {
                m.get_mut(at..at + buf.len()).ok_or(IoError)?.copy_from_slice(buf);
                Ok(())
            }
        }
    }
    fn flush(&mut self) -> Result<(), IoError> {
        match self {
            Disk::File(f) => f.flush(),
            Disk::Old(f) => f.flush(),
            Disk::Memory(_) => Ok(()),
        }
    }
}

thread_local! {
    static INBOX: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static TAB: RefCell<Option<Tab<Disk>>> = const { RefCell::new(None) };
    /// What the page last heard about its screen, and what is wrong.
    static SAID: RefCell<(Option<u64>, Option<&'static str>)> = const { RefCell::new((None, None)) };
    /// The picture as a browser wants it: red first, and opaque.
    static PIXELS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn say(text: &str) {
    // SAFETY: JavaScript only reads the text during the call.
    unsafe { log(text.as_ptr(), text.len()) }
}

/// Do something with this tab, and then tell the page and the other tabs what came of it.
fn tab<T>(f: impl FnOnce(&mut Tab<Disk>) -> Result<T, Fatal>) -> T {
    TAB.with_borrow_mut(|t| {
        let t = t.as_mut().expect("the tab is on");
        // We no longer know what is on the disk. Starting again finds out.
        let out = f(t).unwrap_or_else(|e| panic!("{e:?}"));
        for name in t.joined() {
            // SAFETY: JavaScript only reads the text during the call.
            unsafe { watch(name.as_ptr(), name.len()) }
        }
        for note in t.notes() {
            let json = fos_json::to_string(&note);
            // SAFETY: JavaScript only reads the text during the call.
            unsafe { tell(json.as_ptr(), json.len()) }
        }
        let now = t.screen();
        SAID.with_borrow_mut(|(said, _)| {
            if let (Some(n), true) = (now, *said != now) {
                *said = now;
                // SAFETY: it only takes a number.
                unsafe { screen(n as f64) }
            }
        });
        out
    })
}

/// Make room for `len` bytes from JavaScript, and say where.
#[no_mangle]
extern "C" fn inbox(len: usize) -> *mut u8 {
    INBOX.with_borrow_mut(|i| {
        i.resize(len, 0);
        i.as_mut_ptr()
    })
}

/// Turn on, without the machine. The inbox has the name of this tab, and
/// `screen` is the one it had before, or less than 0. `linked` is 1 if the machine
/// is on another computer.
#[no_mangle]
extern "C" fn start(name: usize, screen: f64, linked: i32) {
    std::panic::set_hook(Box::new(|p| say(&format!("PANIC: {p}"))));
    let name = INBOX.with_borrow(|i| String::from_utf8_lossy(&i[..name]).into_owned());
    let screen = (screen >= 0.0).then_some(screen as u64);
    TAB.set(Some(if linked == 1 { Tab::linked(name, screen) } else { Tab::new(name, screen) }));
}

/// The machine is for this tab now, so start it. Without a disk (`bytes` is 0),
/// it runs from memory. `new` is 1 if the disk was never used, and `old` if
/// it's from before `Sparse`.
#[no_mangle]
extern "C" fn take(now: f64, salt: u32, bytes: f64, new: i32, old: i32) {
    let blocks = bytes as u64 / BLOCK as u64;
    let mut notice = "This browser doesn't let the page keep a disk, or an older version of it is open in another tab. Nothing will be saved.";
    let mut opened = None;
    if blocks > 0 {
        let file = File(blocks);
        let disk = if old == 1 {
            Ok(Disk::Old(file))
        } else {
            Sparse::open(file, new == 1).map(|s| Disk::File(Box::new(s))).map_err(|(e, _)| Fatal::Open(e))
        };
        match disk.and_then(|d| Machine::open(d, now as u64, salt as u64, true)) {
            Ok(m) => opened = Some(m),
            // It may work the next time, so let the worker start us again.
            Err(e @ (Fatal::Disk | Fatal::Open(OpenError::Io))) => panic!("{e:?}"),
            Err(e) => {
                say(&format!("REFUSED {e:?}"));
                notice = match e {
                    Fatal::Open(OpenError::Old) => "Your disk is from an older version, so I left it alone. Nothing will be saved. To get a new one, type \"about\" and choose \"Start over\".",
                    _ => "The disk can't be read, so I left it alone. Nothing will be saved. To get a new one, type \"about\" and choose \"Start over\".",
                };
            }
        }
    }
    let saved = opened.is_some();
    let m = opened.unwrap_or_else(|| {
        let disk = Disk::Memory(vec![0; MEMORY_DISK]);
        Machine::open(disk, now as u64, salt as u64, false).expect("memory disk")
    });
    say(&format!("OPEN events={} boots={}", m.state().events, m.state().boots));
    tab(|t| {
        t.take(now as u64, m)?;
        if let (Some(m), false) = (t.machine(), saved) {
            m.notify(notice.into());
        }
        Ok(())
    });
}

/// Something happened. The inbox has `json` bytes that say what, and then a body.
#[no_mangle]
extern "C" fn event(now: f64, json: usize) {
    INBOX.with_borrow(|inbox| {
        let (what, body) = inbox.split_at(json);
        match fos_json::from_slice::<Event>(what) {
            Ok(e) => tab(|t| t.event(now as u64, e, body)),
            Err(e) => say(&format!("an event that isn't one: {e}")),
        }
    })
}

#[no_mangle]
extern "C" fn step(now: f64, up: f64) {
    let out = tab(|t| t.step(now as u64, up as u64));
    for (id, r) in out.requests {
        let body = String::from_utf8_lossy(&r.body);
        let json = fos_json::json!({"id": id, "method": r.method, "url": r.url, "headers": r.headers, "body": body, "onlyHere": r.only_here}).to_string();
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { request(json.as_ptr(), json.len()) }
    }
    if let Some(texts) = out.texts {
        let four = |r: &fos_ui::Rect| [r.x, r.y, r.w, r.h];
        let json = fos_json::json!({"at": texts.iter().map(four).collect::<Vec<_>>(), "caret": four(&out.caret), "ends": out.ends}).to_string();
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { self::texts(json.as_ptr(), json.len()) }
    }
    if let Some(maps) = out.maps {
        let json = fos_json::json!(maps.iter().map(|r| [r.x, r.y, r.w, r.h]).collect::<Vec<_>>()).to_string();
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { self::maps(json.as_ptr(), json.len()) }
    }
    if let Some(words) = out.words {
        let one = |w: &Read| {
            let role = match w.role {
                Role::Heading => "heading",
                Role::Text => "text",
                Role::Button => "button",
                Role::Input => "input",
                Role::Prompt => "prompt",
                Role::Picture => "picture",
                Role::Timeline(_) => "timeline",
                Role::News => "news",
                Role::Said => "said",
                Role::Saying => "saying",
                Role::Page => "page",
            };
            fos_json::json!([role, w.text, [w.rect.x, w.rect.y, w.rect.w, w.rect.h], w.here, w.value, w.key, if let Role::Timeline(part) = w.role { Some(part) } else { None }])
        };
        let json = fos_json::json!(words.iter().map(one).collect::<Vec<_>>()).to_string();
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { self::words(json.as_ptr(), json.len()) }
    }
    if let Some(n) = out.depth {
        // SAFETY: it takes a number.
        unsafe { depth(n as i32) }
    }
    if let Some(text) = out.copied {
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { copied(text.as_ptr(), text.len()) }
    }
    match out.outside {
        // SAFETY: JavaScript only reads the text during the call.
        Some(Outside::Open(url)) => unsafe { open(url.as_ptr(), url.len()) },
        // SAFETY: it takes nothing.
        Some(Outside::Connect) => unsafe { connect() },
        // SAFETY: it takes nothing.
        Some(Outside::StartOver) => unsafe { start_over() },
        None => {}
    }
    for r in out.drawn {
        TAB.with_borrow(|t| {
            let (frame, w) = t.as_ref().expect("the tab is on").frame();
            PIXELS.with_borrow_mut(|p| {
                p.resize(frame.len(), 0);
                for y in r.y..r.y + r.h {
                    let row = (y * w + r.x) as usize..(y * w + r.x + r.w) as usize;
                    for (to, from) in p[row.clone()].iter_mut().zip(&frame[row]) {
                        *to = from.swap_bytes() >> 8 | 0xff00_0000;
                    }
                }
                // SAFETY: JavaScript only reads the picture during the call, and it has this size.
                unsafe { show(p.as_ptr(), w, frame.len() as i32 / w, r.x, r.y, r.w, r.h) }
            })
        });
    }
    if let Some(reboot) = out.power {
        // SAFETY: it only takes a number.
        unsafe { power(reboot as i32) }
    }
    if SAID.with_borrow_mut(|(_, said)| std::mem::replace(said, out.trouble) != out.trouble) {
        let text = out.trouble.unwrap_or_default();
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { trouble(text.as_ptr(), text.len()) }
    }
    if out.reconnect {
        // SAFETY: it takes nothing.
        unsafe { reconnect() }
    }
    if let Some(name) = out.give {
        tab(|t| {
            t.give();
            Ok(())
        });
        // SAFETY: JavaScript only reads the text during the call.
        unsafe { give(name.as_ptr(), name.len()) }
    }
}
