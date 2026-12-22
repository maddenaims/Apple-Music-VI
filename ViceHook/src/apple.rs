use crate::{emit, smtc::Smtc};
use serde_json::{json, Value};
use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{mpsc::Receiver, OnceLock},
};
fn error(msg: &str) {
    emit("apple:error", &json!({"message":msg}).to_string());
}
pub fn worker(rx: Receiver<String>) {
    use windows::Win32::System::Com::*;
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut player = Smtc::default();
    let mut ui_shuffle: Option<bool> = None;
    let mut ui_repeat: Option<i32> = None;
    for data in rx {
        if crate::STOP.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        let v: Value = serde_json::from_str(&data).unwrap_or_default();
        let cmd = v["cmd"].as_str().unwrap_or("");
        if matches!(
            cmd,
            "search" | "page" | "list" | "sync" | "open" | "play" | "art" | "station" | "stationat" | "mark" | "known" | "sort"
        ) {
            // starting a song or station needs the window a running list read is scrolling through: it goes on afterwards
            let paused = matches!(cmd, "play" | "open" | "station" | "stationat" | "mark").then(crate::lists::cancel).flatten();
            let done = crate::catalog::handle(cmd, &v);
            if let Some(job) = paused {
                crate::lists::start(job);
            }
            match done {
                Err(msg) => {
                    crate::log(&format!("{cmd}: {msg}"));
                    error(msg)
                }
                // The helper only asks Apple Music to play: believe it once the media session says so.
                Ok(()) if matches!(cmd, "play" | "open" | "station" | "stationat") => {
                    if started(&mut player) {
                        crate::log(&format!("{cmd}: playing, through the game={:?}", game_routed()));
                        // The receiver can disappear while the desktop helper is working.
                        if game_routed() != Some(true) {
                            player.pause();
                        }
                        emit("apple:played", "{}");
                    } else {
                        crate::log(&format!("{cmd}: asked, but Apple Music did not start"));
                        error("Apple Music did not start it")
                    }
                }
                Ok(()) => (),
            }
            continue;
        }
        if cmd == "volume" {
            let q = v["q"].as_str().unwrap_or("").trim();
            let cur = radio_volume(None).unwrap_or(85) as i32;
            let next = if let Some(d) = q.strip_prefix('+').and_then(|s| s.parse::<i32>().ok()) {
                (cur + d).clamp(0, 100) as u32
            } else if let Some(d) = q.strip_prefix('-').and_then(|s| s.parse::<i32>().ok()) {
                (cur - d).clamp(0, 100) as u32
            } else if let Ok(v) = q.parse::<i32>() {
                v.clamp(0, 100) as u32
            } else {
                cur.clamp(0, 100) as u32
            };
            let applied = radio_volume(Some(next)).unwrap_or(next);
            save_volume_toml(applied);
            let route = game_routed();
            let now = player.now();
            let mut state = json!({"apple":now.is_some(),"radio_mod":route.is_some(),"routed":route.unwrap_or(false),"volume":applied});
            if let Some(n) = now {
                state["favorite"] = json!(crate::library::known(&n.title, &n.artist).1);
            state["title"] = json!(n.title);
                state["artist"] = json!(n.artist);
                state["cover"] = json!(n.cover);
                state["backdrop"] = json!(n.backdrop);
                state["thumb"] = json!(n.thumb);
                state["playing"] = json!(n.playing);
                state["progress_ms"] = json!(n.progress_ms);
                state["duration_ms"] = json!(n.duration_ms);
                state["shuffle"] = json!(n.shuffle.or(ui_shuffle).unwrap_or(false));
                state["repeat_mode"] = json!(ui_repeat.unwrap_or(n.repeat));
            }
            emit("apple:state", &state.to_string());
            continue;
        }
        if !matches!(
            cmd,
            "state" | "pause" | "resume" | "prev" | "next" | "shuffle" | "repeat"
        ) {
            error("Unknown command");
            continue;
        }
        let route = game_routed();
        let mut now = player.now();
        if cmd != "state" {
            if let Some(n) = &now {
                let done = match cmd {
                    "pause" => player.pause(),
                    "resume" if route != Some(true) => {
                        error("Tune the radio to Apple Music");
                        continue;
                    }
                    "resume" => player.play(),
                    "prev" => player.prev(),
                    "next" => player.next(),
                    "shuffle" => {
                        let smtc_ok = n.shuffle.and_then(|on| player.set_shuffle(!on));
                        if smtc_ok == Some(true) {
                            smtc_ok
                        } else {
                            match crate::catalog::ui_control("shuffle") {
                                Ok(res) => {
                                    ui_shuffle = res["shuffle"].as_bool().or_else(|| Some(!ui_shuffle.unwrap_or(false)));
                                    Some(true)
                                }
                                Err(_) => None,
                            }
                        }
                    }
                    _ => {
                        let smtc_ok = player.repeat();
                        if smtc_ok == Some(true) {
                            smtc_ok
                        } else {
                            match crate::catalog::ui_control("repeat") {
                                Ok(res) => {
                                    let r = res["repeat"].as_i64().unwrap_or(-1) as i32;
                                    ui_repeat = Some(if (0..=2).contains(&r) {
                                        r
                                    } else {
                                        match ui_repeat.unwrap_or(n.repeat) {
                                            0 => 2,
                                            2 => 1,
                                            _ => 0,
                                        }
                                    });
                                    Some(true)
                                }
                                Err(_) => None,
                            }
                        }
                    }
                };
                if cmd != "repeat" {
                    crate::log(&format!("{cmd}: accepted={done:?}, through the game={route:?}"));
                }
                if done != Some(true) {
                    error("Control unavailable")
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(180));
                    now = player.now();
                }
            } else {
                error("Start a song in Apple Music")
            }
        }
        let vol = radio_volume(None).unwrap_or(85);
        let mut state = json!({"apple":now.is_some(),"radio_mod":route.is_some(),"routed":route.unwrap_or(false),"volume":vol});
        if let Some(n) = now {
            state["favorite"] = json!(crate::library::known(&n.title, &n.artist).1);
            state["title"] = json!(n.title);
            state["artist"] = json!(n.artist);
            state["cover"] = json!(n.cover);
            state["backdrop"] = json!(n.backdrop);
            state["thumb"] = json!(n.thumb);
            state["playing"] = json!(n.playing);
            state["progress_ms"] = json!(n.progress_ms);
            state["duration_ms"] = json!(n.duration_ms);
            state["shuffle"] = json!(n.shuffle.or(ui_shuffle).unwrap_or(false));
            state["repeat_mode"] = json!(ui_repeat.unwrap_or(n.repeat));
        }
        emit("apple:state", &state.to_string());
    }
    if init.is_ok() {
        drop(player);
        unsafe { CoUninitialize() }
    }
}
/// Waits for Apple Music to report that it plays; asks once more on the way.
fn started(player: &mut Smtc) -> bool {
    for i in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if player.playing() {
            return true;
        }
        if i == 12 {
            player.play();
        }
    }
    false
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;

    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, len: u32) -> u32;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

