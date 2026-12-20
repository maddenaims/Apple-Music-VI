//! game_audio_only: stops our station's sound at once when the player opens the game's menu or tunes to another station.
//! A small thread of its own, so a slow answer from Apple Music on the link thread never delays it. link.rs pauses the
//! song itself at its next look.
use crate::game::*;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

static STOP: AtomicBool = AtomicBool::new(false);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
/// When the phone app's script last ran (ms(); 0 = never): the game stops its scripts in its menu.
static BEAT_MS: AtomicU64 = AtomicU64::new(0);
static WHY: AtomicU8 = AtomicU8::new(OPEN);
pub const OPEN: u8 = 0;
pub const MENU: u8 = 1;
pub const OTHER: u8 = 2;
/// A frame takes 33 ms; a hitch while the game streams stays under this.
const MENU_AFTER_MS: u64 = 400;
/// Getting out of the car shows another station for one look (link.rs OWN_AT_MS): not a switch.
const OTHER_AFTER_MS: u64 = 200;

fn ms() -> u64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The phone app calls this every frame.
#[no_mangle]
pub unsafe extern "system" fn vi_apple_beat(_: *const u64) -> u32 { BEAT_MS.store(ms(), Ordering::Relaxed); 0 }

pub fn why() -> u8 { WHY.load(Ordering::SeqCst) }

fn decide(now: u64, beat: u64, other_since: Option<u64>) -> u8 {
    if beat != 0 && now.saturating_sub(beat) >= MENU_AFTER_MS { MENU }
    else if other_since.is_some_and(|t| now.saturating_sub(t) >= OTHER_AFTER_MS) { OTHER }
    else { OPEN }
}

fn run() {
    let mut other_since = None;
    while !STOP.load(Ordering::SeqCst) {
        let (image, clone) = (crate::image_base(), crate::setup::CLONE.load(Ordering::Relaxed));
        let r = if image != 0 { radio_object(image) } else { 0 };
        let other = r != 0 && clone != 0 && radio_on(r) && {
            let cur = unsafe { player_station(image, r) };
            cur != 0 && cur != clone
        };
        let now = ms();
        if !other { other_since = None; } else if other_since.is_none() { other_since = Some(now); }
        let w = decide(now, BEAT_MS.load(Ordering::Relaxed), other_since);
        crate::inject::hush(w != OPEN);
        WHY.store(w, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(30));
    }
    crate::inject::hush(false);
}

pub fn start() {
    let Ok(mut t) = THREAD.lock() else { return };
    if t.is_some() { return; }
    STOP.store(false, Ordering::SeqCst);
    *t = std::thread::Builder::new().name("vi_radio gate".into()).spawn(run).ok();
}
/// true = gone.
pub fn stop() -> bool {
    STOP.store(true, Ordering::SeqCst);
    let Ok(mut t) = THREAD.lock() else { return false };
    if let Some(h) = t.take() { let _ = h.join(); }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_and_other_station_close_it() {
        assert_eq!(decide(10_000, 0, None), OPEN, "no phone app: the menu is not known");
        assert_eq!(decide(10_000, 9_900, None), OPEN);
        assert_eq!(decide(10_000, 9_601, None), OPEN, "a hitch");
        assert_eq!(decide(10_000, 9_600, None), MENU);
        assert_eq!(decide(10_000, 9_990, Some(9_900)), OPEN, "getting out of the car");
        assert_eq!(decide(10_000, 9_990, Some(9_800)), OTHER);
    }
}
