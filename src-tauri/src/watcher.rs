//! Watches clip folders recursively. After changes settle — and new files stop growing,
//! since OBS may still be writing — calls `on_change` so the caller can rescan, at most once
//! every `MIN_GAP`. Only events that can change the clip list are forwarded: `.mp4` files, and
//! extensionless paths (likely folders) being created, removed or renamed, since a whole folder
//! moved in produces only one event. Anything under a trash, system or dot-named folder below a
//! watched root is ignored. Newly created clips are also reported at once to `on_created`
//! (save-time game detection).
use notify::event::{EventKind, ModifyKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// True once the file's size is the same (and > 0) for `checks` consecutive polls.
/// False if the file disappears.
pub fn wait_stable(path: &Path, interval: Duration, checks: u32) -> bool {
    let size = || std::fs::metadata(path).ok().map(|m| m.len());
    let Some(mut prev) = size() else { return false };
    let mut same = 0;
    loop {
        std::thread::sleep(interval);
        let Some(now) = size() else { return false };
        if now == prev && now > 0 {
            same += 1;
            if same >= checks {
                return true;
            }
        } else {
            same = 0;
        }
        prev = now;
    }
}

/// Changes are collected until this much quiet...
const QUIET: Duration = Duration::from_millis(500);
/// ...and rescans are at least this far apart (events in between join the next one).
const MIN_GAP: Duration = Duration::from_secs(2);

/// True for a folder name below a root whose contents never belong in the library.
fn ignored_dir(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.') || name.eq_ignore_ascii_case("$RECYCLE.BIN") || name.eq_ignore_ascii_case("System Volume Information")
}

/// Whether an event of `kind` on `path` (under one of `roots`) can change the clip list.
fn relevant(roots: &[PathBuf], kind: &EventKind, path: &Path) -> bool {
    let structural = matches!(kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_)));
    if !(crate::library::is_mp4(path) || (path.extension().is_none() && structural)) {
        return false;
    }
    // Only the part below the root counts: the library itself may sit under a dotted folder.
    let below = roots.iter().find_map(|r| path.strip_prefix(r).ok()).unwrap_or(Path::new(""));
    !below.components().any(|c| ignored_dir(c.as_os_str()))
}

/// A file created this long ago or less counts as new.
const FRESH: Duration = Duration::from_secs(5);

/// Whether `path` was created just now. Windows reports a file moved in from another folder as
/// a create too, but a move keeps the file's creation time, so an old one means "moved in".
fn freshly_created(path: &Path) -> bool {
    let Ok(created) = std::fs::metadata(path).and_then(|m| m.created()) else { return false };
    // A creation time in the future (clock skew) counts as new.
    std::time::SystemTime::now().duration_since(created).map_or(true, |age| age <= FRESH)
}

pub struct WatchHandle {
    _watcher: notify::RecommendedWatcher,
}

