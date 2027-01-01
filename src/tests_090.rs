use rusqlite::{params, Connection};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, path::PathBuf};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("haushaltsbuch-test-{}-{}", std::process::id(), id));
        fs::create_dir(&path).expect("Testverzeichnis erstellen");
        Self(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn database(conn: &Connection) {
    conn.execute_batch(
        "
        CREATE TABLE bookings (
            id INTEGER PRIMARY KEY,
            datum TEXT NOT NULL,
            kategorie TEXT NOT NULL,
            beschreibung TEXT NOT NULL,
            konto TEXT NOT NULL,
            betrag_cent INTEGER NOT NULL,
            paypal INTEGER NOT NULL DEFAULT 0,
            regelmaessig INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE accounts (
            name TEXT PRIMARY KEY,
            opening_cent INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE categories (
            name TEXT PRIMARY KEY
        );

        CREATE TABLE descriptions (
            name TEXT PRIMARY KEY
        );
        ",
    )
    .unwrap();
}
#[test]
fn booking_create_update_delete() {
    let conn = Connection::open_in_memory().unwrap();
    database(&conn);
    conn.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent) VALUES(?1,?2,?3,?4,?5)",params!["2026-01-02","Lebensmittel","Test","Giro",-1250]).unwrap();
    let id = conn.last_insert_rowid();
    conn.execute(
        "UPDATE bookings SET betrag_cent=?1 WHERE id=?2",
        params![-1500, id],
    )
    .unwrap();
    let cents: i64 = conn
        .query_row("SELECT betrag_cent FROM bookings WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(cents, -1500);
    conn.execute("DELETE FROM bookings WHERE id=?1", [id])
        .unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}
#[test]
fn paired_transfer_transaction_is_atomic() {
    let mut conn = Connection::open_in_memory().unwrap();
    database(&conn);
    {
        let tx = conn.transaction().unwrap();
        for (account, cents) in [("Giro", -5000), ("Sparen", 5000)] {
            tx.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent) VALUES('2026-01-02','Umbuchung','Test',?1,?2)",params![account,cents]).unwrap();
        }
        tx.commit().unwrap();
    }
    let (count, sum): (i64, i64) = conn
        .query_row("SELECT COUNT(*),SUM(betrag_cent) FROM bookings", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((count, sum), (2, 0));
    {
        let tx = conn.transaction().unwrap();
        tx.execute("DELETE FROM bookings", []).unwrap();
        tx.commit().unwrap();
    }
    assert_eq!(
        conn.query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn backup_and_restore_roundtrip() {
    let dir = Sandbox::new();
    let active = dir.file("active.db");
    let backup = dir.file("backup.db");
    {
        let conn = Connection::open(&active).unwrap();
        database(&conn);
        conn.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent) VALUES('2026-01-02','Test','Original','Giro',100)",[]).unwrap();
        super::backup_090::save(&conn, &backup).unwrap();
    }
    {
        let conn = Connection::open(&active).unwrap();
        conn.execute("INSERT INTO bookings(datum,kategorie,beschreibung,konto,betrag_cent) VALUES('2026-01-03','Test','Spaeter','Giro',200)",[]).unwrap();
    }
    super::backup_090::schedule_restore(&active, &backup).unwrap();
    super::backup_090::apply_pending(&active).unwrap();
    let conn = Connection::open(&active).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM bookings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
}
#[test]
fn integrity_check_clean_database() {
    let conn = Connection::open_in_memory().unwrap();
    database(&conn);
    assert!(super::backup_090::check_live_integrity(&conn).is_ok());
}
