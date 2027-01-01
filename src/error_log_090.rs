use rusqlite::Connection;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

pub fn log_path(database: &Path) -> PathBuf {
    database
        .parent()
        .unwrap_or(Path::new("."))
        .join("haushaltsbuch-fehler.log")
}
pub fn record(database: &Path, area: &str, message: &str) -> Result<(), String> {
    let path = log_path(database);
    let now = Connection::open_in_memory()
        .and_then(|conn| {
            conn.query_row("SELECT datetime('now','localtime')", [], |r| {
                r.get::<_, String>(0)
            })
        })
        .unwrap_or_else(|_| "Zeit unbekannt".into());
    // Begrenzung auf etwa 1 MiB, eine vorherige Generation behalten.
    if path
        .metadata()
        .map(|m| m.len() > 1_048_576)
        .unwrap_or(false)
    {
        let old = path.with_extension("log.1");
        if old.exists() {
            fs::remove_file(&old).map_err(|e| e.to_string())?;
        }
        fs::rename(&path, &old).map_err(|e| e.to_string())?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let clean = message.replace(['\r', '\n'], " ");
    writeln!(file, "[{now}] [{area}] {clean}").map_err(|e| e.to_string())
}
pub fn open_log(database: &Path) -> Result<(), String> {
    let path = log_path(database);
    if !path.exists() {
        record(database, "INFO", "Protokoll wurde geoeffnet")?;
    }
    Command::new("notepad.exe")
        .arg(&path)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
