//! Whole song lists. LibraryReader.exe scrolls through the list in Apple Music and prints it piece by piece, which takes
//! most of a minute for a big library. So it runs on a thread of its own, the pieces show as they come, and the finished
//! list is kept on disk: next time it is there at once and only read again when its length changed or on Sync.
use crate::emit;
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering::*},
        Mutex,
    },
};

/// The running read: a newer one, or a song being started (it needs the same window), ends it.
static RUN: AtomicU64 = AtomicU64::new(0);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);
static NOW: Mutex<Option<Job>> = Mutex::new(None);

#[derive(Clone, PartialEq)]
pub struct Job {
    kind: String,
    id: String,
    fresh: bool, // read again even when the kept list has the right length
    sync: bool,  // asked for with Sync: reports its progress there
}

fn helper() -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(crate::apple::scripts_dir().join("LibraryReader.exe"));
    c.creation_flags(0x08000000).stdin(Stdio::null());
    c
}
fn dir() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("AppleMusicVI")
            .join("lists2"), // 2: rows have an album, a favorite mark, a date and an id made of them
    )
}
fn file(job: &Job) -> Option<PathBuf> {
    if job.kind == "current" {
        return None; // whatever page is open: never kept
    }
    Some(dir()?.join(format!(
        "{}-{:016x}.json",
        job.kind,
        crate::smtc::fnv(&job.id)
    )))
}
fn kept(job: &Job) -> Option<(u64, Vec<Value>)> {
    let j: Value = serde_json::from_slice(&std::fs::read(file(job)?).ok()?).ok()?;
    let rows = j["rows"].as_array()?.clone();
    (!rows.is_empty()).then_some((j["total"].as_u64()?, rows))
}
/// The kept library, as Apple Music has it.
pub fn library() -> Option<Vec<Value>> {
    kept(&whole_library()).map(|(_, rows)| rows)
}
fn whole_library() -> Job {
    Job {
        kind: "library".into(),
        id: String::new(),
        fresh: false,
        sync: false,
    }
}
/// A song was added, removed or made a favorite: the kept library follows, so it need not be read again.
pub fn marked(is: impl Fn(&Value) -> bool, library: bool, favorite: bool, new: Option<Value>) {
    let job = whole_library();
    let Some((mut total, mut rows)) = kept(&job) else {
        return;
    };
    let was = rows.iter().position(is);
    match (was, library) {
        (Some(i), true) => rows[i]["fav"] = json!(favorite),
        (Some(i), false) => {
            rows.remove(i);
            total -= 1;
        }
        (None, true) => {
            let Some(mut row) = new else { return };
            row["added"] = json!("9999-12-31T00:00"); // the newest, until the list is read again
            rows.push(row);
            total += 1;
        }
        (None, false) => return,
    }
    keep(&job, total, &rows);
}
fn keep(job: &Job, total: u64, rows: &[Value]) {
    if job.kind == "library" {
        crate::library::learn(rows);
    }
    if let Some(f) = file(job) {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let _ = crate::covers::save(&f, json!({"total":total,"rows":rows}).to_string().as_bytes());
    }
}

/// "The Song" sorts and is found under S, as Apple Music does; names that start with no letter come last.
fn sort_key(name: &str) -> (bool, String) {
    let s = name.to_lowercase();
    let s = ["the ", "a ", "an "]
        .iter()
        .find_map(|a| s.strip_prefix(a))
        .unwrap_or(&s);
    let s = s.trim_start_matches(|c: char| !c.is_alphanumeric());
    (
        !s.chars().next().is_some_and(|c| c.is_ascii_lowercase()),
        s.to_owned(),
    )
}

fn show(job: &Job, rows: &[Value], total: u64, done: bool) {
    let mut rows = rows.to_vec();
    if job.kind == "library" {
        rows.sort_by_cached_key(|r| sort_key(r["name"].as_str().unwrap_or("")));
    }
    crate::covers::attach(&mut rows);
    emit(
        "apple:list",
        &json!({"kind":job.kind,"id":job.id,"items":rows,"total":total,"done":done}).to_string(),
    );
}

/// Ends the running read. Returns it, to go on with after a song was started.
pub fn cancel() -> Option<Job> {
    RUN.fetch_add(1, SeqCst);
    if let Some(mut c) = CHILD.lock().ok().and_then(|mut c| c.take()) {
        let _ = c.kill();
        let _ = c.wait();
    }
    NOW.lock().ok().and_then(|mut n| n.take())
}

