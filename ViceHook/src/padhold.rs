//! Keeps the buttons the app uses from the game while the app is open. The game reads every pad through GameInput, which
//! the launcher implements itself (larp.exe), so ViceHook's own pad block never sees them and the phone's home screen
//! moved and opened other apps underneath. One entry of the launcher's reading table, GetGamepadState, is led through
//! `state` below. Everything is checked first; anything unexpected and nothing is touched.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use windows::Win32::System::Memory::{
    VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, PAGE_PROTECTION_FLAGS, PAGE_READWRITE,
};

/// The game build this was checked on (1.0.2.1, image hash b99f876b74d4a77f), and where it keeps the import.
const IMAGE: &str = "larp-image-b99f876b74d4a77f.dll";
const IMPORT_NAME: usize = 0x6798b45; // "GameInput.dll"
const IMPORT_SLOT: usize = 0x6793f10; // GameInputCreate
const GAMEPAD: u32 = 0x0004_0000;
const GET_CURRENT_READING: usize = 4;
const GET_GAMEPAD_STATE: usize = 22;
/// A, B, X, Y, the d-pad and both shoulders, as GameInputGamepadButtons has them.
const HELD: u32 = 0x4 | 0x8 | 0x10 | 0x20 | 0x3c0 | 0x400 | 0x800;

/// The right stick pressed down.
const R3: u32 = 0x2000;

static PREV: AtomicUsize = AtomicUsize::new(0);
static UNTIL: AtomicU64 = AtomicU64::new(0);
pub static ON: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> usize;
    fn GetModuleHandleW(name: *const u16) -> usize;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, out: *mut usize) -> i32;
    fn K32EnumProcessModules(proc: usize, mods: *mut usize, cb: u32, needed: *mut u32) -> i32;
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

// ---- The radio wheel (d-pad left held): with our station on, the right stick pushed sideways is the volume.
const UP: u32 = 0x40;
const LEFT: u32 = 0x100;
const WHEEL_AFTER_MS: u64 = 250; // a tap changes the station without the wheel
/// GameInputGamepadState: buttons, two triggers, left stick, then the right one; f32 each.
const RX: usize = 5;
const RY: usize = 6;
static WHEEL_UNTIL: AtomicU64 = AtomicU64::new(0);
static LEFT_SINCE: AtomicU64 = AtomicU64::new(0);
static SIDEWAYS: AtomicBool = AtomicBool::new(false);
static STICK: AtomicU32 = AtomicU32::new(0);

/// Our station plays and the app is closed this frame.
pub fn wheel() {
    WHEEL_UNTIL.store(unsafe { GetTickCount64() } + 300, Release);
}
/// How far the right stick is pushed for the volume: -1 to 1, 0 when it is not.
pub fn stick() -> f32 {
    f32::from_bits(STICK.load(Acquire))
}
/// Only a push that is clearly sideways counts, and from then on the whole stick is kept from the wheel until it is let
/// go, so the volume never changes the station. Any other push still picks one.
unsafe fn volume(out: *mut u32, now: u64) {
    let mut x = 0f32;
    if *out & LEFT == 0 {
        LEFT_SINCE.store(0, Relaxed);
    } else {
        let _ = LEFT_SINCE.compare_exchange(0, now, Relaxed, Relaxed);
        let since = LEFT_SINCE.load(Relaxed);
        if now < WHEEL_UNTIL.load(Acquire) && now.saturating_sub(since) >= WHEEL_AFTER_MS {
            let (rx, ry) = (f32::from_bits(*out.add(RX)), f32::from_bits(*out.add(RY)));
            let was = SIDEWAYS.load(Relaxed);
            let on = if was {
                rx.abs() > 0.25 || ry.abs() > 0.25
            } else {
                rx.abs() > 0.5 && ry.abs() < 0.6 * rx.abs()
            };
            if on {
                x = if rx.abs() > 0.25 { rx.clamp(-1., 1.) } else { 0. };
                *out.add(RX) = 0;
                *out.add(RY) = 0;
            }
            SIDEWAYS.store(on, Relaxed);
            STICK.store(x.to_bits(), Release);
            return;
        }
    }
    SIDEWAYS.store(false, Relaxed);
    STICK.store(0, Release);
}

static R3_KEPT: AtomicBool = AtomicBool::new(false);
/// R3 with d-pad up is the shortcut that opens the app (lib.rs). It does nothing in the app and in our station's wheel, where the stick is the volume and is easily pressed by
/// accident. Pressed there, it stays away from the game until it is let go.
unsafe fn no_r3(out: *mut u32, app: bool, now: u64) {
    let down = *out & R3 != 0;
    let ours = app || *out & UP != 0 || (*out & LEFT != 0 && now < WHEEL_UNTIL.load(Acquire));
    let keep = down && (ours || R3_KEPT.load(Relaxed));
    R3_KEPT.store(keep, Relaxed);
    if keep {
        *out &= !R3;
    }
}

