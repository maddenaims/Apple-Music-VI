mod apple;
mod catalog;
mod covers;
mod display;
mod hidpad;
mod library;
mod lists;
mod padhold;
mod picture;
mod smtc;
use mlua::{Function, Lua, Result, Value};
use serde_json::{json, Value as Json};
use std::{
    ffi::{c_void, CString},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        mpsc, Mutex,
    },
    time::Instant,
};
type Handler = extern "C" fn(u32, u16, u8, i32, i32, i32, i32);
type Watch = unsafe extern "C" fn(u64, *const u64, i32, *const u64);
#[link(name = "ViceHook", kind = "raw-dylib")]
extern "C" {
    fn scriptRegister(m: usize, main: extern "C" fn());
    fn scriptUnregister(m: usize);
    fn scriptWait(ms: u32);
    fn keyboardHandlerRegister(f: Handler);
    fn keyboardHandlerUnregister(f: Handler);
    fn unloadHandlerRegister(m: usize, f: extern "C" fn());
    fn nativeWatch(id: u64, f: Watch) -> i32;
    fn phoneAppAdd(id: u32, icon: u64) -> i32;
    fn phoneAppShown(id: u32) -> i32;
    fn getPadState(out: *mut [u16; 6]) -> i32;
    fn blockGameInput(flags: u32);
    fn drawRect(x: f32, y: f32, w: f32, h: f32, c: u32);
    fn drawPoly(xy: *const f32, n: i32, c: u32);
    fn drawLine(x: f32, y: f32, u: f32, v: f32, width: f32, c: u32);
    fn drawText(t: *const i8, x: f32, y: f32, size: f32, c: u32, align: i32);
    fn getTextWidth(t: *const i8, size: f32) -> f32;
    fn createTexture(p: *const i8) -> i32;
    fn releaseTexture(id: i32);
    fn drawImage(id: i32, x: f32, y: f32, w: f32, h: f32, a: f32);
    fn logLine(t: *const i8);
    fn showNotification(t: *const i8);
    fn nativeInit(id: u64);
    fn nativePush64(value: u64);
    fn nativeCall() -> *const u64;
}
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> usize;
    fn GetModuleHandleW(path: *const u16) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, out: *mut usize) -> i32;
    fn FreeLibraryAndExitThread(h: usize, code: u32) -> !;
    fn FreeLibrary(h: usize) -> i32;
    fn CreateThread(
        sa: usize,
        stack: usize,
        entry: unsafe extern "system" fn(*mut c_void) -> u32,
        data: *mut c_void,
        flags: u32,
        id: usize,
    ) -> usize;
    fn CloseHandle(h: usize) -> i32;
    fn ReadProcessMemory(h: usize, src: usize, out: *mut u64, n: usize, read: usize) -> i32;
    fn GetTickCount64() -> u64;
}
const fn hash(s: &[u8]) -> u32 {
    let mut i = 0;
    let mut h = 0u32;
    while i < s.len() {
        h = h.wrapping_add(s[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}
const TILE: u32 = hash(b"applemusicvi");
// The game's placeholder app icon: AppleRadio puts the Apple Music icon in its place. The wheel has its own picture,
// which changes with the song.
const MUSIC_ICON: u64 = 0x7F76BAFA77B67264;
static LAUNCH: AtomicBool = AtomicBool::new(false);
static PHONE_OPEN: AtomicBool = AtomicBool::new(false);
static FOCUS: AtomicBool = AtomicBool::new(false);
static LAST_FOCUS_MS: AtomicU64 = AtomicU64::new(0);
static CLOSED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static ACTIVE: AtomicBool = AtomicBool::new(false);
fn focus_recent() -> bool {
    if FOCUS.load(Relaxed) {
        return true;
    }
    let last = LAST_FOCUS_MS.load(Relaxed);
    last != 0 && unsafe { GetTickCount64() }.saturating_sub(last) <= 600
}
static KEYS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static EVENTS: Mutex<Vec<(String, Json)>> = Mutex::new(Vec::new());
static TX: Mutex<Option<mpsc::Sender<String>>> = Mutex::new(None);
fn emit(name: &str, data: &str) {
    if let Ok(mut q) = EVENTS.lock() {
        if q.len() < 64 {
            q.push((name.into(), serde_json::from_str(data).unwrap_or_default()))
        }
    }
}
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap()
}
fn log(s: &str) {
    unsafe { logLine(c(&format!("AppleMusicVI: {s}")).as_ptr()) }
}
/// The arrow keys held now (bit 0 left, 1 up, 2 right, 3 down), for the repeat.
static ARROWS: AtomicU64 = AtomicU64::new(0);
static ESCAPE: AtomicBool = AtomicBool::new(false);
/// Internal key code used only by the mod's own controller chords (D-pad Up + R3, L1 + R1 + D-pad Up).
/// Never 210 (0xD2 = VK_GAMEPAD_RIGHT_THUMBSTICK_BUTTON), which ViceHook sends on a plain right-stick click.
const SHORTCUT_KEY: u32 = 250;
/// Circle (B) or Escape down this long leaves the app from any page; Circle then puts the phone away too.
const BACK_HELD_MS: u128 = 600;
fn trigger_shortcut() {
    KEYS[SHORTCUT_KEY as usize / 64].fetch_or(1 << (SHORTCUT_KEY % 64), Relaxed);
}
extern "C" fn input(k: u32, _: u16, _: u8, _: i32, _: i32, was: i32, up: i32) {
    if (37..=40).contains(&k) {
        if up != 0 {
            ARROWS.fetch_and(!(1 << (k - 37)), Relaxed);
        } else {
            ARROWS.fetch_or(1 << (k - 37), Relaxed);
        }
    }
    if k == 27 {
        ESCAPE.store(up == 0, Relaxed);
    }
    // Never accept VK_GAMEPAD_RIGHT_THUMBSTICK_BUTTON (210) or our internal shortcut code from the keyboard hook.
    if k >= 256 || k == 210 || k == SHORTCUT_KEY || was != 0 || up != 0 {
        return;
    }
    if ACTIVE.load(Relaxed) || (focus_recent() && matches!(k, 13 | 32 | 195)) {
        KEYS[k as usize / 64].fetch_or(1 << (k % 64), Relaxed);
    }
}
// Observe the phone script's own UI message without consuming its queue.
unsafe extern "C" fn phone(_: u64, args: *const u64, n: i32, ret: *const u64) {
    if n < 2
        || args.is_null()
        || ret.is_null()
        || *ret & 255 == 0
        || *args as u32 != hash(b"cellphone")
    {
        return;
    }
    let mut data = [0u64; 2];
    if ReadProcessMemory(usize::MAX, *args.add(1) as usize, data.as_mut_ptr(), 16, 0) == 0 {
        return;
    }
    let (kind, id) = (data[0] as u32, data[1] as u32);
    if kind == hash(b"item_focused") {
        PHONE_OPEN.store(true, Relaxed);
        if id == TILE {
            FOCUS.store(true, Relaxed);
            LAST_FOCUS_MS.store(GetTickCount64(), Relaxed);
        } else {
            FOCUS.store(false, Relaxed);
        }
    }
    if kind == hash(b"item_selected") {
        if id == hash(b"temp_exit_screen") {
            PHONE_OPEN.store(false, Relaxed);
            FOCUS.store(false, Relaxed);
            LAST_FOCUS_MS.store(0, Relaxed);
            CLOSED.store(true, Relaxed);
        } else if id == TILE || (id == hash(b"launchfocusedapp") && focus_recent()) {
            LAUNCH.store(true, Release);
        }
    }
}
extern "C" fn stop() {
    STOP.store(true, Release);
    ACTIVE.store(false, Relaxed);
    if let Ok(mut tx) = TX.try_lock() {
        tx.take();
    }
    if let Ok(mut tx) = covers::TX.try_lock() {
        tx.take();
    }
}
#[no_mangle]
pub unsafe extern "system" fn DllMain(m: usize, reason: u32, _: usize) -> i32 {
    if reason == 1 {
        scriptRegister(m, main);
        keyboardHandlerRegister(input);
        unloadHandlerRegister(m, stop)
    }
    if reason == 0 {
        keyboardHandlerUnregister(input);
        scriptUnregister(m)
    }
    1
}
type Job = (usize, mpsc::Receiver<String>);
unsafe extern "system" fn worker(data: *mut c_void) -> u32 {
    let (h, rx) = *Box::from_raw(data as *mut Job);
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| apple::worker(rx)));
    FreeLibraryAndExitThread(h, 0)
}
type Work = Box<dyn FnOnce() + Send>;
unsafe extern "system" fn run_work(data: *mut c_void) -> u32 {
    let (h, f) = *Box::from_raw(data as *mut (usize, Work));
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    FreeLibraryAndExitThread(h, 0)
}
/// A thread that keeps this module loaded until it ends, as the worker does.
pub fn spawn(f: impl FnOnce() + Send + 'static) {
    unsafe {
        let mut h = 0;
        if GetModuleHandleExW(4, run_work as *const u16, &mut h) == 0 {
            return;
        }
        let data = Box::into_raw(Box::new((h, Box::new(f) as Work)));
        let thread = CreateThread(0, 0, run_work, data.cast(), 0, 0);
        if thread == 0 {
            drop(Box::from_raw(data));
            FreeLibrary(h);
        } else {
            CloseHandle(thread);
        }
    }
}
unsafe extern "system" fn cover_worker(data: *mut c_void) -> u32 {
    let (h, rx) = *Box::from_raw(data as *mut (usize, mpsc::Receiver<covers::Job>));
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| covers::worker(rx)));
    FreeLibraryAndExitThread(h, 0)
}
/// The covers' own thread: a slow download never holds up play and pause. Holds the module as the worker does.
unsafe fn start_covers() {
    let mut h = 0;
    if GetModuleHandleExW(4, cover_worker as *const u16, &mut h) == 0 {
        return;
    }
    let (tx, rx) = mpsc::channel::<covers::Job>();
    let data = Box::into_raw(Box::new((h, rx)));
    let thread = CreateThread(0, 0, cover_worker, data.cast(), 0, 0);
    if thread == 0 {
        drop(Box::from_raw(data));
        FreeLibrary(h);
        return;
    }
    CloseHandle(thread);
    *covers::TX.lock().unwrap() = Some(tx);
}
unsafe fn start() {
    // Keep this module loaded through the last asynchronous request during a reload.
    let mut h = 0;
    if GetModuleHandleExW(4, worker as *const u16, &mut h) == 0 {
        return;
    }
    let (tx, rx) = mpsc::channel::<String>();
    let data = Box::into_raw(Box::new((h, rx)));
    let thread = CreateThread(0, 0, worker, data.cast(), 0, 0);
    if thread == 0 {
        drop(Box::from_raw(data));
        FreeLibrary(h);
        log("Worker could not start");
        return;
    }
    CloseHandle(thread);
    *TX.lock().unwrap() = Some(tx);
    // Radio owns long-lived audio threads. Load once for this process, outside ASI reloads.
    let file = apple::scripts_dir().join("AppleRadio.dll");
    if file.is_file() {
        let name: Vec<_> = file
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain([0])
            .collect();
        if GetModuleHandleW(name.as_ptr()).is_null() && LoadLibraryW(name.as_ptr()) == 0 {
            log("Radio unavailable, desktop mode")
        }
    } else {
        log(&format!("AppleRadio.dll not found at {}", file.display()));
    }
    start_covers();
    display::init();
    let watch = nativeWatch(0x0D8086C86FDC8EFC, phone) != 0;
    let tile = watch && phoneAppAdd(TILE, MUSIC_ICON) != 0;
    log(&format!(
        "Phone v3: watcher={watch}, tile={tile}, music icon={MUSIC_ICON:#x}"
    ));
    if !tile {
        showNotification(c("Apple Music: D-pad Up + R3 to open").as_ptr())
    }
}
/// D-pad up + R3, the moment the second of them goes down.
fn opens(was: u16, now: u16) -> bool {
    const BOTH: u16 = 0x1 | 0x80;
    now & BOTH == BOTH && was & BOTH != BOTH
}
#[test]
fn d_pad_up_and_r3_open_the_app_once() {
    assert!(opens(0x1, 0x81) && opens(0x80, 0x81) && opens(0, 0x81));
    assert!(!opens(0x81, 0x81) && !opens(0, 0x80) && !opens(0, 0x1) && !opens(0, 0x82));
}
#[test]
fn plain_r3_vk_210_never_opens_the_app() {
    for m in &KEYS {
        m.store(0, Relaxed);
    }
    ACTIVE.store(false, Relaxed);
    input(210, 1, 0, 0, 0, 0, 0);
    assert_eq!(KEYS[210 / 64].load(Relaxed) & (1 << (210 % 64)), 0);
    assert_eq!(KEYS[SHORTCUT_KEY as usize / 64].load(Relaxed) & (1 << (SHORTCUT_KEY % 64)), 0);
    trigger_shortcut();
    assert_ne!(KEYS[SHORTCUT_KEY as usize / 64].swap(0, Relaxed) & (1 << (SHORTCUT_KEY % 64)), 0);
}
fn value(l: &Lua, j: &Json) -> Result<Value> {
    Ok(match j {
        Json::Null => Value::Nil,
        Json::String(s) => Value::String(l.create_string(s)?),
        Json::Number(n) => Value::Number(n.as_f64().unwrap_or_default()),
        Json::Bool(b) => Value::Boolean(*b),
        Json::Array(a) => {
            let t = l.create_table()?;
            for (i, item) in a.iter().enumerate() {
                t.set(i + 1, value(l, item)?)?
            }
            Value::Table(t)
        }
        Json::Object(o) => {
            let t = l.create_table()?;
            for (k, v) in o {
                t.set(k.as_str(), value(l, v)?)?
            }
            Value::Table(t)
        }
    })
}
const W: f32 = 1920.;
const H: f32 = 1080.;
fn setup(l: &Lua) -> Result<()> {
    let g = l.globals();
    g.set(
        "glass_send",
        l.create_function(|_, (op, keys, parts): (String, u32, Vec<String>)| {
            let packet = match op.as_str() {
                "hello" => json!({"hello":true}),
                "draw" => json!({"draw":parts,"keys":keys}),
                "keep" => json!({"keep":true,"keys":keys,"phone":true}),
                _ => json!({"off":true}),
            };
            display::send(&packet.to_string());
            Ok(())
        })?,
    )?;
    g.set(
        "send",
        l.create_function(|_, (cmd, q, uri): (String, String, String)| {
            if let Ok(t) = TX.lock() {
                if let Some(tx) = t.as_ref() {
                    let _ = tx.send(json!({"cmd":cmd,"q":q,"uri":uri}).to_string());
                }
            }
            Ok(())
        })?,
    )?;
    // the player's radio on our station, or off: 1 done, 0 no radio here, 2 not possible. Runs here, on the script thread.
    g.set(
        "tune",
        l.create_function(|_, on: bool| Ok(apple::tune(on)))?,
    )?;
    g.set(
        "measure",
        l.create_function(|_, (s, f): (String, f32)| {
            Ok(unsafe { getTextWidth(c(&s).as_ptr(), f / H) * W })
        })?,
    )?;
    g.set(
        "label",
        l.create_function(
            |_, (x, y, s, col, f, a): (f32, f32, String, u32, f32, i32)| {
                unsafe { drawText(c(&s).as_ptr(), x / W, y / H, f / H, col, a) }
                Ok(())
            },
        )?,
    )?;
    g.set(
        "stroke",
        l.create_function(|_, (x, y, u, v, col, t): (f32, f32, f32, f32, u32, f32)| {
            unsafe { drawLine(x / W, y / H, u / W, v / H, t / H, col) }
            Ok(())
        })?,
    )?;
    g.set(
        "box",
        l.create_function(|_, (x, y, w, h, col, r): (f32, f32, f32, f32, u32, f32)| {
            let r = r.min(w / 2.).min(h / 2.);
            if r < 1. {
                unsafe { drawRect(x / W, y / H, w / W, h / H, col) }
            } else {
                let mut points = [0f32; 64];
                for (i, (u, v)) in [
                    (x + w - r, y + r),
                    (x + w - r, y + h - r),
                    (x + r, y + h - r),
                    (x + r, y + r),
                ]
                .into_iter()
                .enumerate()
                {
                    for j in 0..8 {
                        let a = (i as f32 - 1. + j as f32 / 7.) * std::f32::consts::FRAC_PI_2;
                        let k = i * 16 + j * 2;
                        points[k] = (u + r * a.cos()) / W;
                        points[k + 1] = (v + r * a.sin()) / H;
                    }
                }
                unsafe { drawPoly(points.as_ptr(), 32, col) }
            }
            Ok(())
        })?,
    )?;
    let mut textures = std::collections::HashMap::<String, i32>::new();
    g.set(
        "image",
        l.create_function_mut(
            move |_, (file, x, y, w, h, a): (String, f32, f32, f32, f32, f32)| {
                if !textures.contains_key(&file) {
                    if textures.len() >= 48 {
                        for (_, t) in textures.drain() {
                            if t >= 0 {
                                unsafe { releaseTexture(t) }
                            }
                        }
                    }
                    let p = apple::picture_dir().join(&file);
                    let t = unsafe { createTexture(c(&p.to_string_lossy()).as_ptr()) };
                    textures.insert(file.clone(), t);
                }
                let t = textures[&file];
                if t >= 0 {
                    unsafe { drawImage(t, x / W, y / H, w / W, h / H, a) }
                }
                Ok(t >= 0)
            },
        )?,
    )?;
    l.load(include_str!("ui.luau"))
        .set_name("AppleMusicVI")
        .exec()
}
fn run() -> Result<()> {
    let l = Lua::new();
    setup(&l)?;
    l.globals().set("saved_sort", catalog::sort_by(None))?;
    let key: Function = l.globals().get("key")?;
    let frame: Function = l.globals().get("frame")?;
    let receive: Function = l.globals().get("receive")?;
    unsafe { start() }
    log("Ready. D-pad Up + R3 (or L1 + R1 + D-pad Up) opens it anywhere.");
    let mut prev = Instant::now();
    let mut next_check = prev;
    let mut scene = apple::CarScene::default();
    let mut shown = 0;
    let mut focused = false;
    let mut pad = 0u16;
    let mut device = None;
    let mut hid_buttons = 0u16;
    let mut reconnect = prev;
    let mut last_press = [None::<Instant>; 256];
    let mut pad_hook = prev;
    let mut pad_tries = 0;
    let mut closing = false;
    let mut opening = false;
    let mut back_since = None::<Instant>;
    let mut back_done = false;
    let mut volume = None::<f32>; // while the right stick changes it in the radio wheel
    let mut held = (0u32, prev, 0f32); // the direction held, since when, rows owed
    loop {
        apple::beat();
        let events = std::mem::take(&mut *EVENTS.lock().unwrap());
        apple::beat(); // after a long list too
        for (name, j) in events {
            receive.call::<()>((name, value(&l, &j)?))?
        }
        let focus = FOCUS.load(Relaxed);
        let launch = LAUNCH.swap(false, Acquire);
        if focus != focused {
            focused = focus;
            if focus {
                log("Apple Music tile focused")
            }
        }
        if launch {
            log("Native phone launch received")
        }
        let now = Instant::now();
        if device.is_none() && now >= reconnect {
            reconnect = now + std::time::Duration::from_secs(5);
            device = hidpad::Hid::open().ok().flatten();
        }
        if let Some(h) = device.as_mut() {
            match h.poll() {
                Ok(Some(b)) => hid_buttons = b,
                Ok(None) => (),
                Err(()) => {
                    device = None;
                    hid_buttons = 0
                }
            }
        }
        let mut state = [0u16; 6];
        unsafe {
            getPadState(&mut state);
        }
        let mut buttons = state[0];
        if device.is_some() {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetForegroundWindow, GetWindowThreadProcessId,
            };
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
            }
            if pid == std::process::id() || PHONE_OPEN.load(Relaxed) || ACTIVE.load(Relaxed) {
                buttons |= hid_buttons;
            }
        }
        if pad_tries < 200 && now >= pad_hook && !padhold::ON.load(Relaxed) {
            pad_hook = now + std::time::Duration::from_secs(3);
            pad_tries += 1;
            match unsafe { padhold::install() } {
                Ok(true) => {
                    log("pad: the game's phone no longer sees the app's buttons while the app is open");
                    l.globals().set("pad_held", true)?
                }
                Ok(false) => (), // no pad connected yet
                Err(why) => {
                    pad_tries = 200;
                    log(&format!("pad: the buttons also reach the game's phone here ({why})"))
                }
            }
        }
        let edge = buttons & !pad;
        // D-pad up + R3 only opens; L1 + R1 + D-pad up also closes.
        let quick = opens(pad, buttons) && !ACTIVE.load(Relaxed);
        if quick {
            opening = true
        }
        if buttons & 1 == 0 {
            opening = false
        }
        let chord = buttons & 0x301 == 0x301;
        if quick || (chord && pad & 0x301 != 0x301) {
            log("Controller shortcut");
            trigger_shortcut();
        }
        if !chord && !quick {
            for (mask, vk) in [
                (1, 203),
                (2, 204),
                (4, 205),
                (8, 206),
                (0x1000, 195),
                (0x2000, 196),
                (0x4000, 197),
                (0x8000, 198),
                (0x100, 200),
                (0x200, 199),
            ] {
                if edge & mask != 0 && (mask & 0x300 == 0 || buttons & 0x300 != 0x300) {
                    input(vk, 1, 0, 0, 0, 0, 0)
                }
            }
        }
        pad = buttons;
        for (i, mask) in KEYS.iter().enumerate() {
            let mut bits = mask.swap(0, Relaxed);
            while bits != 0 {
                let code = i * 64 + bits.trailing_zeros() as usize;
                if code < 195
                    || last_press[code].is_none_or(|at| now.duration_since(at).as_millis() > 85)
                {
                    last_press[code] = Some(now);
                    key.call::<()>(code)?;
                }
                bits &= bits - 1;
            }
        }
        // A held direction repeats, faster and faster: 7 rows a second after a moment, up to 160 after five seconds.
        let dir = [
            (203, 1, 2),
            (204, 2, 8),
            (205, 4, 1),
            (206, 8, 4),
        ]
        .into_iter()
        .find(|(_, mask, arrow)| buttons & mask != 0 || ARROWS.load(Relaxed) & arrow != 0)
        .map_or(0, |d| d.0);
        let dir = if opening { 0 } else { dir }; // D-pad up is still down from the shortcut
        if dir != held.0 || !ACTIVE.load(Relaxed) {
            held = (dir, now, 0.);
        } else if dir != 0 {
            let t = now.duration_since(held.1).as_secs_f32() - 0.38;
            if t > 0. {
                held.2 += (7. * 2f32.powf(t)).min(160.) * now.duration_since(prev).as_secs_f32().min(0.1);
                let n = held.2.floor();
                if n >= 1. {
                    held.2 -= n;
                    l.globals().set("repeats", n)?;
                    key.call::<()>(dir)?;
                }
            }
        }
        let now = Instant::now();
        scene.update(now);
        if now >= next_check {
            next_check = now + std::time::Duration::from_secs(1);
            // GET_CLOCK_HOURS: white by day in the game, dark from 8 in the evening to 6 in the morning
            let hour = unsafe {
                nativeInit(0x3D4E6E6637D30DF7);
                let r = nativeCall();
                if r.is_null() { 0 } else { *r as u32 }
            };
            l.globals().set("day", (6..20).contains(&hour))?;
            let n = unsafe { phoneAppShown(TILE) };
            if n != shown {
                shown = n;
                log(&format!("Tile display count: {shown}"));
            }
        }
        // Counted from a press made in the app, and once for each press.
        let back_pad = buttons & 0x2000 != 0;
        if !back_pad && !ESCAPE.load(Relaxed) {
            back_since = None;
            back_done = false;
        } else if back_since.is_none() && ACTIVE.load(Relaxed) {
            back_since = Some(now);
        }
        let back_held = !back_done
            && back_since.is_some_and(|t| now.duration_since(t).as_millis() >= BACK_HELD_MS);
        back_done |= back_held;
        l.globals().set("back_held", back_held)?;
        // The radio wheel with our station on: right stick right is louder, left quieter, faster the further it goes.
        if !ACTIVE.load(Relaxed) && !closing && apple::game_routed() == Some(true) {
            padhold::wheel()
        }
        let push = padhold::stick();
        if push != 0. {
            let v = volume.or_else(|| apple::radio_volume(None).map(|v| v as f32));
            if let Some(v) = v {
                let dt = now.duration_since(prev).as_secs_f32().min(0.1);
                let v = (v + push.signum() * (push.abs() * 60.) * dt).clamp(0., 100.);
                apple::radio_volume(Some(v.round() as u32));
                volume = Some(v);
                l.globals().set("wheel_volume", v.round())?;
            }
        } else if let Some(v) = volume.take() {
            let v = v.round() as u32;
            log(&format!("Volume {v}% (radio wheel)"));
            spawn(move || apple::save_volume_toml(v));
        }
        let active: bool = frame.call((
            (now - prev).as_secs_f64().min(0.25),
            focus,
            CLOSED.swap(false, Relaxed),
            launch,
            PHONE_OPEN.load(Relaxed),
        ))?;
        l.globals().set("repeats", 0)?;
        prev = now;
        let old = ACTIVE.swap(active, Relaxed);
        if old != active {
            log(if active {
                "Player opened"
            } else {
                "Player closed"
            })
        }
        // Until the button that closed the app is up again: the phone must not take it as its own.
        if active {
            closing = true
        } else if closing && buttons & 0xf30f == 0 {
            closing = false;
            padhold::hold() // the last moment, as its release travels to the game
        }
        if back_held && back_pad && !active && PHONE_OPEN.load(Relaxed) {
            // The button is still down and nothing keeps it from the game any more: the phone takes it as its own back.
            log("Back held: the phone closes too");
            closing = false;
            padhold::release()
        } else if old || active || closing {
            unsafe { blockGameInput(3) }
            padhold::hold()
        }
        unsafe { scriptWait(0) }
    }
}
fn is_vise() -> bool {
    let name: Vec<_> = "vise_core.dll".encode_utf16().chain([0]).collect();
    unsafe { !GetModuleHandleW(name.as_ptr()).is_null() }
}
extern "C" fn main() {
    match std::panic::catch_unwind(run) {
        Ok(Ok(())) => return,
        Ok(Err(e)) => log(&e.to_string()),
        Err(_) => log("UI stopped"),
    }
    stop();
    let msg = if is_vise() {
        "Apple Music VI: check vise.log"
    } else {
        "Apple Music VI: check ViceHook.log"
    };
    unsafe { showNotification(c(msg).as_ptr()) }
}

