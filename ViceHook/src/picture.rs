//! Pictures for the phone screen, made once per cover with Windows' own JPEG code: the player's background (the cover
//! blurred over the whole screen with the cover itself on it, round-cornered, as Apple Music shows it) and the small
//! round-cornered covers of the lists. The phone's renderer only draws plain pictures, so the corners are baked in.
use windows::{
    core::{Interface, Result},
    Graphics::Imaging::*,
    Storage::Streams::{DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream},
};

pub const SCREEN: (usize, usize) = (512, 1024);
/// Where the cover sits on the background: left, top, side (ui.luau draws its text under it).
pub const COVER: (usize, usize, usize) = (40, 96, 432);
const THUMB: usize = 96;

/// `side` x `side` RGB of the picture's middle square.
fn square(bytes: &[u8], side: usize) -> Result<Vec<[f32; 3]>> {
    let stream = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&stream)?;
    w.WriteBytes(bytes)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    stream.Seek(0)?;
    let dec = BitmapDecoder::CreateAsync(&stream.cast::<IRandomAccessStream>()?)?.join()?;
    let (pw, ph) = (dec.PixelWidth()?.max(1) as u64, dec.PixelHeight()?.max(1) as u64);
    let m = pw.min(ph);
    let up = |v: u64| (v * side as u64).div_ceil(m) as u32;
    let (sw, sh) = (up(pw), up(ph));
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(sw)?;
    t.SetScaledHeight(sh)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetBounds(BitmapBounds {
        X: (sw - side as u32) / 2,
        Y: (sh - side as u32) / 2,
        Width: side as u32,
        Height: side as u32,
    })?;
    let px = dec
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Ignore,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    Ok(px
        .chunks_exact(4)
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect())
}

fn jpeg(px: &[[f32; 3]], w: usize, h: usize) -> Result<Vec<u8>> {
    let raw: Vec<u8> = px
        .iter()
        .flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 255])
        .collect();
    let stream = InMemoryRandomAccessStream::new()?;
    let enc = BitmapEncoder::CreateAsync(
        BitmapEncoder::JpegEncoderId()?,
        &stream.cast::<IRandomAccessStream>()?,
    )?
    .join()?;
    enc.SetPixelData(
        BitmapPixelFormat::Rgba8,
        BitmapAlphaMode::Ignore,
        w as u32,
        h as u32,
        96.,
        96.,
        &raw,
    )?;
    enc.FlushAsync()?.join()?;
    let n = stream.Size()? as u32;
    let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    r.LoadAsync(n)?.join()?;
    let mut out = vec![0; n as usize];
    r.ReadBytes(&mut out)?;
    Ok(out)
}

