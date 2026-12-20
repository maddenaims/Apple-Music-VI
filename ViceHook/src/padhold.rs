//! Keeps the buttons the app uses from the game while the app is open. The game reads every pad through GameInput, which
//! the launcher implements itself (larp.exe), so ViceHook's own pad block never sees them and the phone's home screen
//! moved and opened other apps underneath. One entry of the launcher's reading table, GetGamepadState, is led through
//! `state` below. Everything is checked first; anything unexpected and nothing is touched.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use windows::Win32::System::Memory::{
    VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
};

/// The game image this was checked on, and where it keeps the import.
const IMAGE: &str = "larp-image-b99f876b74d4a77f.dll";
const IMPORT_NAME: usize = 0x6798b45; // "GameInput.dll"
const IMPORT_SLOT: usize = 0x6793f10; // GameInputCreate
const GAMEPAD: u32 = 0x0004_0000;
const GET_CURRENT_READING: usize = 4;
const GET_GAMEPAD_STATE: usize = 22;
/// A, B, X, Y, the d-pad and both shoulders, as GameInputGamepadButtons has them.
const HELD: u32 = 0x4 | 0x8 | 0x10 | 0x20 | 0x3c0 | 0x400 | 0x800;

static PREV: AtomicUsize = AtomicUsize::new(0);
static UNTIL: AtomicU64 = AtomicU64::new(0);
pub static ON: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, out: *mut usize) -> i32;
    fn GetTickCount64() -> u64;
}

/// The app is open this frame. It lapses by itself, so a stalled script never leaves the pad dead.
pub fn hold() {
    UNTIL.store(unsafe { GetTickCount64() } + 300, Release);
}

/// The game may have the buttons again, also one that is still down.
pub fn release() {
    UNTIL.store(0, Release);
}

type State = unsafe extern "system" fn(usize, *mut u32) -> usize;
unsafe extern "system" fn state(this: usize, out: *mut u32) -> usize {
    let prev: State = std::mem::transmute(PREV.load(Acquire));
    let r = prev(this, out);
    if r & 0xff != 0 && !out.is_null() && GetTickCount64() < UNTIL.load(Acquire) {
        *out &= !HELD;
    }
    r
}

unsafe fn region(a: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut m = MEMORY_BASIC_INFORMATION::default();
    let n = VirtualQuery(Some(a as *const _), &mut m, std::mem::size_of_val(&m));
    (n != 0 && m.State.0 == 0x1000 && m.Protect.0 & 0x101 == 0).then_some(m)
}
unsafe fn readable(a: usize, n: usize) -> bool {
    a > 0xffff && region(a).is_some_and(|m| a + n <= m.BaseAddress as usize + m.RegionSize)
}
unsafe fn code(a: usize) -> bool {
    a > 0xffff && region(a).is_some_and(|m| m.Protect.0 & 0xf0 != 0)
}
unsafe fn q(a: usize) -> usize {
    *(a as *const usize)
}

/// Ok(true): in place. Ok(false): no pad yet, ask again. Err: not on this launcher.
pub unsafe fn install() -> Result<bool, &'static str> {
    let wide: Vec<u16> = IMAGE.encode_utf16().chain([0]).collect();
    let image = GetModuleHandleW(wide.as_ptr());
    if image == 0 {
        return Err("another game image");
    }
    if !readable(image + IMPORT_NAME, 14)
        || std::slice::from_raw_parts((image + IMPORT_NAME) as *const u8, 14) != b"GameInput.dll\0"
        || !readable(image + IMPORT_SLOT, 8)
    {
        return Err("GameInput import not where expected");
    }
    let create = q(image + IMPORT_SLOT);
    if !code(create) {
        return Err("GameInputCreate not found");
    }
    let create: unsafe extern "system" fn(*mut usize) -> i32 = std::mem::transmute(create);
    let mut input = 0usize;
    if create(&mut input) < 0 || !readable(input, 8) || !readable(q(input), 8 * 20) {
        return Err("GameInputCreate failed");
    }
    let get = q(q(input) + 8 * GET_CURRENT_READING);
    if !code(get) {
        return Err("unknown GameInput table");
    }
    let get: unsafe extern "system" fn(usize, u32, usize, *mut usize) -> i32 = std::mem::transmute(get);
    let mut reading = 0usize;
    if get(input, GAMEPAD, 0, &mut reading) < 0 || reading == 0 {
        return Ok(false);
    }
    let done = patch(reading);
    if readable(reading, 8) {
        let release: unsafe extern "system" fn(usize) -> u32 = std::mem::transmute(q(q(reading) + 16));
        release(reading);
    }
    done.map(|_| true)
}
unsafe fn patch(reading: usize) -> Result<(), &'static str> {
    if !readable(reading, 8) || !readable(q(reading), 8 * 25) {
        return Err("unreadable reading");
    }
    let table = q(reading);
    if (0..25).any(|i| !code(q(table + i * 8))) {
        return Err("unknown reading table");
    }
    let slot = (table + 8 * GET_GAMEPAD_STATE) as *mut usize;
    // This module stays for good: the launcher's input thread may be inside `state` at any time.
    let mut me = 0;
    if GetModuleHandleExW(1 | 4, state as *const u16, &mut me) == 0 {
        return Err("module not kept");
    }
    let mut old = PAGE_PROTECTION_FLAGS(0);
    if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old).is_err() {
        return Err("table not writable");
    }
    let slot_a = &*(slot as *const AtomicUsize);
    PREV.store(slot_a.load(Acquire), Release);
    slot_a.store(state as *const () as usize, Release);
    let mut x = old;
    let _ = VirtualProtect(slot.cast(), 8, old, &mut x);
    ON.store(true, Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "system" fn game(_: usize, out: *mut u32) -> usize {
        *out = 0x1 | 0x4 | 0x40 | 0x1000; // menu, A, d-pad up, left stick click
        1
    }
    unsafe extern "system" fn other(_: usize, _: *mut u32) -> usize {
        0
    }
    #[test]
    fn holds_only_the_apps_buttons_and_lapses() {
        unsafe {
            let mut table = [other as *const () as usize; 25];
            table[GET_GAMEPAD_STATE] = game as *const () as usize;
            let object = [table.as_ptr() as usize];
            let table = std::hint::black_box(&mut table);
            patch(object.as_ptr() as usize).unwrap();
            let f: State = std::mem::transmute(std::ptr::read_volatile(&table[GET_GAMEPAD_STATE]));
            let mut b = 0u32;
            assert_eq!(f(0, &mut b), 1);
            assert_eq!(b, 0x1045, "closed: the game gets everything");
            hold();
            f(0, &mut b);
            assert_eq!(b, 0x1001, "open: the app's buttons are kept back");
            std::thread::sleep(std::time::Duration::from_millis(350));
            f(0, &mut b);
            assert_eq!(b, 0x1045, "lapsed");
        }
    }
}
