-- Version 0.8.0: only manual operations. Run against a backup first.
CREATE TABLE IF NOT EXISTS booking_templates (
 id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE,
 kategorie TEXT NOT NULL DEFAULT '', beschreibung TEXT NOT NULL DEFAULT '',
 konto TEXT NOT NULL DEFAULT '', betrag_cent INTEGER NOT NULL DEFAULT 0,
 paypal INTEGER NOT NULL DEFAULT 0, regelmaessig INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS transfer_links (
 id INTEGER PRIMARY KEY,
 outgoing_id INTEGER NOT NULL UNIQUE REFERENCES bookings(id),
 incoming_id INTEGER NOT NULL UNIQUE REFERENCES bookings(id),
 CHECK(outgoing_id <> incoming_id)
);
CREATE TRIGGER IF NOT EXISTS transfer_no_update BEFORE UPDATE ON bookings
WHEN EXISTS(SELECT 1 FROM transfer_links WHERE outgoing_id=OLD.id OR incoming_id=OLD.id)
BEGIN SELECT RAISE(ABORT, 'Umbuchung nur gemeinsam bearbeiten'); END;
CREATE TRIGGER IF NOT EXISTS transfer_no_delete BEFORE DELETE ON bookings
WHEN EXISTS(SELECT 1 FROM transfer_links WHERE outgoing_id=OLD.id OR incoming_id=OLD.id)
BEGIN SELECT RAISE(ABORT, 'Umbuchung nur gemeinsam loeschen'); END;
