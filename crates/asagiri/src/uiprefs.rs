//! The window's settings file (`ui.json`): read, written whole and in turn,
//! so that the window, `asagiri update --when-away` in another process and
//! the window's own threads never lose one another's change. Threads here
//! take turns on a lock, processes on the OS's lock on the file beside it
//! (`ui.json.lock`).
//!
//! Shared with asagiri-win (`#[path]`), so it uses std and serde_json only.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{json, Value};

/// This process's turn on the settings file (see [`settings_lock_or_here`]).
static SETTINGS: Mutex<()> = Mutex::new(());

/// A turn on the settings file: other threads here and other processes
/// wait until it is dropped. Fields drop in order: the OS's lock first,
/// then this process's.
pub struct Held {
    _file: Option<std::fs::File>,
    _here: MutexGuard<'static, ()>,
}

/// Taken while the settings file at `path` is read and written again. The
/// window's settings writes (theme, language, the update card's answers)
/// keep working where the OS's lock can't be had, as they did before there
/// was one: in turn with this process's threads only. The error comes back
/// the first time only, for the window to log once.
pub fn settings_lock_or_here(path: &Path) -> (Held, Option<io::Error>) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let here = SETTINGS.lock().unwrap_or_else(PoisonError::into_inner);
    match file_lock(path) {
        Ok(f) => (Held { _file: Some(f), _here: here }, None),
        Err(e) => (Held { _file: None, _here: here }, (!SAID.swap(true, Ordering::Relaxed)).then_some(e)),
    }
}

/// The OS's lock on `ui.json.lock`, held until the file is closed.
fn file_lock(path: &Path) -> io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path.with_extension("json.lock"))?;
    f.lock()?;
    Ok(f)
}

/// The settings file as it is: an empty object when there is none yet. A
/// file that is there but cannot be read, or is not a JSON object, is an
/// error, so nothing overwrites it.
pub fn read(path: &Path) -> io::Result<Value> {
    match std::fs::read(path) {
        Ok(b) => match serde_json::from_slice::<Value>(&b) {
            Ok(v) if v.is_object() => Ok(v),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "the settings file is not a JSON object")),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

/// Written whole, through a file of its own beside it (named for this
/// process and write, so two writers never share one), then put in place.
/// Hold [`settings_lock_or_here`] around the read and this write.
pub fn write(path: &Path, p: &Value) -> io::Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("json.{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let done = std::fs::write(&tmp, p.to_string()).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("asagiri-uiprefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("ui.json")
    }

    /// Writers in turn on the OS's lock (each thread here with its own
    /// handle on the lock file, as two processes have): every change is
    /// kept, and no write leaves a temporary file behind.
    #[test]
    fn two_writers_keep_each_others_changes() {
        let path = tmp("writers");
        std::fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for _ in 0..25 {
                        let _turn = file_lock(&path).expect("the lock file");
                        let mut p = read(&path).unwrap();
                        p["n"] = (p["n"].as_u64().unwrap_or(0) + 1).into();
                        p[format!("w{i}")] = true.into();
                        write(&path, &p).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let p = read(&path).unwrap();
        assert_eq!(p["n"], 200, "a write was lost");
        assert_eq!(p["theme"], "light");
        assert!((0..8).all(|i| p[format!("w{i}")] == true));
        let left: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".tmp")).collect();
        assert!(left.is_empty(), "left behind: {left:?}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// No OS lock (here: something that isn't a file where the lock file
    /// goes): the window's settings still save, as before there was a lock,
    /// and the window hears why once.
    #[test]
    fn without_the_os_lock_settings_still_save_and_say_so_once() {
        let path = tmp("nolock");
        std::fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        std::fs::create_dir_all(path.with_extension("json.lock")).unwrap();
        let (held, said) = settings_lock_or_here(&path);
        assert!(said.is_some(), "the window is told the first time");
        let mut p = read(&path).unwrap();
        p["theme"] = "dark".into();
        write(&path, &p).unwrap();
        drop(held);
        assert_eq!(read(&path).unwrap()["theme"], "dark", "the window's setting saved");
        let (_held, said) = settings_lock_or_here(&path);
        assert!(said.is_none(), "and only once");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A file that is not a settings object is an error, never overwritten.
    #[test]
    fn a_file_that_is_not_settings_is_an_error() {
        let path = tmp("notjson");
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read(&path).unwrap(), json!({}), "no file yet is no settings");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
