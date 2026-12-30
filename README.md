# Haushaltsbuch 0.5.0: Buchungsverwaltung

**Bitte zuerst deinen bisherigen Projektordner sichern.** Diese Version ersetzt die Slint-Oberfläche und die Rust-Hauptdatei. Bestehende JSON-/SQLite-Dateien der Python-Version werden **nicht** automatisch importiert oder überschrieben.

## Installation
1. Den Projektordner entpacken und in VSCodium öffnen.
2. Im Terminal `cargo run` ausführen.
3. Cargo kompiliert Slint 1.19.0 und rusqlite. Ein C/C++-Compiler wird für das gebündelte SQLite benötigt.
4. Die SQLite-Datei wird unter `%LOCALAPPDATA%\HaushaltsbuchRust\haushaltsbuch.db` angelegt.
5. Das Build-Verzeichnis ist in `.cargo/config.toml` auf `C:/temp/Haushaltsbuch` gesetzt.

## Funktionen
- Buchungen hinzufügen, bearbeiten und löschen (Löschen mit Sicherheitsabfrage).
- Datum als TT.MM.JJJJ; Betrag als Euro-Wert mit maximal zwei Nachkommastellen.
- Kategorien aus dem bisherigen Haushaltsbuch, Standardkonto Girokonto, PayPal und Regelmäßig.
- Suche nach Kategorie, Beschreibung, Konto und ISO-Datum.
- Persistenz in SQLite, Anzeige der Summen in der Übersicht.
- Hell-/Dunkelmodus.

## Grenzen / nächste Schritte
- Die Datenbank ist **unverschlüsselt**; bitte keine sensiblen Echtdaten ohne entsprechende Schutzmaßnahmen verwenden.
- Noch keine Kontoverwaltung, Anfangssalden, Diagramme, Pivot-Auswertungen, Import/Export, Backup oder Fernet-Kompatibilität.
- Vor produktiver Verwendung unbedingt Sicherungskopien anlegen.
- Die Dashboard-Summen beziehen sich auf **alle** gespeicherten Buchungen, ohne Anfangsbestände.
- Keine Übernahme der alten Python-Datenbank. Für eine Migration benötigen wir eine separate Importfunktion.
- Ein vollständiger Cargo-/Slint-Build konnte in der Erstellungsumgebung nicht ausgeführt werden.
