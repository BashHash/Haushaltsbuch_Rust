use crate::{format_cents, parse_cents, AccountRow, MainWindow};
use rusqlite::{params, Connection};
use slint::{ModelRc, SharedString, VecModel};

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS accounts (name TEXT PRIMARY KEY NOT NULL, opening_cent INTEGER NOT NULL DEFAULT 0);")?;
    tx.execute(
        "INSERT OR IGNORE INTO accounts(name,opening_cent) VALUES ('Girokonto',0)",
        [],
    )?;
    tx.execute("INSERT OR IGNORE INTO accounts(name,opening_cent) SELECT DISTINCT konto,0 FROM bookings WHERE trim(konto)<>''",[])?;
    tx.commit()
}

pub fn refresh(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt=conn.prepare("SELECT a.name,a.opening_cent,COALESCE(SUM(b.betrag_cent),0) FROM accounts a LEFT JOIN bookings b ON b.konto=a.name GROUP BY a.name,a.opening_cent ORDER BY a.name COLLATE NOCASE")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut items = Vec::new();
    let mut names = Vec::new();
    let mut total = 0_i64;
    for row in rows {
        let (name, opening, movements) = row?;
        let balance = opening.checked_add(movements).unwrap_or(0);
        total = total.saturating_add(balance);
        names.push(SharedString::from(name.as_str()));
        items.push(AccountRow {
            name: name.into(),
            opening: format_cents(opening).into(),
            balance: format_cents(balance).into(),
        });
    }
    ui.set_accounts(ModelRc::new(VecModel::from(items)));
    ui.set_account_names(ModelRc::new(VecModel::from(names)));
    ui.set_balance_text(format_cents(total).into());
    Ok(())
}

pub fn exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM accounts WHERE name=?1)",
        [name],
        |r| r.get::<_, i64>(0),
    )? != 0)
}

pub fn save(conn: &mut Connection, old: &str, name: &str, amount: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err("Kontoname muss 1 bis 120 Zeichen lang sein.".into());
    }
    let cents = parse_cents(amount)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if old.is_empty() {
        tx.execute(
            "INSERT INTO accounts(name,opening_cent) VALUES (?1,?2)",
            params![name, cents],
        )
        .map_err(|e| format!("Konto konnte nicht angelegt werden: {e}"))?;
    } else {
        if old != name
            && tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM accounts WHERE name=?1)",
                    [name],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(|e| e.to_string())?
                != 0
        {
            return Err("Ein Konto mit diesem Namen existiert bereits.".into());
        }
        let changed = tx
            .execute(
                "UPDATE accounts SET name=?1,opening_cent=?2 WHERE name=?3",
                params![name, cents, old],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Konto nicht gefunden.".into());
        }
        if old != name {
            tx.execute(
                "UPDATE bookings SET konto=?1 WHERE konto=?2",
                params![name, old],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn delete(conn: &Connection, name: &str) -> Result<(), String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM bookings WHERE konto=?1",
            [name],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if count > 0 {
        return Err("Konto hat Buchungen und kann nicht gelöscht werden.".into());
    }
    let accounts: i64 = conn
        .query_row("SELECT COUNT(*) FROM accounts", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if accounts <= 1 {
        return Err("Das letzte Konto darf nicht gelöscht werden.".into());
    }
    conn.execute("DELETE FROM accounts WHERE name=?1", [name])
        .map_err(|e| e.to_string())?;
    Ok(())
}
