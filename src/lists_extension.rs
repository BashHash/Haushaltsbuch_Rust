use crate::MainWindow;
use rusqlite::{params, Connection};
use slint::{ModelRc, SharedString, VecModel};

const DEFAULT_CATEGORIES: &[&str] = &[
    "Abhebung",
    "Auto",
    "Bank",
    "Darlehen",
    "Dienstleistung",
    "Einkaufen",
    "Gehalt",
    "Internetshop",
    "Medien",
    "Mitgliedsbeitrag",
    "Spende",
    "Telefon",
    "Urlaub",
    "Versicherung",
    "Wohnen",
    "Sonstiges",
];
const DEFAULT_DESCRIPTIONS: &[&str] = &[
    "Arzt xyz",
    "Bank xyz",
    "Bus/Bahn",
    "Darlehen 12345",
    "Gebühren",
    "Kartenpreis",
    "Kontoabschluss",
    "Kreditkarte",
    "Mautgebühr",
    "Rundfunkgebühr",
    "Taxi",
    "Tankstelle xyz",
    "Umbuchung",
    "Versicherung xyz",
];

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS categories (name TEXT PRIMARY KEY NOT NULL); CREATE TABLE IF NOT EXISTS descriptions (name TEXT PRIMARY KEY NOT NULL); CREATE TABLE IF NOT EXISTS app_migrations (name TEXT PRIMARY KEY NOT NULL);")?;
    let done: i64 = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM app_migrations WHERE name='lists_v04')",
        [],
        |r| r.get(0),
    )?;
    if done == 0 {
        for value in DEFAULT_CATEGORIES {
            tx.execute(
                "INSERT OR IGNORE INTO categories(name) VALUES (?1)",
                [value],
            )?;
        }
        for value in DEFAULT_DESCRIPTIONS {
            tx.execute(
                "INSERT OR IGNORE INTO descriptions(name) VALUES (?1)",
                [value],
            )?;
        }
        tx.execute("INSERT OR IGNORE INTO categories(name) SELECT DISTINCT kategorie FROM bookings WHERE trim(kategorie)<>''",[])?;
        tx.execute("INSERT OR IGNORE INTO descriptions(name) SELECT DISTINCT beschreibung FROM bookings WHERE trim(beschreibung)<>''",[])?;
        tx.execute("INSERT INTO app_migrations(name) VALUES ('lists_v04')", [])?;
    }
    tx.commit()
}

fn table(kind: &str) -> Result<(&'static str, &'static str), String> {
    match kind {
        "category" => Ok(("categories", "kategorie")),
        "description" => Ok(("descriptions", "beschreibung")),
        _ => Err("Unbekannter Listentyp.".into()),
    }
}

pub fn refresh(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    fn names(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<SharedString>> {
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| r.map(SharedString::from)).collect()
    }
    let cats = names(
        conn,
        "SELECT name FROM categories ORDER BY name COLLATE NOCASE",
    )?;
    let desc = names(
        conn,
        "SELECT name FROM descriptions ORDER BY name COLLATE NOCASE",
    )?;
    ui.set_category_names(ModelRc::new(VecModel::from(cats)));
    ui.set_description_names(ModelRc::new(VecModel::from(desc)));
    Ok(())
}

pub fn save(conn: &mut Connection, kind: &str, old: &str, new: &str) -> Result<(), String> {
    let (table, col) = table(kind)?;
    let new = new.trim();
    if new.is_empty() || new.chars().count() > 120 {
        return Err("Name muss 1 bis 120 Zeichen lang sein.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if old.is_empty() {
        tx.execute(&format!("INSERT INTO {table}(name) VALUES (?1)"), [new])
            .map_err(|e| format!("Eintrag bereits vorhanden oder ungültig: {e}"))?;
    } else {
        let changed = tx
            .execute(
                &format!("UPDATE {table} SET name=?1 WHERE name=?2"),
                params![new, old],
            )
            .map_err(|e| format!("Umbenennen fehlgeschlagen: {e}"))?;
        if changed == 0 {
            return Err("Eintrag nicht gefunden.".into());
        }
        if old != new {
            tx.execute(
                &format!("UPDATE bookings SET {col}=?1 WHERE {col}=?2"),
                params![new, old],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn delete(conn: &Connection, kind: &str, name: &str) -> Result<(), String> {
    let (table, col) = table(kind)?;
    let count: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM bookings WHERE {col}=?1"),
            [name],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if count > 0 {
        return Err(
            "Dieser Eintrag wird in Buchungen verwendet und kann nicht gelöscht werden.".into(),
        );
    }
    conn.execute(&format!("DELETE FROM {table} WHERE name=?1"), [name])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn category_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM categories WHERE name=?1)",
        [name],
        |r| r.get::<_, i64>(0),
    )? != 0)
}
