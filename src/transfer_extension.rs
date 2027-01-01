use calamine::{open_workbook_auto, Reader};
use rusqlite::{params, Connection};
use rust_xlsxwriter::Workbook;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
struct Booking {
    datum: String,
    kategorie: String,
    beschreibung: String,
    konto: String,
    betrag_cent: i64,
    paypal: i64,
    regelmaessig: i64,
}
#[derive(Clone, Serialize, Deserialize)]
struct Account {
    name: String,
    opening_cent: i64,
}
#[derive(Serialize, Deserialize)]
struct FullExport {
    format: String,
    version: u32,
    bookings: Vec<Booking>,
    accounts: Vec<Account>,
    categories: Vec<String>,
    descriptions: Vec<String>,
}
fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
fn db_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("HaushaltsbuchRust").join("haushaltsbuch.db")
}
fn read_bookings(db: &Connection) -> Result<Vec<Booking>, String> {
    let mut stmt=db.prepare("SELECT datum,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig FROM bookings ORDER BY datum,id").map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Booking {
                datum: r.get(0)?,
                kategorie: r.get(1)?,
                beschreibung: r.get(2)?,
                konto: r.get(3)?,
                betrag_cent: r.get(4)?,
                paypal: r.get(5)?,
                regelmaessig: r.get(6)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn read_accounts(db: &Connection) -> Result<Vec<Account>, String> {
    let mut stmt = db
        .prepare("SELECT name,opening_cent FROM accounts ORDER BY name")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Account {
                name: r.get(0)?,
                opening_cent: r.get(1)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn read_names(db: &Connection, table: &str) -> Result<Vec<String>, String> {
    let sql = match table {
        "categories" => "SELECT name FROM categories ORDER BY name",
        "descriptions" => "SELECT name FROM descriptions ORDER BY name",
        _ => return Err("Unbekannte Tabelle".into()),
    };
    let mut stmt = db.prepare(sql).map_err(err)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn full(db: &Connection) -> Result<FullExport, String> {
    Ok(FullExport {
        format: "HaushaltsbuchRust".into(),
        version: 2,
        bookings: read_bookings(db)?,
        accounts: read_accounts(db)?,
        categories: read_names(db, "categories")?,
        descriptions: read_names(db, "descriptions")?,
    })
}
fn csv_export(path: &Path, data: &[Booking]) -> Result<(), String> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(false)
        .from_path(path)
        .map_err(err)?;
    w.write_record([
        "datum",
        "kategorie",
        "beschreibung",
        "konto",
        "betrag_cent",
        "paypal",
        "regelmaessig",
    ])
    .map_err(err)?;
    for b in data {
        w.serialize(b).map_err(err)?;
    }
    w.flush().map_err(err)
}
fn xlsx_export(path: &Path, data: &FullExport) -> Result<(), String> {
    let mut w = Workbook::new();
    {
        let sh = w.add_worksheet();
        sh.set_name("Buchungen").map_err(err)?;
        let headers = [
            "datum",
            "kategorie",
            "beschreibung",
            "konto",
            "betrag_cent",
            "paypal",
            "regelmaessig",
        ];
        for (col, h) in headers.iter().enumerate() {
            sh.write_string(0, col as u16, *h).map_err(err)?;
        }
        for (i, b) in data.bookings.iter().enumerate() {
            let r = (i + 1) as u32;
            for (c, v) in [&b.datum, &b.kategorie, &b.beschreibung, &b.konto]
                .iter()
                .enumerate()
            {
                sh.write_string(r, c as u16, *v).map_err(err)?;
            }
            for (c, v) in [b.betrag_cent, b.paypal, b.regelmaessig].iter().enumerate() {
                sh.write_number(r, (c + 4) as u16, *v as f64).map_err(err)?;
            }
        }
    }
    {
        let sh = w.add_worksheet();
        sh.set_name("Konten").map_err(err)?;
        sh.write_string(0, 0, "name").map_err(err)?;
        sh.write_string(0, 1, "opening_cent").map_err(err)?;
        for (i, a) in data.accounts.iter().enumerate() {
            sh.write_string((i + 1) as u32, 0, &a.name).map_err(err)?;
            sh.write_number((i + 1) as u32, 1, a.opening_cent as f64)
                .map_err(err)?;
        }
    }
    for (name, items) in [
        ("Kategorien", &data.categories),
        ("Beschreibungen", &data.descriptions),
    ] {
        let sh = w.add_worksheet();
        sh.set_name(name).map_err(err)?;
        sh.write_string(0, 0, "name").map_err(err)?;
        for (i, v) in items.iter().enumerate() {
            sh.write_string((i + 1) as u32, 0, v).map_err(err)?;
        }
    }
    w.save(path).map_err(err)
}
fn validate_date(s: &str) -> bool {
    let p: Vec<_> = s.split('-').collect();
    if p.len() != 3 || p[0].len() != 4 || p[1].len() != 2 || p[2].len() != 2 {
        return false;
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        p[0].parse::<i32>(),
        p[1].parse::<u32>(),
        p[2].parse::<u32>(),
    ) else {
        return false;
    };
    if !(1900..=2200).contains(&y) || !(1..=12).contains(&m) {
        return false;
    }
    let leap = y % 400 == 0 || (y % 4 == 0 && y % 100 != 0);
    let max = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    d >= 1 && d <= max
}
fn valid(b: &Booking) -> bool {
    validate_date(&b.datum)
        && !b.kategorie.trim().is_empty()
        && !b.konto.trim().is_empty()
        && [0, 1].contains(&b.paypal)
        && [0, 1].contains(&b.regelmaessig)
}
fn csv_import(path: &Path) -> Result<Vec<Booking>, String> {
    let raw = fs::read_to_string(path).map_err(err)?;
    let header = raw.lines().next().unwrap_or("");
    let delimiter = if header.contains(';') { b';' } else { b',' };
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .from_reader(raw.as_bytes());
    reader
        .deserialize::<Booking>()
        .map(|r| r.map_err(err))
        .collect()
}
fn xlsx_import(path: &Path) -> Result<Vec<Booking>, String> {
    let mut book = open_workbook_auto(path).map_err(err)?;
    let range = book.worksheet_range("Buchungen").map_err(err)?;
    let mut rows = range.rows();
    let heads = rows
        .next()
        .ok_or("Leeres Excel-Blatt")?
        .iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>();
    let expected = [
        "datum",
        "kategorie",
        "beschreibung",
        "konto",
        "betrag_cent",
        "paypal",
        "regelmaessig",
    ];
    let idx = expected
        .iter()
        .map(|h| {
            heads
                .iter()
                .position(|x| x == h)
                .ok_or_else(|| format!("Excel-Spalte fehlt: {h}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for row in rows {
        if row.iter().all(|x| x.to_string().is_empty()) {
            continue;
        }
        let v = idx
            .iter()
            .map(|i| row.get(*i).map(|x| x.to_string()).unwrap_or_default())
            .collect::<Vec<_>>();
        let n = |i: usize| -> Result<i64, String> {
            if let Ok(x) = v[i].parse::<i64>() {
                Ok(x)
            } else {
                v[i].parse::<f64>().map(|x| x as i64).map_err(err)
            }
        };
        out.push(Booking {
            datum: v[0].clone(),
            kategorie: v[1].clone(),
            beschreibung: v[2].clone(),
            konto: v[3].clone(),
            betrag_cent: n(4)?,
            paypal: n(5)?,
            regelmaessig: n(6)?,
        });
    }
    Ok(out)
}
fn read_import(path: &Path) -> Result<(Vec<Booking>, Option<FullExport>), String> {
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "csv" => Ok((csv_import(path)?, None)),
        "xlsx" => Ok((xlsx_import(path)?, None)),
        "json" => {
            let raw = fs::read(path).map_err(err)?;
            let value: serde_json::Value = serde_json::from_slice(&raw).map_err(err)?;
            if value.get("format").and_then(|v| v.as_str()) == Some("HaushaltsbuchRust")
                && value.get("version").and_then(|v| v.as_u64()) == Some(2)
            {
                let all: FullExport = serde_json::from_value(value).map_err(err)?;
                Ok((all.bookings.clone(), Some(all)))
            } else if value.is_array() {
                Ok((serde_json::from_value(value).map_err(err)?, None))
            } else {
                let rows = value
                    .get("bookings")
                    .or_else(|| value.get("buchungen"))
                    .ok_or("Keine Buchungen im JSON")?;
                Ok((serde_json::from_value(rows.clone()).map_err(err)?, None))
            }
        }
        _ => Err("Nur CSV, JSON und XLSX".into()),
    }
}
fn backup(db: &Connection, path: &Path) -> Result<PathBuf, String> {
    let mut i = 0;
    let out = loop {
        let candidate = path.with_extension(format!("backup-{i}.db"));
        if !candidate.exists() {
            break candidate;
        }
        i += 1;
    };
    // VACUUM INTO produces a consistent SQLite snapshot, including active WAL content.
    db.execute("VACUUM INTO ?1", params![out.to_string_lossy().to_string()])
        .map_err(err)?;
    Ok(out)
}
pub fn run(action: &str, path: &str, apply: bool) -> Result<String, String> {
    let file = Path::new(path.trim());
    if path.trim().is_empty() {
        return Err("Bitte Datei auswaehlen.".into());
    }
    let ext = file
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["csv", "json", "xlsx"].contains(&ext.as_str()) {
        return Err("Dateiformat muss CSV, JSON oder XLSX sein".into());
    }
    let dbpath = db_path();
    let mut db = Connection::open(&dbpath).map_err(err)?;
    if action == "export" {
        if file.exists() {
            return Err("Zieldatei existiert bereits; kein Ueberschreiben".into());
        }
        let data = full(&db)?;
        match ext.as_str() {
            "json" => {
                fs::write(file, serde_json::to_vec_pretty(&data).map_err(err)?).map_err(err)?
            }
            "csv" => csv_export(file, &data.bookings)?,
            "xlsx" => xlsx_export(file, &data)?,
            _ => unreachable!(),
        };
        return Ok(format!(
            "{} Buchungen exportiert. JSON/XLSX enthalten auch Konten und Listen.",
            data.bookings.len()
        ));
    }
    if action != "import" {
        return Err("Unbekannte Aktion".into());
    }
    let (rows, full_import) = read_import(file)?;
    if rows.iter().any(|b| !valid(b)) {
        return Err("Import enthaelt ungueltige Buchungen".into());
    }
    let existing: HashSet<_> = read_bookings(&db)?.into_iter().collect();
    let mut seen = existing.clone();
    let mut additions = Vec::new();
    let mut duplicates = 0;
    for b in rows {
        if seen.insert(b.clone()) {
            additions.push(b);
        } else {
            duplicates += 1;
        }
    }
    let existing_accounts: HashSet<_> = read_accounts(&db)?.into_iter().map(|a| a.name).collect();
    let incoming_accounts: HashSet<_> = full_import
        .as_ref()
        .map(|a| a.accounts.iter().map(|x| x.name.clone()).collect())
        .unwrap_or_default();
    let unknown = additions
        .iter()
        .map(|b| b.konto.clone())
        .filter(|a| !existing_accounts.contains(a) && !incoming_accounts.contains(a))
        .collect::<HashSet<_>>();
    if !unknown.is_empty() {
        return Err(format!("Unbekannte Konten: {:?}", unknown));
    }
    let message = format!(
        "Vorschau: {} neue Buchungen, {} Dubletten{}",
        additions.len(),
        duplicates,
        if full_import.is_some() {
            ", inklusive Konten und Listen (bestehende Werte bleiben erhalten)"
        } else {
            ""
        }
    );
    if !apply {
        return Ok(message);
    }
    let saved = backup(&db, &dbpath)?;
    let tx = db.transaction().map_err(err)?;
    if let Some(full) = full_import {
        for a in full.accounts {
            tx.execute(
                "INSERT OR IGNORE INTO accounts(name,opening_cent) VALUES(?1,?2)",
                params![a.name, a.opening_cent],
            )
            .map_err(err)?;
        }
        for name in full.categories {
            tx.execute("INSERT OR IGNORE INTO categories(name) VALUES(?1)", [name])
                .map_err(err)?;
        }
        for name in full.descriptions {
            tx.execute(
                "INSERT OR IGNORE INTO descriptions(name) VALUES(?1)",
                [name],
            )
            .map_err(err)?;
        }
    }
    for b in additions.iter() {
        tx.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![b.datum,b.kategorie,b.beschreibung,b.konto,b.betrag_cent,b.paypal,b.regelmaessig]).map_err(err)?;
    }
    tx.commit().map_err(err)?;
    Ok(format!(
        "{} Buchungen importiert; Sicherung: {}. Bitte neu starten.",
        additions.len(),
        saved.display()
    ))
}
pub fn choose(import: bool) -> Option<String> {
    let dialog = rfd::FileDialog::new().add_filter("Haushaltsbuch", &["json", "csv", "xlsx"]);
    let path = if import {
        dialog.pick_file()
    } else {
        dialog.set_file_name("haushaltsbuch.json").save_file()
    };
    path.map(|p| p.to_string_lossy().to_string())
}