#[test]
fn the_radio_wheel_shows_the_volume_for_a_moment() -> Result<()> {
    let l = Lua::new();
    l.load(
        r#"
        texts = {}
        function label(_, _, s) table.insert(texts, s) end
        function measure(s, f) return #s * f * 0.5 end
        function image() return true end
        function tune() return 0 end
        function stroke() end function box() end function send() end function glass_send() end
        function shown() local t = table.concat(texts, "|") texts = {} return t end
    "#,
    )
    .exec()?;
    l.load(include_str!("ui.luau")).exec()?;
    let frame: Function = l.globals().get("frame")?;
    let shown: Function = l.globals().get("shown")?;
    let mut run = || -> Result<String> {
        let open: bool = frame.call((0.5, false, false, false, false))?;
        assert!(!open);
        shown.call(())
    };
    assert_eq!(run()?, "");
    l.globals().set("wheel_volume", 60)?;
    assert_eq!(run()?, "Apple Music|60%");
    assert_eq!(run()?, "Apple Music|60%");
    run()?;
    assert_eq!(run()?, "");
    Ok(())
}

#[test]
fn player_returns_to_songlist_position_on_back_or_dpad_left() -> Result<()> {
    let l = Lua::new();
    l.load(
        r#"
        texts = {}
        function label(_, _, s) table.insert(texts, s) end
        function measure(s, f) return #s * f * 0.5 end
        function image() return true end
        function tune() return 3 end
        function stroke() end function box() end function send() end function glass_send() end
        function shown() local t = table.concat(texts, "|") texts = {} return t end
    "#,
    )
    .exec()?;
    l.load(include_str!("ui.luau")).exec()?;
    let frame: Function = l.globals().get("frame")?;
    let key: Function = l.globals().get("key")?;
    let receive: Function = l.globals().get("receive")?;
    let shown: Function = l.globals().get("shown")?;
    let step = |k: Option<usize>| -> Result<String> {
        if let Some(code) = k {
            key.call::<()>(code)?;
        }
        let open: bool = frame.call((0.1, false, false, false, false))?;
        assert!(open);
        shown.call(())
    };
    // Open app directly to Now Playing (not from a list): B goes to Library, D-pad Left stays on Now Playing.
    key.call::<()>(250)?;
    let _ = step(None)?;
    assert!(step(Some(205))?.contains("Not Playing")); // PLAY -> PREV
    assert!(step(Some(205))?.contains("Not Playing")); // past left edge without a list stays on player
    assert!(step(Some(196))?.contains("Library")); // B -> Library

    // Open Songs (2nd item in Library) and populate 4 songs.
    let _ = step(Some(204))?; // DOWN -> Songs
    let _ = step(Some(195))?; // A -> open Songs
    let payload = serde_json::json!({
        "kind": "library",
        "id": "",
        "done": true,
        "total": 4,
        "items": [
            {"name": "Alpha", "sub": "A1", "uri": "1", "at": 0},
            {"name": "Bravo", "sub": "A2", "uri": "2", "at": 1},
            {"name": "Charlie", "sub": "A3", "uri": "3", "at": 2},
            {"name": "Delta", "sub": "A4", "uri": "4", "at": 3}
        ]
    });
    receive.call::<()>(("apple:list", value(&l, &payload)?))?;

    // Scroll to song 3 of 4 ("Charlie") and play it.
    let _ = step(Some(204))?;
    let s = step(Some(204))?;
    assert!(s.contains("3 of 4"), "expected 3 of 4, got {s}");
    let _ = step(Some(195))?; // A -> play Charlie
    receive.call::<()>(("apple:played", Value::Nil))?;
    let s = step(None)?;
    assert!(s.contains("Not Playing"), "expected player screen, got {s}");

    // Circle/B returns straight to the songlist at 3 of 4.
    let s = step(Some(196))?;
    assert!(s.contains("3 of 4"), "B should return to 3 of 4, got {s}");

    // Play song 3 again, then press D-pad Left past the left edge (PLAY -> PREV -> back to list).
    let _ = step(Some(195))?;
    receive.call::<()>(("apple:played", Value::Nil))?;
    let _ = step(None)?;
    let s = step(Some(205))?; // PLAY -> PREV (still on player)
    assert!(s.contains("Not Playing"), "first Left should stay on player, got {s}");
    let s = step(Some(205))?; // PREV -> left edge -> back to songlist at 3 of 4
    assert!(s.contains("3 of 4"), "second Left past edge should return to 3 of 4, got {s}");
    Ok(())
}
