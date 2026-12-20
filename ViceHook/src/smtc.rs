//! Apple Music desktop through Windows' media controls (SMTC): local, instant, no
//! network and no Apple Music account link needed. Covers play/pause/skip, the
//! current song, its progress and its cover.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;

/// Covers kept on disk; older ones are deleted.
const MAX_COVERS: usize = 3000;
/// Apple Music's thumbnails are ~300x300 JPEGs; anything far bigger is not one.
const MAX_THUMB: u64 = 4 << 20;

pub struct Now {
    pub repeat: i32,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub progress_ms: i64,
    pub duration_ms: i64,
    pub shuffle: Option<bool>,
    /// Paths relative to the scripts folder, "" when there is no cover: the cover, the player's background made from
    /// it, and the small one.
    pub cover: String,
    pub backdrop: String,
    pub thumb: String,
}

#[derive(Default)]
pub struct Smtc {
    mgr: Option<Manager>,
    song_key: String,
    cover: String,
    backdrop: String,
    thumb: String,
    cover_tries: u8,
    cover_at: Option<std::time::Instant>,
}
/// Apple Music can hand out the last song's cover, or none, for a moment after the title changes: read again later.
const COVER_AGAIN: [u64; 3] = [0, 1500, 5000];
pub fn matches_app(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id.starts_with("appleinc.applemusic_")
        || id.starts_with("appleinc.applemusicwin_")
        || id.ends_with("\\applemusic.exe")
        || id.ends_with("\\amplibraryagent.exe")
        || matches!(
            id.as_str(),
            "applemusic.exe" | "applemusic" | "apple music" | "amplibraryagent.exe"
        )
}
impl Smtc {
    fn session(&mut self) -> Option<Session> {
        if self.mgr.is_none() {
            self.mgr = Manager::RequestAsync().ok()?.join().ok();
        }
        let sessions = self.mgr.as_ref()?.GetSessions().ok()?;
        (0..sessions.Size().ok()?)
            .filter_map(|i| sessions.GetAt(i).ok())
            .find(|s| {
                s.SourceAppUserModelId()
                    .is_ok_and(|id| matches_app(&id.to_string()))
            })
    }
    pub fn playing(&mut self) -> bool {
        self.session()
            .and_then(|s| s.GetPlaybackInfo().ok()?.PlaybackStatus().ok())
            == Some(Status::Playing)
    }
    pub fn repeat(&mut self) -> Option<bool> {
        use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
        let s = self.session()?;
        let old = s
            .GetPlaybackInfo()
            .ok()?
            .AutoRepeatMode()
            .ok()?
            .Value()
            .ok()?;
        let next = if old == Mode::None {
            Mode::List
        } else if old == Mode::List {
            Mode::Track
        } else {
            Mode::None
        };
        s.TryChangeAutoRepeatModeAsync(next).ok()?.join().ok()
    }
    /// What Apple Music plays now; None when Apple Music is not running.
    pub fn now(&mut self) -> Option<Now> {
        let s = self.session()?;
        let info = s.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        let shuffle = info.IsShuffleActive().ok().and_then(|r| r.Value().ok());
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
        let artist = props.Artist().map(|t| t.to_string()).unwrap_or_default();
        let album = props
            .AlbumTitle()
            .map(|t| t.to_string())
            .unwrap_or_default();

        // Position is as of LastUpdatedTime; move it on to now while playing.
        let (mut progress_ms, mut duration_ms) = (0, 0);
        if let Ok(t) = s.GetTimelineProperties() {
            let pos = t.Position().map(|p| p.Duration).unwrap_or(0);
            let end = t.EndTime().map(|p| p.Duration).unwrap_or(0);
            let upd = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            let ahead = if playing && upd > 0 {
                (filetime_now() - upd).max(0)
            } else {
                0
            };
            duration_ms = end / 10_000;
            progress_ms = ((pos + ahead) / 10_000).clamp(0, duration_ms.max(0));
        }

        // The cover only changes with the song: read Apple Music's thumbnail once per song.
        let key = format!("{title}\u{1}{artist}\u{1}{album}");
        if key != self.song_key {
            self.song_key = key;
            self.cover_tries = 0;
            self.cover_at = Some(std::time::Instant::now());
        }
        if let (Some(at), Some(&wait)) = (self.cover_at, COVER_AGAIN.get(self.cover_tries as usize)) {
            if at.elapsed().as_millis() as u64 >= wait {
                self.cover_tries += 1;
                let (a, b, c) = save_cover(&props).unwrap_or_default();
                (self.cover, self.backdrop, self.thumb) = (a, b, c);
            }
        }
        Some(Now {
            repeat: info
                .AutoRepeatMode()
                .ok()
                .and_then(|m| m.Value().ok())
                .map_or(0, |m| m.0),
            playing,
            title,
            artist,
            progress_ms,
            duration_ms,
            shuffle,
            cover: self.cover.clone(),
            backdrop: self.backdrop.clone(),
            thumb: self.thumb.clone(),
        })
    }

