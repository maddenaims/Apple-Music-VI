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
    for data in rx {
        let v: Value = serde_json::from_str(&data).unwrap_or_default();
        let cmd = v["cmd"].as_str().unwrap_or("");
        if matches!(cmd, "search" | "library" | "open") {
            if let Err(msg) = crate::catalog::handle(cmd, &v) {
                error(msg)
            }
            continue;
        }
        if !matches!(
            cmd,
            "state" | "toggle" | "prev" | "next" | "shuffle" | "repeat"
        ) {
            error("Unknown command");
            continue;
        }
        let route = game_routed();
        let mut now = player.now();
        if cmd != "state" {
            if let Some(n) = &now {
                let done = match cmd {
                    "toggle" if n.playing => player.pause(),
                    "toggle" if route == Some(false) => {
                        error("Tune to Apple Music first");
                        continue;
                    }
                    "toggle" => player.play(),
                    "prev" => player.prev(),
                    "next" => player.next(),
                    "shuffle" => n.shuffle.and_then(|on| player.set_shuffle(!on)),
                    _ => player.repeat(),
                };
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
        let mut state = json!({"apple":now.is_some(),"radio_mod":route.is_some(),"routed":route.unwrap_or(false)});
        if let Some(n) = now {
            state["title"] = json!(n.title);
            state["artist"] = json!(n.artist);
            state["cover"] = json!(n.cover);
            state["playing"] = json!(n.playing);
            state["progress_ms"] = json!(n.progress_ms);
            state["duration_ms"] = json!(n.duration_ms);
            state["shuffle"] = json!(n.shuffle.unwrap_or(false));
            state["repeat_mode"] = json!(n.repeat);
        }
        emit("apple:state", &state.to_string());
    }
    if init.is_ok() {
        drop(player);
        unsafe { CoUninitialize() }
    }
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetModuleHandleExW(flags: u32, addr: *const u16, out: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, len: u32) -> u32;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

/// Does the game carry Apple Music right now? Asks the bundled, patched vi_radio.asi
/// (c4k3ss' GTA-VI-Apple Music-Radio), which plays Apple Music through the game's audio
/// (car radio, earbuds) and mutes it on the PC. None = that vi_radio is not loaded.
fn game_routed() -> Option<bool> {
    let name: Vec<u16> = "vi_radio.asi".encode_utf16().chain([0]).collect();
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

/// VISE's scripts folder: our .asi sits in <runner>\plugins, VISE reads
/// `scripts_dir` from <runner>\vise.ini (default "scripts").
pub fn scripts_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let runner = module_path()
            .and_then(|p| p.parent()?.parent().map(PathBuf::from))
            .unwrap_or_else(|| ".".into());
        let ini = std::fs::read_to_string(runner.join("vise.ini")).unwrap_or_default();
        let rel = ini
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == "scripts_dir")
            .map(|(_, v)| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .to_string()
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "scripts".into());
        runner.join(rel)
    })
    .clone()
}

fn module_path() -> Option<PathBuf> {
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;
    let mut h = std::ptr::null_mut();
    let mut buf = [0u16; 1024];
    unsafe {
        let anchor = module_path as *const u16;
        if GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, anchor, &mut h) == 0 {
            return None;
        }
        let n = GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) as usize;
        (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

/// Copy Windows' Segoe UI next to the script so the phone app gets real fonts
/// (VISE loads fonts only from the scripts folder). Missing fonts = default font.
pub fn install_fonts() {
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\Windows".into());
    let dst = scripts_dir().join("apple_phone").join("fonts");
    let _ = std::fs::create_dir_all(&dst);
    for f in ["segoeui.ttf", "segoeuib.ttf"] {
        if !dst.join(f).exists() {
            let _ = std::fs::copy(windir.join("Fonts").join(f), dst.join(f));
        }
    }
}