/// Does the game carry Apple Music right now? Asks the bundled, patched AppleRadio.dll
/// (c4k3ss' GTA-VI-Apple Music-Radio), which plays Apple Music through the game's audio
/// (car radio, earbuds) and mutes it on the PC. None = that vi_radio is not loaded.
pub fn game_routed() -> Option<bool> {
    let name: Vec<u16> = "AppleRadio.dll".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return None;
        }
        let f = GetProcAddress(m, b"vi_apple_routed\0".as_ptr());
        if f.is_null() {
            return None; // upstream vi_radio without the patch
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        Some(f(std::ptr::null()) != 0)
    }
}

/// Query or set live radio volume (0..=100%) via AppleRadio.dll's vi_apple_volume export.
pub fn radio_volume(set_pct: Option<u32>) -> Option<u32> {
    let name: Vec<u16> = "AppleRadio.dll".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        if m.is_null() {
            return None;
        }
        let f = GetProcAddress(m, b"vi_apple_volume\0".as_ptr());
        if f.is_null() {
            return None;
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        match set_pct {
            Some(pct) => {
                let v = pct.min(100) as u64;
                Some(f(&v))
            }
            None => Some(f(std::ptr::null())),
        }
    }
}

pub fn save_volume_toml(pct: u32) {
    let db = if pct == 0 {
        -60.0
    } else {
        -30.0 + (pct.saturating_sub(10) as f32) * 44.0 / 90.0
    };
    let path = scripts_dir().join("vi_radio.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut replaced = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("apple_music_trim_db") {
                replaced = true;
                format!("apple_music_trim_db = {db:.1}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !replaced {
        lines.push(format!("apple_music_trim_db = {db:.1}"));
    }
    let _ = std::fs::write(&path, lines.join("\n"));
}

/// Puts the player's radio on the Apple Music station, or turns it off (AppleRadio.dll, tune.rs). Script thread only.
pub fn tune(on: bool) -> u32 {
    let name: Vec<u16> = "AppleRadio.dll".encode_utf16().chain([0]).collect();
    unsafe {
        let m = GetModuleHandleW(name.as_ptr());
        let f = if m.is_null() {
            std::ptr::null_mut()
        } else {
            GetProcAddress(m, b"vi_apple_tune\0".as_ptr())
        };
        if f.is_null() {
            return 2;
        }
        let f: unsafe extern "system" fn(*const u64) -> u32 = std::mem::transmute(f);
        f(&(on as u64))
    }
}

/// Tells the radio that the game's scripts run. They stop in the game's menu, and the radio stops the music then.
pub fn beat() {
    static F: OnceLock<usize> = OnceLock::new();
    if F.get().is_none() {
        let name: Vec<u16> = "AppleRadio.dll".encode_utf16().chain([0]).collect();
        unsafe {
            let m = GetModuleHandleW(name.as_ptr());
            if !m.is_null() {
                let _ = F.set(GetProcAddress(m, b"vi_apple_beat\0".as_ptr()) as usize);
            }
        }
    }
    if let Some(&f) = F.get().filter(|f| **f != 0) {
        let f: unsafe extern "system" fn(*const u64) -> u32 = unsafe { std::mem::transmute(f) };
        unsafe { f(std::ptr::null()) };
    }
}

fn resolve_scripts_dir(candidates: &[PathBuf]) -> PathBuf {
    for dir in candidates {
        let direct = dir.join("AppleMusicVI");
        if direct.is_dir() {
            return direct;
        }
        let under_plugins = dir.join("plugins").join("AppleMusicVI");
        if under_plugins.is_dir() {
            return under_plugins;
        }
    }
    candidates
        .last()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("AppleMusicVI")
}

unsafe fn module_dir(name: &str) -> Option<PathBuf> {
    let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
    let h = GetModuleHandleW(wide.as_ptr());
    if h.is_null() {
        return None;
    }
    let mut path = [0u16; 2048];
    let n = GetModuleFileNameW(h, path.as_mut_ptr(), path.len() as u32) as usize;
    if n == 0 {
        return None;
    }
    let mut dir = PathBuf::from(String::from_utf16_lossy(&path[..n]));
    dir.pop();
    Some(dir)
}

pub fn scripts_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| unsafe {
        let mut candidates = Vec::new();
        // Prefer the folder next to AppleMusicVI.asi itself (works in both ViceHook mods/ and VISE plugins/).
        let mut self_h = 0usize;
        if crate::GetModuleHandleExW(
            4 | 2, // GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT
            scripts_dir as *const u16,
            &mut self_h,
        ) != 0
            && self_h != 0
        {
            let mut path = [0u16; 2048];
            let n = GetModuleFileNameW(self_h as *mut c_void, path.as_mut_ptr(), path.len() as u32) as usize;
            if n > 0 {
                let mut dir = PathBuf::from(String::from_utf16_lossy(&path[..n]));
                dir.pop();
                candidates.push(dir);
            }
        }
        if let Some(dir) = module_dir("vise_core.dll") {
            candidates.push(dir);
        }
        if let Some(dir) = module_dir("ViceHook.dll") {
            candidates.push(dir);
        }
        resolve_scripts_dir(&candidates)
    })
    .clone()
}

