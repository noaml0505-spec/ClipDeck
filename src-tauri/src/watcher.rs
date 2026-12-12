//! Watches clip folders (non-recursive). After changes settle — and new files stop growing,
//! since OBS may still be writing — calls `on_change` so the caller can rescan.
use std::path::Path;
use std::time::Duration;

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

pub struct WatchHandle {
    _watcher: notify::RecommendedWatcher,
}

/// Dropping the handle stops watching (and ends the debounce thread).
pub fn watch(folders: &[String], on_change: impl Fn() + Send + 'static) -> notify::Result<WatchHandle> {
    use notify::Watcher;
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::mpsc;

    let (tx, rx) = mpsc::channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            for p in event.paths {
                if crate::library::is_mp4(&p) {
                    let _ = tx.send(p);
                }
            }
        }
    })?;
    for f in folders {
        let p = Path::new(f);
        if p.is_dir() {
            watcher.watch(p, notify::RecursiveMode::NonRecursive)?;
        }
    }
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut changed: HashSet<PathBuf> = HashSet::from([first]);
            // Debounce: collect until 500 ms of quiet.
            while let Ok(p) = rx.recv_timeout(Duration::from_millis(500)) {
                changed.insert(p);
            }
            for p in &changed {
                if p.exists() {
                    wait_stable(p, Duration::from_millis(500), 2);
                }
            }
            on_change();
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
            let names: Vec<String> = crate::library::scan(&f2, &mut Default::default(), |_| {}).into_iter().map(|c| c.name).collect();
            tx.lock().unwrap().send(names).unwrap();
        })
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
}
