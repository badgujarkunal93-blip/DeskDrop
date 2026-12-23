use crate::{
    library::{Entry, Library},
    native,
};
use anyhow::Result;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender},
    time::Duration,
};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Recent, FOLDERID_Screenshots};

pub enum Event {
    Files(Vec<PathBuf>, i32),
    Clipboard,
    Toggle,
    Pin(PathBuf),
    Remove(PathBuf),
    Error(String),
    Stop,
}
fn subscribe(dir: &Path, kind: i32, tx: Sender<Event>) -> Result<RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        let _ = tx.send(match e {
            Ok(e) if e.kind.is_access() => return,
            Ok(e) => Event::Files(e.paths, kind),
            Err(e) => Event::Error(e.to_string()),
        });
    })?;
    w.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(w)
}
fn ingest(db: &Library, path: &Path, kind: i32) -> Result<()> {
    if kind == 4 {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
        {
            return Ok(());
        }
        let Ok(target) = native::recent_target(path) else {
            return Ok(());
        };
        if crate::library::candidate(&target) && target.is_file() {
            db.add(&target, 3)?;
            db.touch(
                &target,
                path.metadata()?
                    .modified()?
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_millis() as i64,
            )?;
        }
    } else if crate::library::candidate(path) {
        if path.try_exists()? {
            db.add(path, kind)?
        } else {
            db.remove(path)?
        }
    }
    Ok(())
}
pub fn worker(
    home: PathBuf,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    mut publish: impl FnMut(Vec<Entry>, bool, String),
) -> Result<()> {
    std::fs::create_dir_all(&home)?;
    unsafe {
        windows::Win32::System::Ole::OleInitialize(None)?;
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { windows::Win32::System::Ole::OleUninitialize() }
        }
    }
    let _com = Apartment;
    let db = Library::open(&home.join("library.sqlite"))?;
    let flag = home.join("clipboard.enabled");
    let mut enabled = flag.exists();
    let mut watchers = vec![];
    let mut status = String::new();
    for (id, k) in [
        (FOLDERID_Screenshots, 1),
        (FOLDERID_Downloads, 2),
        (FOLDERID_Recent, 4),
    ] {
        let scan = (|| -> Result<()> {
            let dir = native::known(&id)?;
            if !dir.exists() {
                std::fs::create_dir_all(&dir)?;
            }
            match subscribe(&dir, k, tx.clone()) {
                Ok(w) => watchers.push(w),
                Err(e) => status = e.to_string(),
            }
            let mut paths: Vec<_> = std::fs::read_dir(dir)?
                .flatten()
                .filter(|f| k == 4 || crate::library::candidate(&f.path()))
                .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
                .collect();
            paths.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
            for (_, p) in paths.into_iter().take(if k == 4 { 100 } else { 40 }) {
                if let Err(e) = ingest(&db, &p, k) {
                    status = e.to_string();
                }
            }
            Ok(())
        })();
        if let Err(e) = scan {
            status = e.to_string();
        }
    }
    for row in db.list()? {
        if matches!(row.path.try_exists(), Ok(false)) {
            db.remove(&row.path)?
        }
    }
    publish(db.cards(&home)?, enabled, status);
    while let Ok(first) = rx.recv() {
        let mut error = String::new();
        if matches!(first, Event::Files(..)) {
            std::thread::sleep(Duration::from_millis(70))
        }
        let mut changed = false;
        for mut event in std::iter::once(first).chain(rx.try_iter().take(255)) {
            if matches!(event, Event::Stop) {
                return Ok(());
            }
            let result = (|| -> Result<()> {
                if matches!(event, Event::Clipboard) {
                    if !enabled {
                        return Ok(());
                    }
                    let Some(next) = native::clipboard(&home.join("Captures"), &db)? else {
                        return Ok(());
                    };
                    event = next;
                }
                changed = true;
                match event {
                    Event::Files(paths, k) => {
                        for path in paths {
                            ingest(&db, &path, k)?
                        }
                    }
                    Event::Toggle => {
                        if enabled {
                            std::fs::remove_file(&flag)?
                        } else {
                            std::fs::write(&flag, [])?
                        }
                        enabled = !enabled
                    }
                    Event::Pin(p) => db.pin(&p)?,
                    Event::Remove(p) => db.remove(&p)?,
                    Event::Error(s) => anyhow::bail!("{s}"),
                    _ => (),
                }
                Ok(())
            })();
            if let Err(e) = result {
                error = e.to_string()
            }
        }
        if changed || !error.is_empty() {
            publish(db.cards(&home)?, enabled, error)
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_file_notification() {
        let dir = std::env::temp_dir().join(format!("dropdock-watch-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let w = subscribe(&dir, 2, tx).unwrap();
        let file = dir.join("test.txt");
        std::fs::write(&file, b"test").unwrap();
        assert!(
            matches!(rx.recv_timeout(Duration::from_secs(5)),Ok(Event::Files(v,2)) if v.contains(&file))
        );
        drop(w);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap()
    }
}
