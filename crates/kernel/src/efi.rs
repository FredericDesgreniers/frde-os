//! The little of UEFI we need: find the screen, clock and memory, then take
//! over the machine. Firmware is only called again to restart or power off.
use core::{ffi::c_void, ptr};

type Status = usize;
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const GOP: Guid = Guid(0x9042a9de, 0x23dc, 0x4a38, [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a]);
const LOADED_IMAGE: Guid = Guid(0x5b1b31a1, 0x9562, 0x11d2, [0x8e, 0x3f, 0, 0xa0, 0xc9, 0x69, 0x72, 0x3b]);

/// Offsets into the firmware's tables, from the UEFI specification.
const ST_RUNTIME: usize = 88;
const ST_BOOT: usize = 96;
const BS_GET_MEMORY_MAP: usize = 4;
const BS_HANDLE_PROTOCOL: usize = 16;
const BS_EXIT: usize = 26;
const BS_WATCHDOG: usize = 29;
const BS_LOCATE_PROTOCOL: usize = 37;
const RT_GET_TIME: usize = 0;
const RT_RESET: usize = 10;

/// From this many lines, a unit is two pixels.
const SHARP: u32 = 1600;

const CONVENTIONAL: u32 = 7;
const MMIO: u32 = 11;
const MMIO_PORT: u32 = 12;

#[derive(Clone, Copy, Debug, Default)]
pub struct Range {
    pub start: u64,
    pub len: u64,
}

#[derive(Clone, Copy)]
pub struct Screen {
    pub base: *mut u32,
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub bytes: u64,
    /// Red and blue are swapped compared with our XRGB buffer.
    pub swap: bool,
}
impl Screen {
    /// How many pixels to a unit. On a screen with this many, a unit of one would be too small to read.
    pub fn scale(&self) -> i32 {
        if self.height >= SHARP as i32 { 2 } else { 1 }
    }
}

#[derive(Clone, Copy)]
pub struct Boot {
    pub screen: Option<Screen>,
    pub image: Range,
    /// Largest free block of memory: the kernel's heap.
    pub heap: Range,
    pub ram_top: u64,
    /// Milliseconds since 1970.
    pub time: u64,
    runtime: usize,
}

/// Function `index` of a firmware table, which starts with a 24-byte header.
unsafe fn entry(table: usize, index: usize) -> *const c_void {
    ((table + 24 + index * 8) as *const *const c_void).read()
}

#[repr(C)]
struct ModeInfo {
    version: u32,
    width: u32,
    height: u32,
    format: u32,
    masks: [u32; 4],
    stride: u32,
}
#[repr(C)]
struct Mode {
    max: u32,
    current: u32,
    info: *const ModeInfo,
    info_size: usize,
    base: u64,
    size: usize,
}
#[repr(C)]
struct Gop {
    query: extern "efiapi" fn(*const Gop, u32, *mut usize, *mut *const ModeInfo) -> Status,
    set: extern "efiapi" fn(*const Gop, u32) -> Status,
    blt: usize,
    mode: *const Mode,
}

unsafe fn screen(boot: usize) -> Option<Screen> {
    let locate: extern "efiapi" fn(*const Guid, usize, *mut *const Gop) -> Status =
        core::mem::transmute(entry(boot, BS_LOCATE_PROTOCOL));
    let mut gop: *const Gop = ptr::null();
    if locate(&GOP, 0, &mut gop) != 0 || gop.is_null() {
        return None;
    }
    let g = &*gop;
    // A screen this sharp stays as the firmware set it, since anything less would be blurry on it.
    let sharp = !(*g.mode).info.is_null() && (*(*g.mode).info).height >= SHARP;
    for i in 0..(*g.mode).max {
        let (mut size, mut info) = (0, ptr::null());
        if (g.query)(gop, i, &mut size, &mut info) == 0 {
            let m = &*info;
            if (m.width, m.height) == (1280, 800) && m.format < 2 && !sharp {
                (g.set)(gop, i);
                break;
            }
        }
    }
    let mode = &*g.mode;
    let info = &*mode.info;
    if info.format > 1 || mode.base == 0 {
        return None;
    }
    Some(Screen {
        base: mode.base as *mut u32,
        width: info.width as i32,
        height: info.height as i32,
        stride: info.stride as usize,
        bytes: mode.size as u64,
        swap: info.format == 0,
    })
}

