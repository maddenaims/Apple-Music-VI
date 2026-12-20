use crate::log;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static TRIM: AtomicU32 = AtomicU32::new((-8.0f32).to_bits());
pub fn trim() -> f32 {
    f32::from_bits(TRIM.load(Relaxed))
}
pub fn set_trim(db: f32) {
    TRIM.store(db.to_bits(), Relaxed);
    log(&format!(
        "mix: fixed {db:+.1} dB before game mixing, plus track normalization"
    ));
}

/// Decibels per percent: 10..100% = -30..+14 dB. `save_volume_toml` in the phone app has the same scale.
const STEP: f32 = 44.0 / 90.0;
/// Query or set live radio volume (0..=100%). 0% = mute (-60 dB).
#[no_mangle]
pub unsafe extern "system" fn vi_apple_volume(p: *const u64) -> u32 {
    if !p.is_null() {
        let pct = (*p).min(100) as f32;
        let db = if pct <= 0.0 {
            -60.0
        } else {
            -30.0 + (pct - 10.0).max(0.0) * STEP
        };
        TRIM.store(db.to_bits(), Relaxed);
    }
    let db = trim();
    if db <= -55.0 {
        0
    } else {
        ((db + 30.0) / STEP + 10.0).clamp(5.0, 100.0).round() as u32
    }
}

// 1 records the current car, 2 follows the car we just left.
static MODE: AtomicU32 = AtomicU32::new(0);
static DISTANCE: AtomicU32 = AtomicU32::new(0);
static PAN: AtomicU32 = AtomicU32::new(0);
pub fn route(cabin: bool, outside: bool) {
    let mode = if cabin {
        1
    } else if outside {
        2
    } else {
        0
    };
    if MODE.swap(mode, Relaxed) != mode {
        DISTANCE.store(0, Relaxed);
        PAN.store(0, Relaxed);
        log(match mode {
            1 => "mix: cabin",
            2 => "mix: exterior low-pass active",
            _ => "mix: exterior off",
        });
    }
}

// Script thread only. Null queries mode. [vehicle - player XYZ, camera yaw in degrees].
#[no_mangle]
pub unsafe extern "system" fn vi_apple_scene(p: *const [f32; 4]) -> u32 {
    let mode = MODE.load(Relaxed);
    if mode == 2 && !p.is_null() {
        let (dist, pan) = direction(*p);
        DISTANCE.store(dist.to_bits(), Relaxed);
        PAN.store(pan.to_bits(), Relaxed);
    }
    mode
}

fn direction([x, y, z, yaw]: [f32; 4]) -> (f32, f32) {
    let xy = x.hypot(y);
    let (sin, cos) = yaw.to_radians().sin_cos();
    (
        xy.hypot(z),
        ((x * cos + y * sin) / xy.max(0.8)).clamp(-1., 1.),
    )
}
fn gains(d: f32, pan: f32) -> (f32, f32) {
    let fade = ((32. - d) / 10.).clamp(0., 1.);
    let level = 0.40 * fade / (1. + (d / 5.).powi(2)).sqrt();
    (
        level * (1. - 0.92 * pan).sqrt(),
        level * (1. + 0.92 * pan).sqrt(),
    )
}

// Two cascaded 1 kHz low-pass stages, with a smooth blend across door transitions.
// Keep filter state across audio blocks even when successive blocks run on different workers.
#[derive(Default)]
struct Filter {
    wet: f32,
    l: f32,
    r: f32,
    a: f32,
    b: f32,
}
impl Filter {
    fn step(&mut self, left: f32, right: f32, wet: f32, gl: f32, gr: f32) -> (f32, f32) {
        self.wet += (wet - self.wet) * 0.0008;
        self.l += (gl - self.l) * 0.001;
        self.r += (gr - self.r) * 0.001;
        self.a += ((left + right) * 0.5 - self.a) * 0.123;
        self.b += (self.a - self.b) * 0.123;
        (
            left + (self.b * self.l - left) * self.wet,
            right + (self.b * self.r - right) * self.wet,
        )
    }
}
static HISTORY: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];
pub fn process(block: &mut [f32], n: usize) {
    let wet = if MODE.load(Relaxed) == 2 { 1. } else { 0. };
    let load = |i: usize| f32::from_bits(HISTORY[i].load(Relaxed));
    let mut f = Filter {
        wet: load(0),
        l: load(1),
        r: load(2),
        a: load(3),
        b: load(4),
    };
    if wet == 0. && f.wet < 0.0001 {
        return;
    }
    let (gl, gr) = gains(
        f32::from_bits(DISTANCE.load(Relaxed)),
        f32::from_bits(PAN.load(Relaxed)),
    );
    for k in 0..n {
        let (l, r) = f.step(block[k], block[n + k], wet, gl, gr);
        block[k] = l;
        block[n + k] = r;
        block[2 * n + k] = (l + r) * 0.5;
    }
    for (slot, v) in HISTORY.iter().zip([f.wet, f.l, f.r, f.a, f.b]) {
        slot.store(v.to_bits(), Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listener_turns_and_walks_away() {
        let (d, p) = direction([3., 0., 0., 0.]);
        let (l, r) = gains(d, p);
        assert!(r > 4. * l && r < 0.5);
        assert!(direction([3., 0., 0., 180.]).1 < -0.99);
        assert!(direction([0., 3., 0., 90.]).1 > 0.99);
        assert!(gains(15., p).1 < r * 0.4);
        assert_eq!(gains(32., p), (0., 0.));
    }
    #[test]
    fn every_volume_reads_back_as_set() {
        for v in (10..=100u64).chain([0]) {
            assert_eq!(unsafe { vi_apple_volume(&v) } as u64, v);
        }
        unsafe { vi_apple_volume(&100) };
        assert!((trim() - 14.0).abs() < 0.01);
    }
    #[test]
    fn glass_filters_treble_and_cabin_recovers() {
        let level = |hz: f32| {
            let mut f = Filter::default();
            let mut power = 0.;
            for i in 0..24000 {
                let x = (std::f32::consts::TAU * hz * i as f32 / 48000.).sin();
                let (l, _) = f.step(x, x, 1., 0.4, 0.4);
                if i >= 12000 {
                    power += l * l;
                }
            }
            for _ in 0..16000 {
                f.step(1., 0., 0., 0., 0.);
            }
            assert!(f.step(1., 0., 0., 0., 0.).0 > 0.999);
            (power / 12000.).sqrt()
        };
        assert!(level(150.) > 0.25 && level(6000.) < 0.02);
    }
}