pub fn picture_dir() -> PathBuf {
    scripts_dir().parent().unwrap().join("scripts")
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn resolves_both_vicehook_and_vise_layouts() {
        let base = std::env::temp_dir().join(format!("amvi_paths_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let vise_plugins = base.join("vise_runner").join("plugins").join("AppleMusicVI");
        let vh_mods = base.join("vh_runner").join("mods").join("AppleMusicVI");
        std::fs::create_dir_all(&vise_plugins).unwrap();
        std::fs::create_dir_all(&vh_mods).unwrap();

        // Direct plugin folder (VISE plugins/AppleMusicVI.asi)
        assert_eq!(
            resolve_scripts_dir(&[base.join("vise_runner").join("plugins")]),
            vise_plugins
        );
        // Fallback via runner root (vise_core.dll / ViceHook.dll in runner root)
        assert_eq!(
            resolve_scripts_dir(&[base.join("vise_runner")]),
            vise_plugins
        );
        // ViceHook mods/ layout
        assert_eq!(
            resolve_scripts_dir(&[base.join("vh_runner").join("mods")]),
            vh_mods
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}

// Script thread only. ViceHook entities occupy two cells, and vectors pack x/y then z.
#[derive(Default)]
pub struct CarScene {
    next: Option<std::time::Instant>,
    car: [u64; 2],
    position: Option<[f32; 3]>,
    report: Option<std::time::Instant>,
}
impl CarScene {
    pub fn update(&mut self, now: std::time::Instant) {
        if self.next.is_some_and(|t| t > now) {return;}
        self.next = Some(now + std::time::Duration::from_millis(50));
        static SCENE: OnceLock<usize> = OnceLock::new();
        let address = *SCENE.get_or_init(|| unsafe {
            let name: Vec<u16> = "AppleRadio.dll".encode_utf16().chain([0]).collect();
            let m = GetModuleHandleW(name.as_ptr());
            if m.is_null() {0} else {GetProcAddress(m, b"vi_apple_scene\0".as_ptr()) as usize}
        });
        if address == 0 {return;}
        let scene: unsafe extern "system" fn(*const [f32;4]) -> u32 = unsafe {std::mem::transmute(address)};
        let mode = unsafe {scene(std::ptr::null())};
        if mode == 0 {self.report = None; return;}
        unsafe fn call(id: u64, args: &[u64]) -> *const u64 {
            crate::nativeInit(id);
            for arg in args {crate::nativePush64(*arg);}
            crate::nativeCall()
        }
        unsafe fn pair(id: u64, args: &[u64]) -> [u64;2] {
            let p = call(id,args);
            if p.is_null() {[0;2]} else {[p.read(),p.add(1).read()]}
        }
        unsafe fn coords(e: [u64;2]) -> Option<[f32;3]> {
            if e == [0;2] {return None;}
            let ok = call(0xD1F0E9882BD42914,&e);
            if ok.is_null() || ok.read() & 255 == 0 {return None;}
            let p = call(0x6C660BB25792A0F9,&[e[0],e[1],0]).cast::<[f32;3]>();
            if p.is_null() {return None;}
            let v = p.read();
            v.iter().all(|x| x.abs()<100000.).then_some(v)
        }
        unsafe {
            let ped = pair(0x6471F11FF69D8A77,&[]);
            if ped == [0;2] {return;}
            if mode == 1 {
                self.report = None;
                let car = pair(0xE5D157829F6B52FE,&[ped[0],ped[1],0]);
                if let Some(pos) = coords(car) {
                    self.car=car;
                    self.position=Some(pos);
                } else if let Some(pos) = coords(ped) {
                    self.car=[0;2];
                    self.position=Some(pos);
                }
                return;
            }
            let Some(player) = coords(ped) else {return};
            let pos = coords(self.car).or(self.position).unwrap_or(player);
            self.position=Some(pos);
            let rot = call(0xA7D6A859FDAD2D4A,&[2]).cast::<[f32;3]>();
            let yaw = if rot.is_null() {0.} else {rot.read()[2]};
            if !yaw.is_finite() {return;}
            let delta = [pos[0]-player[0],pos[1]-player[1],pos[2]-player[2],yaw];
            scene(&delta);
            if self.report.is_none_or(|t| now>=t) {
                self.report=Some(now+std::time::Duration::from_secs(4));
                crate::log(&format!("Exterior radio: offset {:.1} {:.1} {:.1}, camera {:.0}, vehicle handle={}",delta[0],delta[1],delta[2],yaw,self.car!=[0;2]));
            }
        }
    }
}