/// How far (x, y) is outside a rounded square of `side` with corner radius `r` (negative: inside).
fn outside(x: f32, y: f32, side: f32, r: f32) -> f32 {
    let q = |v: f32| (v - side / 2.).abs() - (side / 2. - r);
    let (a, b) = (q(x), q(y));
    a.max(0.).hypot(b.max(0.)) + a.max(b).min(0.) - r
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The player's whole background with the cover on it, as a JPEG: dark for white text, or light for black (`day`).
pub fn backdrop(bytes: &[u8], day: bool) -> Result<Vec<u8>> {
    const N: usize = 12;
    let (w, h) = SCREEN;
    let (cx, cy, side) = COVER;
    let cover = square(bytes, side)?;
    // the blur: a tiny copy, smoothed, then stretched over the screen
    let mut tiny = square(bytes, N)?;
    for _ in 0..2 {
        let old = tiny.clone();
        for y in 0..N {
            for x in 0..N {
                let (mut s, mut c) = ([0f32; 3], 0f32);
                for v in y.saturating_sub(1)..(y + 2).min(N) {
                    for u in x.saturating_sub(1)..(x + 2).min(N) {
                        s = std::array::from_fn(|i| s[i] + old[v * N + u][i]);
                        c += 1.;
                    }
                }
                tiny[y * N + x] = s.map(|v| v / c);
            }
        }
    }
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let mut out = vec![[0f32; 3]; w * h];
    for y in 0..h {
        let fy = y as f32 / (h - 1) as f32 * (N - 1) as f32;
        let (y0, ty) = ((fy as usize).min(N - 2), fy - (fy as usize).min(N - 2) as f32);
        for x in 0..w {
            let fx = x as f32 / (w - 1) as f32 * (N - 1) as f32;
            let (x0, tx) = ((fx as usize).min(N - 2), fx - (fx as usize).min(N - 2) as f32);
            let at = |v: usize, u: usize| tiny[v * N + u];
            let c = mix(
                mix(at(y0, x0), at(y0, x0 + 1), smooth(tx)),
                mix(at(y0 + 1, x0), at(y0 + 1, x0 + 1), smooth(tx)),
                smooth(ty),
            );
            // a little more colour, then dark enough for white text on any cover
            let l = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            let c = c.map(|v| (l + (v - l) * 1.35).clamp(0., 255.));
            let mut p = if day {
                let lift = 0.70 + 0.12 * y as f32 / h as f32;
                c.map(|v| v + (255. - v) * lift)
            } else {
                let cap = (105. / l.max(1.)).min(0.62);
                c.map(|v| v * cap * (1. - 0.25 * y as f32 / h as f32))
            };
            let (u, v) = (x as f32 + 0.5 - cx as f32, y as f32 + 0.5 - cy as f32);
            let shade = outside(u, v - 14., side as f32, 22.);
            if shade < 34. {
                let dark = if day { 0.22 } else { 0.45 };
                p = p.map(|v| v * (1. - dark * smooth(1. - shade.max(0.) / 34.)));
            }
            let d = outside(u, v, side as f32, 18.);
            if d < 0.5 {
                let (ix, iy) = (
                    (x as i32 - cx as i32).clamp(0, side as i32 - 1) as usize,
                    (y as i32 - cy as i32).clamp(0, side as i32 - 1) as usize,
                );
                p = mix(p, cover[iy * side + ix], (0.5 - d).min(1.));
            }
            out[y * w + x] = p;
        }
    }
    jpeg(&out, w, h)
}

/// A list row's cover: small, round-cornered on the lists' black, or white by day.
pub fn thumb(bytes: &[u8], day: bool) -> Result<Vec<u8>> {
    let mut px = square(bytes, THUMB)?;
    for (i, p) in px.iter_mut().enumerate() {
        let d = outside(
            (i % THUMB) as f32 + 0.5,
            (i / THUMB) as f32 + 0.5,
            THUMB as f32,
            13.,
        );
        let paper = if day { [255.; 3] } else { [0.; 3] };
        *p = mix(paper, *p, (0.5 - d).clamp(0., 1.));
    }
    jpeg(&px, THUMB, THUMB)
}

#[test]
fn makes_both_pictures() {
    let src: Vec<[f32; 3]> = (0..200 * 300)
        .map(|i| if i % 200 < 100 { [250., 30., 40.] } else { [20., 60., 240.] })
        .collect();
    let file = jpeg(&src, 200, 300).unwrap();
    assert!(square(&thumb(&file, true).unwrap(), THUMB).unwrap()[0].iter().all(|v| *v > 225.));
    let t = thumb(&file, false).unwrap();
    assert!(t.starts_with(&[0xff, 0xd8]));
    let px = square(&t, THUMB).unwrap();
    assert!(px[0].iter().all(|v| *v < 30.), "corner is black: {:?}", px[0]);
    assert!(px[48 * THUMB + 20][0] > 200. && px[48 * THUMB + 76][2] > 200.);
    let light = square(&backdrop(&file, true).unwrap(), 8).unwrap();
    assert!(light[40..].iter().flatten().all(|v| *v > 180.), "{light:?}");
    let b = backdrop(&file, false).unwrap();
    assert!(b.len() < 600_000, "{}", b.len());
}