/// Dropping the handle stops watching (and ends the debounce thread).
///
/// `on_created` is called on the notify thread, at once (before any debounce or stability
/// wait), for each `.mp4` path of a **Create** event whose file was created just now — a file
/// renamed or moved in (which keeps its creation time) does not count. It must return quickly.
pub fn watch(
    folders: &[String],
    on_change: impl Fn() + Send + 'static,
    on_created: impl Fn(PathBuf) + Send + 'static,
) -> notify::Result<WatchHandle> {
    use notify::Watcher;
    use std::collections::HashSet;
    use std::sync::mpsc::{self, RecvTimeoutError};

    let roots: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            for p in event.paths {
                if relevant(&roots, &event.kind, &p) {
                    if matches!(event.kind, EventKind::Create(_)) && crate::library::is_mp4(&p) && freshly_created(&p) {
                        on_created(p.clone());
                    }
                    let _ = tx.send(p);
                }
            }
        }
    })?;
    for f in folders {
        let p = Path::new(f);
        if p.is_dir() {
            watcher.watch(p, notify::RecursiveMode::Recursive)?;
        }
    }
    std::thread::spawn(move || {
        let mut last_call: Option<Instant> = None;
        while let Ok(first) = rx.recv() {
            let mut changed: HashSet<PathBuf> = HashSet::from([first]);
            // Debounce: collect until QUIET has passed with no events and MIN_GAP since the last rescan.
            let not_before = last_call.map(|t| t + MIN_GAP);
            loop {
                let gap_left = not_before.map_or(Duration::ZERO, |t| t.saturating_duration_since(Instant::now()));
                match rx.recv_timeout(QUIET.max(gap_left)) {
                    Ok(p) => {
                        changed.insert(p);
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return, // watcher dropped: no rescan
                }
            }
            for p in &changed {
                if crate::library::is_mp4(p) && p.exists() {
                    wait_stable(p, Duration::from_millis(500), 2);
                }
            }
            on_change();
            last_call = Some(Instant::now());
        }
    });
    Ok(WatchHandle { _watcher: watcher })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::{mpsc, Mutex};
    use std::time::Instant;

    #[test]
    fn stability_waits_for_size_to_settle() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("growing.mp4");
        std::fs::write(&p, b"start").unwrap();
        let p2 = p.clone();
        let writer = std::thread::spawn(move || {
            let mut f = std::fs::OpenOptions::new().append(true).open(&p2).unwrap();
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(1200) {
                f.write_all(b"more").unwrap();
                f.flush().unwrap();
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let t = Instant::now();
        assert!(wait_stable(&p, Duration::from_millis(200), 2));
        assert!(t.elapsed() >= Duration::from_millis(1200), "returned after {:?}", t.elapsed());
        writer.join().unwrap();
    }

    #[test]
    fn stability_false_when_deleted() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("gone.mp4");
        std::fs::write(&p, b"x").unwrap();
        let p2 = p.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            std::fs::remove_file(p2).unwrap();
        });
        // A huge `checks` means only deletion can end the wait.
        assert!(!wait_stable(&p, Duration::from_millis(50), 1000));
    }

    #[test]
    fn watcher_emits_on_add_and_remove() {
        let src = tempfile::tempdir().unwrap();
        let fixture = crate::test_support::make_clip(src.path(), "new clip.mp4", 1, 1);
        let watched = tempfile::tempdir().unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let f2 = folders.clone();
        let _h = watch(&folders, move || {
            let names: Vec<String> = crate::library::scan(&f2, &Default::default(), |_| {}).into_iter().map(|c| c.name).collect();
            tx.lock().unwrap().send(names).unwrap();
        }, |_| {})
        .unwrap();
        let dest = watched.path().join("new clip.mp4");
        std::fs::copy(&fixture, &dest).unwrap();
        let wait_for = |want: bool| loop {
            let names = rx.recv_timeout(Duration::from_secs(5)).expect("no library-changed within 5s");
            if names.contains(&"new clip".to_string()) == want {
                break;
            }
        };
        wait_for(true);
        std::fs::remove_file(&dest).unwrap();
        wait_for(false);
    }

    fn wait_for_clip(rx: &mpsc::Receiver<Vec<String>>, name: &str) {
        loop {
            let names = rx.recv_timeout(Duration::from_secs(8)).expect("no library-changed within 8s");
            if names.contains(&name.to_string()) {
                break;
            }
        }
    }

    #[test]
    fn watcher_emits_in_subfolder() {
        let src = tempfile::tempdir().unwrap();
        let fixture = crate::test_support::make_clip(src.path(), "new.mp4", 1, 1);
        let watched = tempfile::tempdir().unwrap();
        let sub = watched.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let f2 = folders.clone();
        let _h = watch(&folders, move || {
            let names: Vec<String> = crate::library::scan(&f2, &Default::default(), |_| {}).into_iter().map(|c| c.name).collect();
            tx.lock().unwrap().send(names).unwrap();
        }, |_| {})
        .unwrap();
        std::fs::copy(&fixture, sub.join("new.mp4")).unwrap();
        wait_for_clip(&rx, "new");
    }

    #[test]
    fn forwards_only_events_that_can_change_the_library() {
        use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
        let roots = vec![PathBuf::from("C:\\.lib\\Clips")]; // dotted parents above the root are fine
        let root = |rel: &str| roots[0].join(rel);
        let (create, remove) = (EventKind::Create(CreateKind::Any), EventKind::Remove(RemoveKind::Any));
        let (modify, rename) = (EventKind::Modify(ModifyKind::Any), EventKind::Modify(ModifyKind::Name(RenameMode::To)));
        assert!(relevant(&roots, &modify, &root("a.mp4")));
        assert!(relevant(&roots, &create, &root("sub\\B.MP4")));
        assert!(relevant(&roots, &create, &root("batch")));
        assert!(relevant(&roots, &remove, &root("batch")));
        assert!(relevant(&roots, &rename, &root("batch")));
        assert!(!relevant(&roots, &modify, &root("batch")), "directory/extensionless modify");
        assert!(!relevant(&roots, &modify, &root("LOCK")));
        assert!(!relevant(&roots, &create, &root("a.mkv")));
        assert!(!relevant(&roots, &create, &root("a.mp4.clipdeck-tmp")));
        assert!(!relevant(&roots, &create, &root("$RECYCLE.BIN\\S-1-5\\$R1.mp4")));
        assert!(!relevant(&roots, &create, &root("$Recycle.Bin")));
        assert!(!relevant(&roots, &create, &root("System Volume Information\\x.mp4")));
        assert!(!relevant(&roots, &create, &root(".cache\\x.mp4")));
        assert!(!relevant(&roots, &create, &root("sub\\.git")));
    }

    #[test]
    fn watcher_ignores_trash_dot_dirs_and_extensionless_writes() {
        let watched = tempfile::tempdir().unwrap();
        let (trash, dot) = (watched.path().join("$RECYCLE.BIN"), watched.path().join(".cache"));
        std::fs::create_dir(&trash).unwrap();
        std::fs::create_dir(&dot).unwrap();
        let lock = watched.path().join("LOCK");
        std::fs::write(&lock, b"x").unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let _h = watch(&folders, move || { let _ = tx.lock().unwrap().send(()); }, |_| {}).unwrap();
        std::fs::write(trash.join("$R1.mp4"), b"x").unwrap();
        std::fs::write(dot.join("x.mp4"), b"x").unwrap();
        std::fs::OpenOptions::new().append(true).open(&lock).unwrap().write_all(b"more").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(2500)).is_err(), "ignored events triggered a rescan");
        // The watcher is still alive: a real clip does trigger one.
        std::fs::write(watched.path().join("real.mp4"), b"x").unwrap();
        rx.recv_timeout(Duration::from_secs(5)).expect("no rescan for a real clip");
    }

    #[test]
    fn watcher_spaces_rescans_at_least_two_seconds_apart() {
        let watched = tempfile::tempdir().unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let _h = watch(&folders, move || { let _ = tx.lock().unwrap().send(Instant::now()); }, |_| {}).unwrap();
        std::fs::write(watched.path().join("a.mp4"), b"x").unwrap();
        let first = rx.recv_timeout(Duration::from_secs(5)).expect("no first rescan");
        std::fs::write(watched.path().join("b.mp4"), b"x").unwrap();
        let second = rx.recv_timeout(Duration::from_secs(8)).expect("no second rescan");
        assert!(second - first >= MIN_GAP, "rescans {:?} apart", second - first);
    }

    #[test]
    fn watcher_on_created_fires_for_create_only() {
        let outside = tempfile::tempdir().unwrap();
        let moved = outside.path().join("moved.mp4");
        std::fs::write(&moved, b"x").unwrap();
        {
            // A clip being moved in was recorded earlier: it keeps that creation time.
            use std::os::windows::fs::FileTimesExt;
            let old = std::time::SystemTime::now() - Duration::from_secs(3600);
            let f = std::fs::OpenOptions::new().write(true).open(&moved).unwrap();
            f.set_times(std::fs::FileTimes::new().set_created(old).set_modified(old)).unwrap();
        }
        // Same volume as `outside` (both in %TEMP%), so the move below is a rename, not a copy.
        let watched = tempfile::tempdir().unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let _h = watch(&folders, || {}, move |p| {
            let _ = tx.lock().unwrap().send(p);
        })
        .unwrap();
        std::fs::rename(&moved, watched.path().join("moved.mp4")).unwrap();
        std::fs::write(watched.path().join("notes.txt"), b"x").unwrap();
        let new = watched.path().join("new.mp4");
        std::fs::write(&new, b"x").unwrap();
        let first = rx.recv_timeout(Duration::from_secs(5)).expect("on_created not called for a new clip");
        assert_eq!(first, new, "only the newly created clip counts");
        assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "on_created fired more than once");
    }

    #[test]
    fn watcher_emits_on_folder_moved_in() {
        let outside = tempfile::tempdir().unwrap();
        let batch = outside.path().join("batch");
        std::fs::create_dir(&batch).unwrap();
        crate::test_support::make_clip(&batch, "a.mp4", 1, 1);
        let watched = tempfile::tempdir().unwrap();
        let folders = vec![watched.path().to_string_lossy().to_string()];
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let f2 = folders.clone();
        let _h = watch(&folders, move || {
            let names: Vec<String> = crate::library::scan(&f2, &Default::default(), |_| {}).into_iter().map(|c| c.name).collect();
            tx.lock().unwrap().send(names).unwrap();
        }, |_| {})
        .unwrap();
        std::fs::rename(&batch, watched.path().join("batch")).unwrap();
        wait_for_clip(&rx, "a");
    }
}
