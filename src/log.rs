//! Writes to error.log next to the settings.
use crate::{settings::folder_path, win::local_time};
use std::io::Write;

pub fn log(message: &str) {
    // Logging must never stop the app, so every problem is ignored.
    let _ = std::fs::create_dir_all(folder_path());
    let path = folder_path().join("error.log");
    // Stop at 1 MB so a repeating error cannot fill the disk.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000) {
        return;
    }
    let t = local_time();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = write!(
            file,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {message}\r\n",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        );
    }
}