pub fn load(kind: &str, id: &str) {
    let fresh = kind.ends_with('!');
    start(Job {
        kind: kind.trim_end_matches('!').into(),
        id: id.into(),
        fresh,
        sync: false,
    });
}
/// Reads the library again and forgets the kept playlists, which are then read again when opened.
pub fn sync() {
    if let Some(d) = dir().and_then(|d| std::fs::read_dir(d).ok()) {
        for f in d.flatten() {
            if f.file_name().to_string_lossy().starts_with("playlist-") {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    start(Job {
        kind: "library".into(),
        id: String::new(),
        fresh: true,
        sync: true,
    });
}
pub fn start(job: Job) {
    // the same library read is already running for Sync: its result shows there too
    let reading = CHILD.lock().is_ok_and(|c| c.is_some());
    if let Ok(mut n) = NOW.lock() {
        if let Some(now) = n
            .as_mut()
            .filter(|n| reading && n.kind == job.kind && n.id == job.id)
        {
            if job.sync || now.sync {
                now.sync = true;
                drop(n);
                if let Some((total, rows)) = kept(&job) {
                    show(&job, &rows, total, true);
                }
                return;
            }
        }
    }
    cancel();
    let run = RUN.load(SeqCst);
    if let Ok(mut n) = NOW.lock() {
        *n = Some(job.clone());
    }
    crate::spawn(move || {
        let r = read(&job, run);
        if RUN.load(SeqCst) != run {
            return;
        }
        if let Ok(mut n) = NOW.lock() {
            n.take();
        }
        if let Err(msg) = r {
            crate::log(&format!("list {}: {msg}", job.kind));
            emit("apple:error", &json!({"message":msg}).to_string());
            emit("apple:sync", &json!({"text":""}).to_string());
        }
    });
}

fn read(job: &Job, run: u64) -> Result<(), &'static str> {
    let old = || RUN.load(SeqCst) != run || crate::STOP.load(Acquire);
    let is_sync = || {
        job.sync
            || NOW
                .lock()
                .is_ok_and(|n| n.as_ref().is_some_and(|n| n.sync))
    };
    let have = kept(job);
    if let Some((total, rows)) = have.as_ref().filter(|_| !job.fresh || job.sync) {
        show(job, rows, *total, true);
        if !job.fresh {
            let out = helper()
                .args(["count", &job.kind, &job.id])
                .output()
                .map_err(|_| "LibraryReader.exe missing")?;
            let n = serde_json::from_slice::<Value>(&out.stdout)
                .ok()
                .and_then(|j| j["total"].as_u64());
            // no answer (Apple Music closed): the kept list is what there is
            if n.is_none_or(|n| n == *total) {
                return Ok(());
            }
        }
        if old() {
            return Ok(());
        }
    }
    let quiet = have.is_some() && (!job.fresh || job.sync);
    let mut child = helper()
        .args(["all", &job.kind, &job.id])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "LibraryReader.exe missing")?;
    let out = child.stdout.take().ok_or("Could not read Apple Music")?;
    if let Ok(mut c) = CHILD.lock() {
        *c = Some(child);
    }
    if old() {
        cancel_child();
        return Ok(());
    }
    let began = std::time::Instant::now();
    let (mut rows, mut total, mut end) = (Vec::<Value>::new(), 0, false);
    let (mut pieces, mut next) = (0, 1);
    for line in BufReader::new(out).lines() {
        let Ok(line) = line else { break };
        if old() {
            return Ok(());
        }
        let Ok(mut j) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        total = j["total"].as_u64().unwrap_or(0);
        end = j["end"] == json!(true);
        if let Some(r) = j["rows"].as_array_mut() {
            rows.append(r);
        }
        pieces += 1;
        // a growing list goes to the screen at wider and wider steps: each time it goes there as a whole
        if !quiet && !end && pieces >= next && !rows.is_empty() {
            next = pieces + 1 + pieces / 3;
            show(job, &rows, total, false);
        }
        if is_sync() {
            emit(
                "apple:sync",
                &json!({"text":format!("Syncing {} of {total}", rows.len())}).to_string(),
            );
        }
    }
    let code = CHILD
        .lock()
        .ok()
        .and_then(|mut c| c.take())
        .and_then(|mut c| c.wait().ok())
        .and_then(|s| s.code());
    if old() {
        return Ok(());
    }
    if !end || rows.is_empty() {
        return Err(crate::catalog::reason(code));
    }
    crate::log(&format!(
        "list {}: {} songs of {total} entries read in {} s",
        job.kind,
        rows.len(),
        began.elapsed().as_secs()
    ));
    keep(job, total, &rows);
    show(job, &rows, total, true);
    if is_sync() {
        emit(
            "apple:sync",
            &json!({"text":format!("Up to date: {} songs", rows.len())}).to_string(),
        );
    }
    Ok(())
}
fn cancel_child() {
    if let Some(mut c) = CHILD.lock().ok().and_then(|mut c| c.take()) {
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[test]
fn sorts_as_apple_music_does() {
    let mut v = vec!["99 Problems", "The Zoo", "apple", "A Boy", "(Ball)", "An Echo"];
    v.sort_by_cached_key(|n| sort_key(n));
    assert_eq!(v, ["apple", "(Ball)", "A Boy", "An Echo", "The Zoo", "99 Problems"]);
}