unsafe fn time(runtime: usize) -> u64 {
    let get: extern "efiapi" fn(*mut u8, usize) -> Status = core::mem::transmute(entry(runtime, RT_GET_TIME));
    let mut t = [0u16; 8];
    if get(t.as_mut_ptr().cast(), 0) != 0 {
        return 0;
    }
    let b = |i: usize| (t[i / 2] >> (i % 2 * 8)) as u8 as i64;
    let (year, month, day) = (t[0] as i64, b(2), b(3));
    // Days since 1970 in the proleptic Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let shifted = (month + 9) % 12;
    let of_era = (y % 400) * 365 + (y % 400) / 4 - (y % 400) / 100 + (153 * shifted + 2) / 5 + day - 1;
    let days = (y / 400) * 146097 + of_era - 719468;
    ((days * 86400 + b(4) * 3600 + b(5) * 60 + b(6)) * 1000).max(0) as u64
}

/// Collect what we need and leave boot services. Afterwards the machine is ours.
///
/// # Safety
/// Must be called once, with the arguments the firmware passed to the entry point.
pub unsafe fn take_over(handle: usize, table: usize) -> Boot {
    let boot = ((table + ST_BOOT) as *const usize).read();
    let runtime = ((table + ST_RUNTIME) as *const usize).read();
    let watchdog: extern "efiapi" fn(usize, u64, usize, usize) -> Status =
        core::mem::transmute(entry(boot, BS_WATCHDOG));
    watchdog(0, 0, 0, 0);

    let handle_protocol: extern "efiapi" fn(usize, *const Guid, *mut *const u8) -> Status =
        core::mem::transmute(entry(boot, BS_HANDLE_PROTOCOL));
    let mut image = Range::default();
    let mut loaded = ptr::null();
    if handle_protocol(handle, &LOADED_IMAGE, &mut loaded) == 0 {
        image.start = loaded.add(64).cast::<u64>().read();
        image.len = loaded.add(72).cast::<u64>().read();
    }
    let screen = screen(boot);
    let time = time(runtime);

    let get_map: extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> Status =
        core::mem::transmute(entry(boot, BS_GET_MEMORY_MAP));
    let exit: extern "efiapi" fn(usize, usize) -> Status = core::mem::transmute(entry(boot, BS_EXIT));
    #[repr(align(16))]
    struct Buffer([u8; 32768]);
    static MAP: crate::cpu::Racy<Buffer> = crate::cpu::Racy::new(Buffer([0; 32768]));
    let map = (*MAP.get()).0.as_mut_ptr();
    let (mut size, mut key, mut stride, mut version) = (0, 0, 0, 0);
    let mut left = false;
    // The map can change between reading it and leaving, in which case read it again.
    for _ in 0..8 {
        size = 32768;
        if get_map(&mut size, map, &mut key, &mut stride, &mut version) == 0 && exit(handle, key) == 0 {
            left = true;
            break;
        }
    }
    assert!(left, "firmware would not hand over the machine");

    let mut out = Boot { screen, image, heap: Range::default(), ram_top: 0, time, runtime };
    for i in 0..size / stride {
        let d = map.add(i * stride);
        let kind = d.cast::<u32>().read();
        let start = d.add(8).cast::<u64>().read();
        let len = d.add(24).cast::<u64>().read() * 4096;
        if kind != MMIO && kind != MMIO_PORT && kind != 0 {
            out.ram_top = out.ram_top.max(start + len);
        }
        if kind == CONVENTIONAL && len > out.heap.len {
            out.heap = Range { start, len };
        }
    }
    out
}

/// Restart or power off through the firmware, which knows how on any PC.
///
/// # Safety
/// The firmware's own page tables must be active.
pub unsafe fn reset(boot: &Boot, off: bool) {
    let reset: extern "efiapi" fn(u32, usize, usize, usize) = core::mem::transmute(entry(boot.runtime, RT_RESET));
    reset(if off { 2 } else { 0 }, 0, 0, 0);
}
