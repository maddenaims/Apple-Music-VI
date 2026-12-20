//! Event adapter for the supplied LimPack 1.1.1 renderer. Only screen and glass events are connected.
use std::{
    ffi::c_void,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
// ---- VISE C ABI (sdk/include/vise.h, ABI 1.3 subset) ----

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StrView {
    data: *const u8,
    len: usize,
}

impl StrView {
    const fn new(s: &'static str) -> Self {
        Self {
            data: s.as_ptr(),
            len: s.len(),
        }
    }
    fn of(s: &str) -> Self {
        Self {
            data: s.as_ptr(),
            len: s.len(),
        }
    }
    unsafe fn to_string(self) -> String {
        if self.data.is_null() || self.len == 0 {
            return String::new();
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(self.data, self.len)).into_owned()
    }
}

#[repr(C)]
pub struct Handle {
    id: u32,
    generation: u32,
}

type EventFn = unsafe extern "C" fn(*mut c_void, StrView, StrView);

#[repr(C)]
pub struct HostApi {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    ctx: *mut c_void,
    log: Option<unsafe extern "C" fn(*mut c_void, i32, StrView)>,
    // register_tick .. target_image (ABI 1.0-1.2), unused here.
    _unused: [usize; 10],
    subscribe_event: Option<
        unsafe extern "C" fn(*mut c_void, StrView, EventFn, *mut c_void, *mut Handle) -> i32,
    >,
    _unsubscribe_event: usize,
    emit_event: Option<unsafe extern "C" fn(*mut c_void, StrView, StrView, u32) -> i32>,
}

#[repr(C)]
pub struct PluginInfo {
    size: u32,
    abi_major: u16,
    abi_minor: u16,
    name: StrView,
    version: StrView,
    author: StrView,
}

static SCREEN: OnceLock<(EventFn, usize)> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
#[link(name = "kernel32")]
extern "system" {
    fn GetProcAddress(m: *mut c_void, name: *const u8) -> *mut c_void;
}
unsafe extern "C" fn logger(_: *mut c_void, _: i32, s: StrView) {
    let msg = s.to_string();
    if msg.starts_with("phone screen:") || msg.contains("scripts folder") {
        crate::log(&msg)
    }
}
unsafe extern "C" fn subscribe(
    _: *mut c_void,
    n: StrView,
    f: EventFn,
    ctx: *mut c_void,
    h: *mut Handle,
) -> i32 {
    let id = match n.to_string().as_str() {
        "spotify:screen" => {
            let _ = SCREEN.set((f, ctx as usize));
            2
        }
        "spotify:cmd" => 1,
        _ => return 1,
    };
    if !h.is_null() {
        *h = Handle { id, generation: 1 }
    }
    0
}
unsafe extern "C" fn emit(_: *mut c_void, n: StrView, p: StrView, _: u32) -> i32 {
    if n.to_string() == "spotify:glass" {
        static GOT: AtomicBool = AtomicBool::new(false);
        if !GOT.swap(true, Ordering::Relaxed) {
            crate::log("3D display answered");
        }
        crate::emit("glass", &p.to_string())
    }
    0
}
pub unsafe fn init() {
    let path = crate::apple::scripts_dir().join("PhoneDisplay.dll");
    if !path.is_file() {
        crate::log("PhoneDisplay.dll missing");
        return;
    }
    let wide: Vec<_> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let m = crate::LoadLibraryW(wide.as_ptr());
    if m == 0 {
        crate::log("Cannot load PhoneDisplay.dll");
        return;
    }
    let entry = GetProcAddress(m as *mut c_void, b"vise_plugin_init\0".as_ptr());
    if entry.is_null() {
        return;
    }
    let init: unsafe extern "C" fn(*const HostApi, *mut PluginInfo) -> i32 =
        std::mem::transmute(entry);
    let h = Box::leak(Box::new(HostApi {
        size: std::mem::size_of::<HostApi>() as u32,
        abi_major: 1,
        abi_minor: 3,
        ctx: std::ptr::null_mut(),
        log: Some(logger),
        _unused: [0; 10],
        subscribe_event: Some(subscribe),
        _unsubscribe_event: 0,
        emit_event: Some(emit),
    }));
    let mut info: PluginInfo = std::mem::zeroed();
    let code = init(h, &mut info);
    READY.store(code == 0 && SCREEN.get().is_some(), Ordering::Release);
    crate::log(&format!(
        "3D display init {code}, linked={}",
        READY.load(Ordering::Acquire)
    ));
}
pub fn send(s: &str) {
    static DRAW: AtomicBool = AtomicBool::new(false);
    if s.contains("\"draw\"") && !DRAW.swap(true, Ordering::Relaxed) {
        crate::log("First phone frame sent");
    }
    if READY.load(Ordering::Acquire) {
        if let Some(&(f, ctx)) = SCREEN.get() {
            unsafe {
                f(
                    ctx as *mut c_void,
                    StrView::new("spotify:screen"),
                    StrView::of(s),
                )
            }
        }
    }
}