type State = unsafe extern "system" fn(usize, *mut u32) -> usize;
unsafe extern "system" fn state(this: usize, out: *mut u32) -> usize {
    let prev: State = std::mem::transmute(PREV.load(Acquire));
    let r = prev(this, out);
    if r & 0xff != 0 && !out.is_null() {
        let now = GetTickCount64();
        let app = now < UNTIL.load(Acquire);
        no_r3(out, app, now);
        if app {
            *out &= !HELD;
        } else {
            volume(out, now);
        }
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

unsafe fn is_game_image(image: usize) -> bool {
    image != 0
        && readable(image + IMPORT_NAME, 14)
        && std::slice::from_raw_parts((image + IMPORT_NAME) as *const u8, 14) == b"GameInput.dll\0"
        && readable(image + IMPORT_SLOT, 8)
}

unsafe fn find_game_image() -> usize {
    let wide: Vec<u16> = IMAGE.encode_utf16().chain([0]).collect();
    let image = GetModuleHandleW(wide.as_ptr());
    if is_game_image(image) {
        return image;
    }
    let mut mods = [0usize; 1024];
    let mut needed = 0u32;
    if K32EnumProcessModules(
        GetCurrentProcess(),
        mods.as_mut_ptr(),
        (mods.len() * std::mem::size_of::<usize>()) as u32,
        &mut needed,
    ) == 0
    {
        return 0;
    }
    let count = (needed as usize / std::mem::size_of::<usize>()).min(mods.len());
    for &m in &mods[..count] {
        if is_game_image(m) {
            return m;
        }
    }
    0
}

/// Ok(true): in place. Ok(false): no pad yet, ask again. Err: not on this launcher.
pub unsafe fn install() -> Result<bool, &'static str> {
    let image = find_game_image();
    if image == 0 {
        return Err("another game image");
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
    static WHEEL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn the_stick_is_the_volume_only_sideways_in_the_wheel() {
        let _one = WHEEL.lock().unwrap_or_else(|p| p.into_inner());
        unsafe {
            let pad = |b: u32, x: f32, y: f32| [b, 0, 0, 0, 0, x.to_bits(), y.to_bits()];
            let run = |mut p: [u32; 7], at: u64| {
                volume(p.as_mut_ptr(), at);
                (stick(), f32::from_bits(p[RX]), f32::from_bits(p[RY]))
            };
            WHEEL_UNTIL.store(u64::MAX, Release);
            assert_eq!(run(pad(0, 1., 0.), 1000), (0., 1., 0.), "camera: no wheel");
            assert_eq!(run(pad(LEFT, 1., 0.), 2000), (0., 1., 0.), "just pressed: a tap");
            assert_eq!(run(pad(LEFT, 0.6, 0.6), 2300), (0., 0.6, 0.6), "diagonal picks a station");
            assert_eq!(run(pad(LEFT, 0., -1.), 2310), (0., 0., -1.), "down too");
            assert_eq!(run(pad(LEFT, 0.9, 0.2), 2320), (0.9, 0., 0.), "right: louder, kept from the wheel");
            assert_eq!(run(pad(LEFT, 0.1, 0.8), 2330), (0., 0., 0.), "slipped up: still kept");
            assert_eq!(run(pad(LEFT, 0., 0.), 2340), (0., 0., 0.));
            assert_eq!(run(pad(LEFT, -0.8, 0.), 2350), (-0.8, 0., 0.), "left: quieter");
            assert_eq!(run(pad(0, -0.8, 0.), 2360), (0., -0.8, 0.), "wheel closed");
            WHEEL_UNTIL.store(0, Release);
            run(pad(LEFT, 0., 0.), 3000);
            assert_eq!(run(pad(LEFT, 1., 0.), 3500), (0., 1., 0.), "another station");
        }
    }
    #[test]
    fn r3_does_nothing_in_the_app_and_the_wheel() {
        let _one = WHEEL.lock().unwrap_or_else(|p| p.into_inner());
        unsafe {
            let run = |mut b: u32, app: bool| {
                no_r3(&mut b, app, 1000);
                b
            };
            let was = WHEEL_UNTIL.swap(0, AcqRel);
            assert_eq!(run(R3, false), R3, "driving: the game's");
            assert_eq!(run(LEFT | R3, false), LEFT | R3, "another station's wheel");
            assert_eq!(run(UP | R3, false), UP, "the shortcut");
            assert_eq!(run(0, false), 0);
            assert_eq!(run(R3 | 0x1000, true), 0x1000, "in the app");
            assert_eq!(run(R3, false), 0, "still down when the app closed");
            assert_eq!(run(0, false), 0);
            assert_eq!(run(R3, false), R3, "pressed anew");
            WHEEL_UNTIL.store(u64::MAX, Release);
            assert_eq!(run(LEFT | R3, false), LEFT, "our wheel");
            assert_eq!(run(R3, false), 0, "wheel let go first");
            assert_eq!(run(0, false), 0);
            WHEEL_UNTIL.store(was, Release);
        }
    }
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
            let mut pad = [0u32; 7];
            patch(object.as_ptr() as usize).unwrap();
            let f: State = std::mem::transmute(std::ptr::read_volatile(&table[GET_GAMEPAD_STATE]));
            assert_eq!(f(0, pad.as_mut_ptr()), 1);
            assert_eq!(pad[0], 0x1045, "closed: the game gets everything");
            hold();
            f(0, pad.as_mut_ptr());
            assert_eq!(pad[0], 0x1001, "open: the app's buttons are kept back");
            std::thread::sleep(std::time::Duration::from_millis(350));
            f(0, pad.as_mut_ptr());
            assert_eq!(pad[0], 0x1045, "lapsed");
        }
    }
}
