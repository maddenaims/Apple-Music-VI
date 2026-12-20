//! Small album covers for the rows of a song list. A search result brings its picture's address; a library or playlist
//! row only has a title and artist, so its picture is looked up once in Apple's public search and kept on disk.
use crate::emit;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicU64, Ordering::*},
        mpsc, Mutex,
    },
    time::{Duration, Instant},
};

pub struct Job {
    list: u64,
    region: String,
    rows: Vec<(String, String, String)>, // title, second line, picture address ("" = look it up)
}
pub static TX: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
static LIST: AtomicU64 = AtomicU64::new(0);
/// Apple limits searches to about 20 a minute: after the first few, this far apart.
const BURST: usize = 12;
const APART: Duration = Duration::from_millis(3200);
const MAX_BYTES: u64 = 1 << 20;

pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
/// "Artist   3:45" (a library row) -> "Artist"
fn artist_of(sub: &str) -> &str {
    sub.split("   ").next().unwrap_or("").trim()
}
fn file_of(title: &str, artist: &str) -> String {
    format!(
        "spotify_phone/covers/{:016x}.jpg",
        !(1u64 << 63) & crate::smtc::fnv(&format!("row3\u{1}{}\u{1}{}", plain(title), plain(artist)))
    )
}

/// Gives a list's rows the covers already on disk.
pub fn attach(rows: &mut [Value]) {
    let have: HashSet<String> = std::fs::read_dir(crate::apple::picture_dir().join("spotify_phone/covers"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    for r in rows.iter_mut() {
        let file = file_of(
            r["name"].as_str().unwrap_or(""),
            artist_of(r["sub"].as_str().unwrap_or("")),
        );
        if have.contains(file.rsplit('/').next().unwrap_or("")) {
            r["art"] = json!(file);
        }
    }
}
/// The rows on screen that have no cover yet: title, second line and picture address, split by 0x1f, rows by 0x1e.
pub fn ask(region: &str, rows: &str) {
    let rows = rows
        .split('\u{1e}')
        .filter_map(|r| {
            let mut f = r.split('\u{1f}');
            Some((f.next()?.into(), f.next()?.into(), f.next()?.into()))
        })
        .collect();
    let list = LIST.fetch_add(1, SeqCst) + 1;
    if let Ok(t) = TX.lock() {
        if let Some(tx) = t.as_ref() {
            let _ = tx.send(Job {
                list,
                region: region.into(),
                rows,
            });
        }
    }
}

pub fn worker(rx: mpsc::Receiver<Job>) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut missing = HashSet::new();
    let mut searches = 0usize;
    let mut next = Instant::now();
    for job in rx {
        for (title, sub, pic) in &job.rows {
            let artist = artist_of(sub);
            let old = || crate::STOP.load(Acquire) || LIST.load(SeqCst) != job.list;
            if old() {
                break;
            }
            let file = file_of(title, artist);
            let path = crate::apple::picture_dir().join(&file);
            if path.is_file() || missing.contains(&file) {
                continue;
            }
            let url = if !pic.is_empty() {
                Some(pic.clone())
            } else {
                if searches >= BURST {
                    while Instant::now() < next && !old() {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    if old() {
                        break;
                    }
                }
                searches += 1;
                next = Instant::now() + APART;
                match look_up(&agent, &job.region, title, artist) {
                    Ok(u) => u,
                    Err(limited) => {
                        if limited {
                            next = Instant::now() + Duration::from_secs(30);
                            searches = BURST;
                        }
                        continue; // not remembered as missing: asked again with the next list
                    }
                }
            };
            match url.and_then(|u| fetch(&agent, &u)) {
                Some(bytes)
                    if save_both(&path, &bytes).is_some() => emit(
                    "apple:art",
                    &json!({"key":format!("{title}\u{1f}{sub}"),"file":file}).to_string(),
                ),
                _ => {
                    missing.insert(file);
                }
            }
        }
    }
}

/// Err(true): Apple asks for fewer searches.
fn look_up(
    agent: &ureq::Agent,
    region: &str,
    title: &str,
    artist: &str,
) -> Result<Option<String>, bool> {
    let term = crate::catalog::encode(&format!("{title} {artist}"));
    let mut r = agent
        .get(format!("https://itunes.apple.com/search?country={region}&media=music&entity=song&limit=5&term={term}"))
        .call()
        .map_err(|_| false)?;
    match r.status().as_u16() {
        200 => (),
        403 | 429 => return Err(true),
        _ => return Err(false),
    }
    let j: Value = serde_json::from_str(&r.body_mut().read_to_string().map_err(|_| false)?)
        .map_err(|_| false)?;
    Ok(pick(&j, title, artist))
}
/// The picture of the result by the same artist whose title is the closest; none rather than another artist's.
fn pick(j: &Value, title: &str, artist: &str) -> Option<String> {
    let (t, a) = (plain(title), plain(artist));
    j["results"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            let (rt, ra) = (
                plain(r["trackName"].as_str()?),
                plain(r["artistName"].as_str()?),
            );
            if a.is_empty() || ra.is_empty() || !(ra.contains(&a) || a.contains(&ra)) {
                return None;
            }
            let rank = if rt == t {
                0
            } else if rt.starts_with(&t) || t.starts_with(&rt) {
                1
            } else {
                return None;
            };
            Some((rank, r["artworkUrl100"].as_str()?.to_owned()))
        })
        .min_by_key(|x| x.0)
        .map(|x| x.1)
}
fn fetch(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let host = url.strip_prefix("https://")?.split('/').next()?;
    if !host.ends_with(".mzstatic.com") {
        return None;
    }
    let mut r = agent.get(url).call().ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    let b = r
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    b.starts_with(&[0xff, 0xd8]).then_some(b)
}
/// The night picture at `path`, and the day one under the name ui.luau `themed` makes of it.
fn save_both(path: &std::path::Path, bytes: &[u8]) -> Option<()> {
    let name = path.file_stem()?.to_str()?;
    let day = u64::from_str_radix(name, 16).ok()? | 1 << 63;
    let day = path.with_file_name(format!("{day:016x}.jpg"));
    save(&day, &crate::picture::thumb(bytes, true).ok()?)?;
    save(path, &crate::picture::thumb(bytes, false).ok()?)
}
pub fn save(path: &std::path::Path, bytes: &[u8]) -> Option<()> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    let tmp = path.with_extension("part2"); // written, then renamed: never half a file
    std::fs::write(&tmp, bytes).ok()?;
    std::fs::rename(&tmp, path).ok()
}

#[test]
fn picks_the_same_artist() {
    let j = json!({"results":[
        {"trackName":"Song","artistName":"Cover Band","artworkUrl100":"x"},
        {"trackName":"Song (Live)","artistName":"The Artist","artworkUrl100":"live"},
        {"trackName":"Song","artistName":"The Artist","artworkUrl100":"right"}]});
    assert_eq!(pick(&j, "Song", "The Artist").as_deref(), Some("right"));
    assert_eq!(pick(&j, "Song", "Nobody"), None);
    assert_eq!(pick(&j, "Other", "The Artist"), None);
    assert_eq!(artist_of("A$AP Rocky   3:53"), "A$AP Rocky");
}
