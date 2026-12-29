# Haushaltsbuch 0.1.0 – Rust + Slint

Dies ist ein **Oberflächen-Prototyp**, kein vollständiges Haushaltsbuch. Es werden **keine erfundenen Buchungen** angezeigt. Die Kennzahlen sind noch statisch auf 0,00 € gesetzt.

## Windows starten

1. Rust über https://rustup.rs installieren (aktuelle stabile Version, mindestens Rust 1.95).
2. Falls erforderlich: Visual Studio Build Tools mit „Desktopentwicklung mit C++“ installieren.
3. Den entpackten Projektordner in PowerShell öffnen.
4. `cargo run` ausführen. Beim ersten Mal lädt Cargo die Abhängigkeiten.
5. Für eine optimierte EXE: `cargo build --release` (Ausgabe unter `target/release/haushaltsbuch.exe`).

## Bereits bedienbar

- Navigation zwischen Dashboard, Buchungen, Auswertungen, Konten und Einstellungen.
- Umschalten des Farbschemas (Grundfläche und Überschriften; Karten sind vorerst hell).
- Suchfeld als UI-Element (noch ohne Datenfilter).

## Noch nicht implementiert

- Buchungen, Berechnungen, Diagramme, SQLite/JSON, Fernet-Kompatibilität, Import/Export, Sicherungen.
- Android-Build. Die Architektur kann später dafür erweitert werden.

## Technischer Hinweis

Die Anwendung verwendet Slint 1.19.0. Ein vollständiger Cargo-Build wurde in der Erstellungsumgebung nicht ausgeführt; bitte beim ersten Start kompilieren. Rückmeldungen zu Compilerfehlern können wir gezielt beheben.

Dokumentation: https://docs.slint.dev/
