//! Puts the player's radio on our station, or turns it off, the way the game's own radio on/off commands do it (found in
//! image+0x36a7920 for the car and +0x36a7c70 for the headphones): a request record, filled with defaults by CTOR, with
//! the station, on/off and priority 4, is handed to the radio emitter by APPLY. The wheel works as before afterwards.
//! Called by the phone app on the game's script thread only, where the game's script commands call these too.
use crate::game::*;
use crate::log;
use std::sync::atomic::Ordering;

const CTOR: usize = 0x14e4890; // (request) : defaults
const APPLY: usize = 0x14e4fc0; // (emitter, request)
const EARS: usize = 0x643e00; // (id, pointer at radio object +0xfa0/+0xfa8) -> the player's headphones
const WORN: usize = 0xfcdef0; // (the headphones' ped, emitter +0x3f0) -> the ped wears an item tagged "headphones" (hash 0xbcc9a791);
                               // the game mutes its radio when not
const EM_PED: usize = 0x3f0;
const EM_POWERED: usize = 0x3d7; // u8
const O_PLAYER_ID: usize = 0xfa0;
const O_PLAYER_REF: usize = 0xfa8;
const RQ_POWER: usize = 0x20; // u32 x 2: 1 = on, 2 = off
const RQ_PRIORITY: usize = 0x28;
const RQ_FLAGS: usize = 0x38;
const BY_PLAYER: u32 = 4;

const CTOR_CODE: [u8; 16] = [0xc5, 0xf8, 0x28, 0x0d, 0x98, 0x73, 0xc7, 0x04, 0xc5, 0xf8, 0x57, 0xc0, 0x48, 0xc7, 0x41, 0x20];
const APPLY_CODE: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x08];
const EARS_CODE: [u8; 16] = [0x4c, 0x8b, 0x05, 0x31, 0x30, 0x51, 0x0a, 0xe9, 0x84, 0xe8, 0xd0, 0x04, 0xcc, 0xcc, 0xcc, 0xcc];
const WORN_CODE: [u8; 16] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x81, 0xf9, 0xff, 0xff, 0x01, 0x00, 0x74, 0x6a, 0x48, 0x8b, 0x15];
const CODE: [(usize, [u8; 16]); 4] = [
    (CTOR, CTOR_CODE),
    (APPLY, APPLY_CODE),
    (EARS, EARS_CODE),
    (WORN, WORN_CODE),
];

#[repr(C, align(32))]
struct Request([u8; 0x80]);

unsafe fn emitter(image: usize, r: usize) -> (usize, &'static str) {
    if rq(r + O_PLAYER_VEH) != 0 {
        return (player_emitter(image, r), "the car radio");
    }
    let ears: unsafe extern "system" fn(u32, usize) -> usize = std::mem::transmute(image + EARS);
    let headset = ears(rd(r + O_PLAYER_ID), rq(r + O_PLAYER_REF));
    // It exists even when the player has put them away: only headphones that are worn, or already play, count.
    if headset == 0 { return (0, "no headphones"); }
    let worn: unsafe extern "system" fn(u32) -> u8 = std::mem::transmute(image + WORN);
    let ok = worn(rd(headset + EM_PED)) != 0 || rb(headset + EM_POWERED) != 0;
    (if ok { headset } else { 0 }, "the headphones")
}

/// `on` points at 1 (our station on) or 0 (radio off). 1 = done, 0 = no radio here, 2 = unsupported, 3 = already playing our station.
#[no_mangle]
pub unsafe extern "system" fn vi_apple_tune(on: *const u64) -> u32 {
    if on.is_null() { return 2; }
    let on = *on != 0;
    let (image, clone) = (crate::image_base(), crate::setup::CLONE.load(Ordering::SeqCst));
    if image == 0 || clone == 0 || !crate::build_ok() { return 2; }
    if CODE.iter().any(|(a, want)| std::slice::from_raw_parts((image + a) as *const u8, 16) != want) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| log("tune: the game's code is not as expected; the station is not switched from the phone"));
        return 2;
    }
    let r = radio_object(image);
    if r == 0 { return 0; }
    let (em, what) = emitter(image, r);
    if em == 0 { log("tune: no radio and no headphones here"); return 0; }
    if on && radio_on(r) && rd(em + EM_STATE) == 2 && rq(em + EM_STATION) == clone { return 3; }
    let mut q = Request([0; 0x80]);
    let p = q.0.as_mut_ptr();
    let ctor: unsafe extern "system" fn(*mut u8) -> *mut u8 = std::mem::transmute(image + CTOR);
    ctor(p);
    let power: u32 = if on { 1 } else { 2 };
    (p.add(RQ_POWER) as *mut u32).write(power);
    (p.add(RQ_POWER + 4) as *mut u32).write(power);
    (p.add(RQ_PRIORITY) as *mut u32).write(BY_PLAYER);
    *p.add(RQ_FLAGS) |= 0x40;
    if on { (p as *mut usize).write(clone); }
    let apply: unsafe extern "system" fn(usize, *mut u8) -> usize = std::mem::transmute(image + APPLY);
    apply(em, p);
    log(&format!("tune: {what} {}", if on { "on, our station" } else { "off" }));
    1
}