    /// Each returns None when Apple Music is not running, else whether Apple Music accepted.
    pub fn play(&mut self) -> Option<bool> {
        self.session()?.TryPlayAsync().ok()?.join().ok()
    }
    pub fn pause(&mut self) -> Option<bool> {
        self.session()?.TryPauseAsync().ok()?.join().ok()
    }
    pub fn next(&mut self) -> Option<bool> {
        self.session()?.TrySkipNextAsync().ok()?.join().ok()
    }
    pub fn prev(&mut self) -> Option<bool> {
        self.session()?.TrySkipPreviousAsync().ok()?.join().ok()
    }
    pub fn set_shuffle(&mut self, on: bool) -> Option<bool> {
        self.session()?
            .TryChangeShuffleActiveAsync(on)
            .ok()?
            .join()
            .ok()
    }
}

/// Windows FILETIME now (100 ns since 1601), the unit SMTC timestamps use.
fn filetime_now() -> i64 {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

/// Writes the song's cover, its background and its small copy under scripts/spotify_phone/covers (the phone's renderer
/// reads only there and keeps pictures by path, hence one set of files per picture, named after its bytes).
fn save_cover(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<(String, String, String)> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMB {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.join().ok()?;
    let mut bytes = vec![0u8; n as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let h = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    });
    let dir = crate::apple::picture_dir();
    let put = |kind: u64, make: &dyn Fn() -> Option<Vec<u8>>| -> Option<String> {
        // the first digit is 0 to 7 for the night picture, 8 higher for the day one (ui.luau `themed`)
        let name = h.wrapping_add(kind & 7) & !(1 << 63) | (kind & 8) << 60;
        let rel = format!("spotify_phone/covers/{name:016x}.jpg");
        let path = dir.join(&rel);
        if !path.is_file() {
            crate::covers::save(&path, &make()?)?;
        }
        Some(rel)
    };
    let cover = put(0, &|| Some(bytes.clone()))?;
    let both = |kind: u64, make: &dyn Fn(bool) -> Option<Vec<u8>>| {
        put(kind | 8, &|| make(true))?;
        put(kind, &|| make(false))
    };
    let backdrop = both(3, &|day| crate::picture::backdrop(&bytes, day).ok()).unwrap_or_default();
    let thumb = both(4, &|day| crate::picture::thumb(&bytes, day).ok()).unwrap_or_default();
    prune(&dir.join("spotify_phone/covers"));
    Some((cover, backdrop, thumb))
}

fn prune(dir: &PathBuf) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.retain(|(_, p)| {
        p.extension().is_some_and(|e| e == "jpg")
            && p.file_stem().is_some_and(|v| {
                v.len() == 16 && v.to_string_lossy().chars().all(|x| x.is_ascii_hexdigit())
            })
    });
    if files.len() <= MAX_COVERS {
        return;
    }
    files.sort();
    for (_, p) in &files[..files.len() - MAX_COVERS] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn app_ids() {
    assert!(matches_app("AppleInc.AppleMusic_win32abc!App"));
    assert!(matches_app("AppleMusic.exe"));
    assert!(matches_app("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"));
    for id in [
        "Spotify.exe",
        "AppleInc.AppleTV_xyz!App",
        "Chromium.3",
        "OtherAppleMusic.exe",
    ] {
        assert!(!matches_app(id));
    }
}
