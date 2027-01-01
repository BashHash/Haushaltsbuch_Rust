use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn check_database(path: &Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if check != "ok" {
        return Err(format!("Integritaetspruefung fehlgeschlagen: {check}"));
    }
    for table in ["bookings", "accounts", "categories", "descriptions"] {
        let found: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
                [table],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if found != 1 {
            return Err(format!("Tabelle fehlt: {table}"));
        }
    }
    Ok(())
}

pub fn save(conn: &Connection, destination: &Path) -> Result<String, String> {
    if destination.exists() {
        return Err("Zieldatei existiert bereits. Bitte anderen Namen waehlen.".into());
    }
    let path = destination.to_str().ok_or("Ungueltiger Dateipfad")?;
    let escaped = path.replace('\'', "''");
    conn.execute_batch(&format!("VACUUM main INTO '{escaped}'"))
        .map_err(|e| e.to_string())?;
    if let Err(e) = check_database(destination) {
        let _ = fs::remove_file(destination);
        return Err(e);
    }
    Ok(format!("Sicherung erstellt: {}", destination.display()))
}

pub fn schedule_restore(database: &Path, source: &Path) -> Result<String, String> {
    check_database(source)?;
    if source == database {
        return Err("Die aktive Datenbank kann nicht als Sicherung gewaehlt werden.".into());
    }
    let parent = database.parent().ok_or("Datenbankordner fehlt")?;
    let staged = parent.join("restore-pending.sqlite");
    let temp = parent.join("restore-pending.tmp");
    if staged.exists() || temp.exists() {
        return Err("Es ist bereits eine Wiederherstellung vorgemerkt.".into());
    }
    fs::copy(source, &temp).map_err(|e| e.to_string())?;
    if let Err(e) = check_database(&temp) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    fs::rename(&temp, &staged).map_err(|e| e.to_string())?;
    Ok(
        "Sicherung geprueft. Haushaltsbuch beenden und erneut starten, um sie wiederherzustellen."
            .into(),
    )
}

pub fn apply_pending(database: &Path) -> Result<(), String> {
    let parent = database.parent().ok_or("Datenbankordner fehlt")?;
    let pending = parent.join("restore-pending.sqlite");
    if !pending.exists() {
        return Ok(());
    }
    check_database(&pending)?;
    // Vorhandene Rueckfallsicherungen niemals ueberschreiben.
    let rollback = (0..10000)
        .map(|n| {
            if n == 0 {
                parent.join("haushaltsbuch-vor-wiederherstellung.db")
            } else {
                parent.join(format!("haushaltsbuch-vor-wiederherstellung-{n:04}.db"))
            }
        })
        .find(|candidate| !candidate.exists())
        .ok_or("Zu viele vorhandene Rueckfallsicherungen")?;
    // A running second instance or an uncheckpointed WAL must not be overwritten.
    for suffix in ["-wal", "-shm", "-journal"] {
        let sidecar = PathBuf::from(format!("{}{}", database.display(), suffix));
        if sidecar.exists() {
            return Err(format!(
                "Datenbank-Zusatzdatei vorhanden: {}. Wiederherstellung abgebrochen.",
                sidecar.display()
            ));
        }
    }
    if database.exists() {
        fs::rename(database, &rollback).map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(&pending, database) {
        if rollback.exists() {
            let _ = fs::rename(&rollback, database);
        }
        return Err(format!("Wiederherstellung fehlgeschlagen: {e}"));
    }
    Ok(())
}

// Automatische Sicherungen: hoechstens eine pro lokalem Kalendertag.
// Die Einstellung ist eine eigene Datei und wird bei einer DB-Wiederherstellung nicht ueberschrieben.
fn auto_setting(database: &Path) -> PathBuf {
    database
        .parent()
        .unwrap_or(Path::new("."))
        .join("auto-backup-enabled.txt")
}
pub fn auto_enabled(database: &Path) -> bool {
    match fs::read_to_string(auto_setting(database)) {
        Ok(value) => value.trim() != "0",
        Err(_) => true,
    }
}
pub fn set_auto_enabled(database: &Path, enabled: bool) -> Result<(), String> {
    fs::write(auto_setting(database), if enabled { "1" } else { "0" }).map_err(|e| e.to_string())
}
pub fn auto_backup_on_start(conn: &Connection, database: &Path) -> Result<String, String> {
    if !auto_enabled(database) {
        return Ok("Automatische Sicherung deaktiviert.".into());
    }
    let today: String = conn
        .query_row("SELECT date('now','localtime')", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let dir = database
        .parent()
        .ok_or("Datenbankordner fehlt")?
        .join("Backups");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(format!("haushaltsbuch-auto-{today}.db"));
    if target.exists() {
        check_database(&target)?;
        return Ok(format!("Heutige Sicherung vorhanden: {}", target.display()));
    }
    save(conn, &target)?;
    // Nur eindeutig benannte automatische Sicherungen verwalten.
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| {
                        n.starts_with("haushaltsbuch-auto-")
                            && n.ends_with(".db")
                            && n.len() == "haushaltsbuch-auto-YYYY-MM-DD.db".len()
                    })
                    .unwrap_or(false)
        })
        .collect();
    files.sort();
    let to_delete = files.len().saturating_sub(30);
    for old in files.iter().take(to_delete) {
        fs::remove_file(old).map_err(|e| e.to_string())?;
    }
    Ok(format!(
        "Automatische Sicherung erstellt: {}",
        target.display()
    ))
}

// Read-only integrity checks for the currently opened database.
pub fn check_live_integrity(conn: &Connection) -> Result<String, String> {
    let mut stmt = conn
        .prepare("PRAGMA integrity_check")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut issues = Vec::new();
    for row in rows {
        issues.push(row.map_err(|e| e.to_string())?);
    }
    if issues.len() != 1 || issues[0] != "ok" {
        return Err(format!(
            "Datenbankintegritaet fehlerhaft: {}",
            issues.join("; ")
        ));
    }
    let mut fk = conn
        .prepare("PRAGMA foreign_key_check")
        .map_err(|e| e.to_string())?;
    let mut fkrows = fk.query([]).map_err(|e| e.to_string())?;
    if fkrows.next().map_err(|e| e.to_string())?.is_some() {
        return Err("Fremdschluessel-Verletzung gefunden.".into());
    }
    Ok("Integritaetspruefung erfolgreich: Datenbank und Fremdschluessel in Ordnung.".into())
}
