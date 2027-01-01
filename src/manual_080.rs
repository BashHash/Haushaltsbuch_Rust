// Haushaltsbuch 0.8.0: manual transfer and template persistence.
use rusqlite::{params, Connection, Result};

pub fn migrate(conn: &Connection) -> Result<()> {
    conn.execute_batch(include_str!("haushaltsbuch_080.sql"))
}

pub fn create_transfer(
    conn: &Connection,
    date: &str,
    source: &str,
    target: &str,
    amount_cent: i64,
    description: &str,
) -> Result<()> {
    if source.trim().is_empty() || target.trim().is_empty() || source == target || amount_cent <= 0
    {
        return Err(rusqlite::Error::InvalidParameterName(
            "Ungueltige Umbuchung".into(),
        ));
    }
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM accounts WHERE name IN (?1, ?2)",
        params![source, target],
        |r| r.get(0),
    )?;
    if exists != 2 {
        return Err(rusqlite::Error::InvalidParameterName("Konto fehlt".into()));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig) VALUES(?1,'Umbuchung',?2,?3,?4,0,0)",
        params![date, description, source, -amount_cent])?;
    let outgoing = tx.last_insert_rowid();
    tx.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig) VALUES(?1,'Umbuchung',?2,?3,?4,0,0)",
        params![date, description, target, amount_cent])?;
    let incoming = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO transfer_links(outgoing_id,incoming_id) VALUES(?1,?2)",
        params![outgoing, incoming],
    )?;
    tx.commit()
}

pub fn delete_transfer(conn: &Connection, transfer_id: i64) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    let (outgoing, incoming): (i64, i64) = tx.query_row(
        "SELECT outgoing_id,incoming_id FROM transfer_links WHERE id=?1",
        [transfer_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    tx.execute("DELETE FROM transfer_links WHERE id=?1", [transfer_id])?;
    tx.execute(
        "DELETE FROM bookings WHERE id IN (?1,?2)",
        params![outgoing, incoming],
    )?;
    tx.commit()
}

#[allow(clippy::too_many_arguments)]
pub fn save_template(
    conn: &Connection,
    name: &str,
    category: &str,
    description: &str,
    account: &str,
    amount_cent: i64,
    paypal: bool,
    regular: bool,
) -> Result<()> {
    if name.trim().is_empty() {
        return Err(rusqlite::Error::InvalidParameterName(
            "Vorlagenname fehlt".into(),
        ));
    }
    conn.execute("INSERT INTO booking_templates(name,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig)
      VALUES(?1,?2,?3,?4,?5,?6,?7)
      ON CONFLICT(name) DO UPDATE SET kategorie=excluded.kategorie,beschreibung=excluded.beschreibung,
      konto=excluded.konto,betrag_cent=excluded.betrag_cent,paypal=excluded.paypal,regelmaessig=excluded.regelmaessig",
      params![name,category,description,account,amount_cent,paypal as i32,regular as i32])?;
    Ok(())
}
