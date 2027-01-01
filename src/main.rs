#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod error_log_090;
#[cfg(test)]
mod tests_090;

use rusqlite::{params, Connection};
use slint::{ModelRc, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

mod accounts_extension;
mod backup_090;
mod chart_extension;
mod lists_extension;
mod manual_080;
mod pivot_extension;
mod transfer_extension;
slint::include_modules!();

fn database_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("HaushaltsbuchRust").join("haushaltsbuch.db")
}

fn parse_date(s: &str) -> Result<String, String> {
    let s = s.trim();
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return Err("Datum bitte als TT.MM.JJJJ eingeben.".into());
    }
    let (d, m, y) = (
        parts[0].parse::<u32>(),
        parts[1].parse::<u32>(),
        parts[2].parse::<i32>(),
    );
    if let (Ok(d), Ok(m), Ok(y)) = (d, m, y) {
        if (1..=12).contains(&m) && (1900..=2200).contains(&y) {
            let max = match m {
                2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            if (1..=max).contains(&d) {
                return Ok(format!("{y:04}-{m:02}-{d:02}"));
            }
        }
    }
    Err("Ungültiges Datum.".into())
}
fn display_date(s: &str) -> String {
    let v: Vec<&str> = s.split('-').collect();
    if v.len() == 3 {
        format!("{}.{}.{}", v[2], v[1], v[0])
    } else {
        s.into()
    }
}
fn parse_cents(s: &str) -> Result<i64, String> {
    let s = s.trim().replace([' ', '€'], "");
    let s = if s.contains(',') {
        s.replace('.', "").replace(',', ".")
    } else {
        s
    };
    let negative = s.starts_with('-');
    let s = s.trim_start_matches(['-', '+']);
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 2 || parts[0].is_empty() || !parts[0].chars().all(|c| c.is_ascii_digit()) {
        return Err("Betrag bitte als Zahl eingeben, z. B. -12,50.".into());
    }
    let euros = parts[0].parse::<i64>().map_err(|_| "Betrag zu groß.")?;
    let cents = if parts.len() == 2 {
        let frac = parts[1];
        if frac.is_empty() || frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) {
            return Err("Maximal zwei Nachkommastellen erlaubt.".into());
        }
        format!("{frac:0<2}")
            .parse::<i64>()
            .map_err(|_| "Ungültiger Betrag.")?
    } else {
        0
    };
    let sum = euros
        .checked_mul(100)
        .and_then(|n| n.checked_add(cents))
        .ok_or("Betrag zu groß.")?;
    Ok(if negative { -sum } else { sum })
}
fn format_cents(c: i64) -> String {
    let abs = (c as i128).abs();
    let euros = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in euros.chars().enumerate() {
        if i > 0 && (euros.len() - i) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }
    format!(
        "{}{grouped},{:02} €",
        if c < 0 { "-" } else { "" },
        abs % 100
    )
}

// Datumsfilter: TT-MM-JJJJ (auch TT.MM.JJJJ akzeptiert).
// Ungueltige Eingaben werden nicht als Filter verwendet.
fn parse_filter_date(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        return None;
    }
    parse_date(&value.trim().replace('-', ".")).ok()
}
fn parse_optional_filter_amount(s: &str) -> Option<i64> {
    if s.trim().is_empty() {
        None
    } else {
        parse_cents(s).ok()
    }
}
fn load(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let search = ui.get_search_text().to_string().to_lowercase();
    let mut stmt = conn.prepare("SELECT id, datum, kategorie, beschreibung, konto, betrag_cent, paypal, regelmaessig FROM bookings ORDER BY datum DESC, id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let from = parse_filter_date(&ui.get_booking_filter_from());
    let to = parse_filter_date(&ui.get_booking_filter_to());
    let min = parse_optional_filter_amount(&ui.get_booking_filter_min());
    let max = parse_optional_filter_amount(&ui.get_booking_filter_max());
    let category = ui.get_booking_filter_category().to_string();
    let account = ui.get_booking_filter_account().to_string();
    let mut items = Vec::new();
    for row in rows {
        let (id, date, cat, desc, acc, cents, paypal, regular) = row?;
        if !search.is_empty()
            && !format!("{cat} {desc} {acc} {date}")
                .to_lowercase()
                .contains(&search)
        {
            continue;
        }
        if let Some(ref start) = from {
            if date.as_str() < start.as_str() {
                continue;
            }
        }
        if let Some(ref end) = to {
            if date.as_str() > end.as_str() {
                continue;
            }
        }
        if let Some(n) = min {
            if cents < n {
                continue;
            }
        }
        if let Some(n) = max {
            if cents > n {
                continue;
            }
        }
        if !category.is_empty() && category != "Alle Kategorien" && cat != category {
            continue;
        }
        if !account.is_empty() && account != "Alle Konten" && acc != account {
            continue;
        }
        items.push(BookingRow {
            id: id as i32,
            date: display_date(&date).into(),
            category: cat.into(),
            description: desc.into(),
            account: acc.into(),
            amount: format_cents(cents).into(),
            paypal: paypal != 0,
            regular: regular != 0,
        });
    }
    match ui.get_booking_sort().as_str() {
        "Betrag aufsteigend" => items.sort_by_key(|b| parse_cents(b.amount.as_str()).unwrap_or(0)),
        "Betrag absteigend" => items.sort_by_key(|b| -parse_cents(b.amount.as_str()).unwrap_or(0)),
        "Kategorie" => items.sort_by(|a, b| a.category.cmp(&b.category)),
        "Datum aufsteigend" => items.reverse(),
        _ => {}
    }
    ui.set_bookings(ModelRc::new(VecModel::from(items)));
    let (income,expenses):(i64,i64)=conn.query_row("SELECT COALESCE(SUM(CASE WHEN betrag_cent > 0 THEN betrag_cent ELSE 0 END),0), COALESCE(SUM(CASE WHEN betrag_cent < 0 THEN -betrag_cent ELSE 0 END),0) FROM bookings",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    ui.set_income_text(format_cents(income).into());
    ui.set_expense_text(format_cents(expenses).into());
    accounts_extension::refresh(ui, conn)?;
    lists_extension::refresh(ui, conn)?;
    pivot_extension::refresh(ui, conn)?;
    chart_extension::refresh(ui, conn)?;
    refresh_manual_transfers(ui, conn)?;
    Ok(())
}

fn refresh_manual_transfers(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt=conn.prepare("SELECT t.id,b.datum,b.konto,c.konto,-b.betrag_cent,b.beschreibung FROM transfer_links t JOIN bookings b ON b.id=t.outgoing_id JOIN bookings c ON c.id=t.incoming_id ORDER BY b.datum DESC,t.id DESC")?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ManualTransferRow {
                id: row.get::<_, i64>(0)? as i32,
                date: display_date(&row.get::<_, String>(1)?).into(),
                source: row.get::<_, String>(2)?.into(),
                target: row.get::<_, String>(3)?.into(),
                amount: format_cents(row.get::<_, i64>(4)?).into(),
                description: row.get::<_, String>(5)?.into(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ui.set_manual_transfer_rows(ModelRc::new(VecModel::from(rows)));
    Ok(())
}
fn refresh_templates(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("SELECT name FROM booking_templates ORDER BY name")?;
    let names = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ui.set_manual_template_names(ModelRc::new(VecModel::from(
        names
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    )));
    Ok(())
}
const MONTHS_DE: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];
fn month_days(year: i32, month: i32) -> i32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) {
                29
            } else {
                28
            }
        }
        _ => 31,
    }
}
fn weekday_monday_zero(year: i32, month: i32, day: i32) -> i32 {
    let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let sunday_zero = (y + y / 4 - y / 100 + y / 400 + offsets[(month - 1) as usize] + day) % 7;
    (sunday_zero + 6) % 7
}
fn refresh_german_calendar(ui: &MainWindow) {
    let year = ui.get_german_calendar_year();
    let month = ui.get_german_calendar_month();
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return;
    }
    let offset = weekday_monday_zero(year, month, 1);
    let count = month_days(year, month);
    let mut weeks = Vec::new();
    for w in 0..6 {
        let mut days = Vec::new();
        for d in 0..7 {
            let number = w * 7 + d - offset + 1;
            let valid = number >= 1 && number <= count;
            days.push(GermanCalendarDay {
                day: if valid { number } else { 0 },
                label: if valid {
                    number.to_string().into()
                } else {
                    " ".into()
                },
                valid,
            });
        }
        weeks.push(GermanCalendarWeek {
            days: ModelRc::new(VecModel::from(days)),
        });
    }
    ui.set_german_calendar_heading(format!("{} {}", MONTHS_DE[(month - 1) as usize], year).into());
    ui.set_german_calendar_weeks(ModelRc::new(VecModel::from(weeks)));
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = database_path();
    std::fs::create_dir_all(path.parent().ok_or("Ungültiger Datenbankpfad")?)?;
    backup_090::apply_pending(&path).map_err(|e| format!("Wiederherstellung: {e}"))?;
    let mut conn = Connection::open(&path)?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS bookings (id INTEGER PRIMARY KEY AUTOINCREMENT, datum TEXT NOT NULL, kategorie TEXT NOT NULL, beschreibung TEXT NOT NULL, konto TEXT NOT NULL, betrag_cent INTEGER NOT NULL, paypal INTEGER NOT NULL, regelmaessig INTEGER NOT NULL);")?;
    accounts_extension::migrate(&mut conn)?;
    lists_extension::migrate(&mut conn)?;
    manual_080::migrate(&conn)?;
    let auto_backup_message = backup_090::auto_backup_on_start(&conn, &path).unwrap_or_else(|e| {
        let _ = error_log_090::record(&path, "BACKUP", &e);
        format!("Automatische Sicherung fehlgeschlagen: {e}")
    });
    let db = Rc::new(RefCell::new(conn));
    let ui = MainWindow::new()?;
    ui.set_status_text(format!("Datenbank: {}", path.display()).into());
    load(&ui, &db.borrow())?;
    ui.set_backup_auto_enabled(backup_090::auto_enabled(&path));
    ui.set_backup_auto_status(auto_backup_message.into());

    let weak = ui.as_weak();
    let db_save = db.clone();
    ui.on_save_booking(move |date:SharedString,cat:SharedString,desc:SharedString,acc:SharedString,amount:SharedString,paypal,regular,id| {
        let Some(ui)=weak.upgrade() else {return};
        let result=(|| -> Result<(),String> {
            let date=parse_date(&date)?;
            let cents=parse_cents(&amount)?;
            if cat.trim().is_empty() || acc.trim().is_empty() {return Err("Kategorie und Konto dürfen nicht leer sein.".into());}
            if desc.len()>120 || acc.len()>120 {return Err("Text zu lang (max. 120 Zeichen).".into());}
            let conn=db_save.borrow();
            if !lists_extension::category_exists(&conn,cat.as_str()).map_err(|e|e.to_string())? {
                return Err("Bitte eine vorhandene Kategorie auswählen.".into());
            }
            if !accounts_extension::exists(&conn, acc.as_str()).map_err(|e|e.to_string())? {
                return Err("Bitte ein vorhandenes Konto auswählen.".into());
            }
            if id<0 { conn.execute("INSERT INTO bookings (datum,kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig) VALUES (?1,?2,?3,?4,?5,?6,?7)",params![date,cat.as_str(),desc.as_str(),acc.as_str(),cents,paypal as i32,regular as i32]).map_err(|e|e.to_string())?; }
            else {conn.execute("UPDATE bookings SET datum=?1,kategorie=?2,beschreibung=?3,konto=?4,betrag_cent=?5,paypal=?6,regelmaessig=?7 WHERE id=?8",params![date,cat.as_str(),desc.as_str(),acc.as_str(),cents,paypal as i32,regular as i32,id]).map_err(|e|e.to_string())?;}
            load(&ui,&conn).map_err(|e|e.to_string())?;
            Ok(())
        })();
        match result { Ok(())=>{
            if ui.get_booking_save_next() && id<0 {
                ui.set_form_description("".into());
                ui.set_form_amount("".into());
                ui.set_form_paypal(false);
                ui.set_form_regular(false);
                ui.set_editing_id(-1);
                ui.set_status_text("Buchung gespeichert. Nächste Buchung eingeben.".into());
            } else {
                ui.set_form_open(false);
                ui.set_status_text("Buchung gespeichert.".into());
            }
            ui.set_booking_save_next(false);
        },Err(e)=>{ui.set_booking_save_next(false);ui.set_status_text(format!("Fehler: {e}").into());} }
    });
    let weak = ui.as_weak();
    let db_del = db.clone();
    ui.on_delete_booking(move |id| {
        let Some(ui) = weak.upgrade() else { return };
        let conn = db_del.borrow();
        match conn.execute("DELETE FROM bookings WHERE id=?1", params![id]) {
            Ok(_) => match load(&ui, &conn) {
                Ok(()) => ui.set_status_text("Buchung gelöscht.".into()),
                Err(e) => ui.set_status_text(format!("Fehler: {e}").into()),
            },
            Err(e) => ui.set_status_text(format!("Fehler: {e}").into()),
        }
    });
    let weak = ui.as_weak();
    let db_filter = db.clone();
    ui.on_refresh_bookings(move |_| {
        let Some(ui) = weak.upgrade() else { return };
        let from = ui.get_booking_filter_from();
        let to = ui.get_booking_filter_to();
        for (label, value) in [("Von", from.as_str()), ("Bis", to.as_str())] {
            if !value.trim().is_empty() && parse_filter_date(value).is_none() {
                ui.set_status_text(
                    format!("Ungültiges {}-Datum: Bitte TT-MM-JJJJ eingeben.", label).into(),
                );
                return;
            }
        }
        if let (Some(start), Some(end)) = (parse_filter_date(&from), parse_filter_date(&to)) {
            if start > end {
                ui.set_status_text("Von-Datum liegt nach Bis-Datum.".into());
                return;
            }
        }
        for (label, value) in [
            ("Mindestbetrag", ui.get_booking_filter_min()),
            ("Höchstbetrag", ui.get_booking_filter_max()),
        ] {
            if !value.trim().is_empty() && parse_cents(value.as_str()).is_err() {
                ui.set_status_text(format!("Ungültiger {}.", label).into());
                return;
            }
        }
        if let (Ok(min), Ok(max)) = (
            parse_cents(&ui.get_booking_filter_min()),
            parse_cents(&ui.get_booking_filter_max()),
        ) {
            if min > max {
                ui.set_status_text("Mindestbetrag liegt über Höchstbetrag.".into());
                return;
            }
        }
        ui.invoke_booking_clear_selection();
        match load(&ui, &db_filter.borrow()) {
            Ok(()) => ui.set_status_text("Buchungsfilter aktualisiert.".into()),
            Err(e) => ui.set_status_text(format!("Fehler: {e}").into()),
        }
    });
    let weak = ui.as_weak();
    let db_acc = db.clone();
    ui.on_save_account(move |old, name, opening| {
        let Some(ui) = weak.upgrade() else { return };
        let result = accounts_extension::save(
            &mut db_acc.borrow_mut(),
            old.as_str(),
            name.as_str(),
            opening.as_str(),
        );
        match result {
            Ok(()) => match load(&ui, &db_acc.borrow()) {
                Ok(()) => {
                    ui.set_account_form_open(false);
                    ui.set_account_error("".into());
                    ui.set_status_text("Konto gespeichert.".into());
                }
                Err(e) => ui.set_account_error(format!("Fehler: {e}").into()),
            },
            Err(e) => ui.set_account_error(e.into()),
        }
    });
    let weak = ui.as_weak();
    let db_remove = db.clone();
    ui.on_remove_account(move |name| {
        let Some(ui) = weak.upgrade() else { return };
        let conn = db_remove.borrow();
        match accounts_extension::delete(&conn, name.as_str()) {
            Ok(()) => match load(&ui, &conn) {
                Ok(()) => ui.set_account_error("Konto gelöscht.".into()),
                Err(e) => ui.set_account_error(format!("Fehler: {e}").into()),
            },
            Err(e) => ui.set_account_error(e.into()),
        }
    });
    let weak = ui.as_weak();
    let db_lists = db.clone();
    ui.on_save_list_entry(move |kind, old, name| {
        let Some(ui) = weak.upgrade() else { return };
        let result = lists_extension::save(
            &mut db_lists.borrow_mut(),
            kind.as_str(),
            old.as_str(),
            name.as_str(),
        );
        match result {
            Ok(()) => match load(&ui, &db_lists.borrow()) {
                Ok(()) => {
                    ui.set_list_dialog_open(false);
                    ui.set_list_error("".into());
                    ui.set_status_text("Eintrag gespeichert.".into());
                }
                Err(e) => ui.set_list_error(format!("Fehler: {e}").into()),
            },
            Err(e) => ui.set_list_error(e.into()),
        }
    });
    let weak = ui.as_weak();
    let db_lists_delete = db.clone();
    ui.on_delete_list_entry(move |kind, name| {
        let Some(ui) = weak.upgrade() else { return };
        let conn = db_lists_delete.borrow();
        match lists_extension::delete(&conn, kind.as_str(), name.as_str()) {
            Ok(()) => match load(&ui, &conn) {
                Ok(()) => ui.set_list_error("Eintrag gelöscht.".into()),
                Err(e) => ui.set_list_error(format!("Fehler: {e}").into()),
            },
            Err(e) => ui.set_list_error(e.into()),
        }
    });

    // Callback für Pivot-Auswertungen
    let weak_pivot = ui.as_weak();
    let db_pivot = db.clone();

    ui.on_pivot_refresh(move || {
        let Some(ui) = weak_pivot.upgrade() else {
            return;
        };

        if let Err(e) = pivot_extension::refresh(&ui, &db_pivot.borrow()) {
            ui.set_status_text(e.to_string().into());
        }
    });

    // Callback für Diagramme
    let weak_chart = ui.as_weak();
    let db_chart = db.clone();

    ui.on_chart_refresh(move || {
        let Some(ui) = weak_chart.upgrade() else {
            return;
        };

        if let Err(e) = chart_extension::refresh(&ui, &db_chart.borrow()) {
            ui.set_status_text(e.to_string().into());
        }
    });

    // v0.7 Import/Export: separate Weak handles avoid moved-value errors.
    {
        let weak = ui.as_weak();
        ui.on_transfer_preview(move |path| {
            let result = transfer_extension::run("import", path.as_str(), false);
            if let Some(ui) = weak.upgrade() {
                match result {
                    Ok(text) => {
                        ui.set_transfer_status(text.into());
                        true
                    }
                    Err(err) => {
                        ui.set_transfer_status(err.into());
                        false
                    }
                }
            } else {
                false
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_transfer_export(move |path| {
            let result = transfer_extension::run("export", path.as_str(), false);
            if let Some(ui) = weak.upgrade() {
                ui.set_transfer_status(result.unwrap_or_else(|e| e).into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db_transfer_refresh = db.clone();
        ui.on_transfer_import(move |path| {
            let result = transfer_extension::run("import", path.as_str(), true);
            if let Some(ui) = weak.upgrade() {
                match result {
                    Ok(text) => {
                        // Aktualisiert Buchungen, Konten, Kategorien, Beschreibungen,
                        // Pivot und Diagramme ueber die vorhandene Ladefunktion.
                        match load(&ui, &db_transfer_refresh.borrow()) {
                            Ok(()) => ui.set_transfer_status(
                                format!("{} | Alle Ansichten aktualisiert.", text).into(),
                            ),
                            Err(e) => ui.set_transfer_status(
                                format!(
                                    "Import erfolgreich, aber Aktualisierung fehlgeschlagen: {e}"
                                )
                                .into(),
                            ),
                        }
                    }
                    Err(err) => ui.set_transfer_status(err.into()),
                }
            }
        });
    }
    {
        let weak_choose = ui.as_weak();
        ui.on_transfer_choose_file(move |import| {
            if let Some(path) = transfer_extension::choose(import) {
                if let Some(ui) = weak_choose.upgrade() {
                    ui.set_transfer_path(path.into());
                    ui.set_transfer_ready(false);
                    ui.set_transfer_status("Datei ausgewaehlt. Import zuerst pruefen.".into());
                }
            }
        });
    }
    // v0.8: manual-only transfer and template callbacks
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_transfer(move |date, source, target, amount, description| {
            let Some(ui) = weak.upgrade() else { return };
            let result = (|| -> Result<(), String> {
                let d = parse_date(date.as_str())?;
                let cents = parse_cents(amount.as_str())?;
                manual_080::create_transfer(
                    &db.borrow(),
                    &d,
                    source.as_str(),
                    target.as_str(),
                    cents,
                    description.as_str(),
                )
                .map_err(|e| e.to_string())?;
                load(&ui, &db.borrow()).map_err(|e| e.to_string())?;
                Ok(())
            })();
            match result {
                Ok(()) => ui.set_status_text("Umbuchung gespeichert.".into()),
                Err(e) => ui.set_status_text(format!("Umbuchung: {e}").into()),
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_template_save(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let result = (|| -> Result<(), String> {
                let cents = parse_cents(ui.get_form_amount().as_str())?;
                manual_080::save_template(
                    &db.borrow(),
                    name.as_str(),
                    ui.get_form_category().as_str(),
                    ui.get_form_description().as_str(),
                    ui.get_form_account().as_str(),
                    cents,
                    ui.get_form_paypal(),
                    ui.get_form_regular(),
                )
                .map_err(|e| e.to_string())?;
                refresh_templates(&ui, &db.borrow()).map_err(|e| e.to_string())?;
                Ok(())
            })();
            ui.set_status_text(
                match result {
                    Ok(()) => "Vorlage gespeichert.".to_string(),
                    Err(e) => format!("Vorlage: {e}"),
                }
                .into(),
            );
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_template_apply(move |name| {
        let Some(ui)=weak.upgrade() else{return};
        let result=db.borrow().query_row("SELECT kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig FROM booking_templates WHERE name=?1",[name.as_str()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?,r.get::<_,i64>(5)?)));
        match result {Ok((cat,desc,acc,cents,paypal,regular))=>{
          ui.set_editing_id(-1);ui.set_form_date("".into());ui.set_form_category(cat.into());ui.set_form_description(desc.into());ui.set_form_account(acc.into());ui.set_form_amount(format_cents(cents).into());ui.set_form_paypal(paypal!=0);ui.set_form_regular(regular!=0);ui.set_form_open(true);
        },Err(e)=>ui.set_status_text(format!("Vorlage: {e}").into())}
      });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_transfer_delete(move |id| {
            let Some(ui) = weak.upgrade() else { return };
            let result = (|| -> Result<(), String> {
                manual_080::delete_transfer(&db.borrow(), id as i64).map_err(|e| e.to_string())?;
                load(&ui, &db.borrow()).map_err(|e| e.to_string())?;
                Ok(())
            })();
            match result {
                Ok(()) => {
                    ui.set_manual_delete_id(-1);
                    ui.set_status_text("Umbuchung vollständig gelöscht.".into());
                }
                Err(e) => ui.set_status_text(format!("Fehler beim Löschen: {e}").into()),
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_template_rename(move |old, new_name| {
            let Some(ui) = weak.upgrade() else { return };
            let result = (|| -> Result<(), String> {
                let name = new_name.trim();
                if name.is_empty() {
                    return Err("Neuer Vorlagenname fehlt.".into());
                }
                let changed = db
                    .borrow()
                    .execute(
                        "UPDATE booking_templates SET name=?1 WHERE name=?2",
                        params![name, old.as_str()],
                    )
                    .map_err(|e| e.to_string())?;
                if changed == 0 {
                    return Err("Vorlage nicht gefunden.".into());
                }
                refresh_templates(&ui, &db.borrow()).map_err(|e| e.to_string())?;
                Ok(())
            })();
            match result {
                Ok(()) => {
                    ui.set_manual_template_edit_old("".into());
                    ui.set_status_text("Vorlage umbenannt.".into());
                }
                Err(e) => ui.set_status_text(format!("Vorlage: {e}").into()),
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_manual_template_delete(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let result = (|| -> Result<(), String> {
                db.borrow()
                    .execute(
                        "DELETE FROM booking_templates WHERE name=?1",
                        [name.as_str()],
                    )
                    .map_err(|e| e.to_string())?;
                refresh_templates(&ui, &db.borrow()).map_err(|e| e.to_string())?;
                Ok(())
            })();
            match result {
                Ok(()) => {
                    ui.set_manual_template_delete_name("".into());
                    ui.set_status_text("Vorlage gelöscht.".into());
                }
                Err(e) => ui.set_status_text(format!("Vorlage: {e}").into()),
            }
        });
    }
    refresh_templates(&ui, &db.borrow())?;
    {
        let weak = ui.as_weak();
        let db = db.clone();
        let selected = Rc::new(RefCell::new(std::collections::BTreeSet::<i64>::new()));
        let selected_toggle = selected.clone();
        let weak_toggle = weak.clone();
        let selected_clear = selected.clone();
        let weak_clear = weak.clone();
        ui.on_booking_clear_selection(move || {
            selected_clear.borrow_mut().clear();
            if let Some(ui) = weak_clear.upgrade() {
                ui.set_booking_selected_count(0);
            }
        });
        ui.on_booking_select_toggle(move |id, checked| {
            if checked {
                selected_toggle.borrow_mut().insert(id as i64);
            } else {
                selected_toggle.borrow_mut().remove(&(id as i64));
            }
            if let Some(ui) = weak_toggle.upgrade() {
                ui.set_booking_selected_count(selected_toggle.borrow().len() as i32);
            }
        });
        ui.on_booking_delete_selected(move || {
        let Some(ui)=weak.upgrade() else{return};
        let ids:Vec<i64>=selected.borrow().iter().copied().collect();
        let result=(|| -> Result<(),String> {
          if ids.is_empty(){return Err("Keine Buchungen ausgewählt.".into());}
          let conn=db.borrow();
          let tx=conn.unchecked_transaction().map_err(|e|e.to_string())?;
          for id in &ids {
            let linked:i64=tx.query_row("SELECT COUNT(*) FROM transfer_links WHERE outgoing_id=?1 OR incoming_id=?1",params![id],|row|row.get(0)).map_err(|e|e.to_string())?;
            if linked>0 {return Err("Umbuchungen bitte über Umbuchungen / Vorlagen löschen.".into());}
            tx.execute("DELETE FROM bookings WHERE id=?1",params![id]).map_err(|e|e.to_string())?;
          }
          tx.commit().map_err(|e|e.to_string())?;
          selected.borrow_mut().clear();ui.set_booking_selected_count(0);
          load(&ui,&conn).map_err(|e|e.to_string())?;Ok(())
        })();
        ui.set_booking_bulk_confirm(false);
        ui.set_status_text(match result {Ok(())=>format!("{} Buchungen gelöscht.",ids.len()),Err(e)=>format!("Mehrfachauswahl: {e}")}.into());
      });
    }
    {
        let weak = ui.as_weak();
        ui.on_booking_date_picked(move |day, month, year| {
            if let Some(ui) = weak.upgrade() {
                ui.set_form_date(format!("{day:02}.{month:02}.{year:04}").into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_german_calendar_refresh(move || {
            if let Some(ui) = weak.upgrade() {
                let date = ui.get_form_date().to_string();
                if let Ok(iso) = parse_date(&date) {
                    let parts: Vec<i32> = iso.split('-').filter_map(|p| p.parse().ok()).collect();
                    if parts.len() == 3 {
                        ui.set_german_calendar_year(parts[0]);
                        ui.set_german_calendar_month(parts[1]);
                    }
                }
                refresh_german_calendar(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_german_calendar_shift(move |delta| {
            if let Some(ui) = weak.upgrade() {
                let mut year = ui.get_german_calendar_year();
                let mut month = ui.get_german_calendar_month() + delta;
                if month < 1 {
                    month = 12;
                    year -= 1;
                } else if month > 12 {
                    month = 1;
                    year += 1;
                }
                if (1900..=2200).contains(&year) {
                    ui.set_german_calendar_year(year);
                    ui.set_german_calendar_month(month);
                    refresh_german_calendar(&ui);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        ui.on_backup_save(move || {
            let Some(ui) = weak.upgrade() else { return };
            let target = rfd::FileDialog::new()
                .add_filter("SQLite Sicherung", &["db"])
                .set_file_name("haushaltsbuch-sicherung.db")
                .save_file();
            if let Some(target) = target {
                let result = backup_090::save(&db.borrow(), &target);
                ui.set_backup_status(result.unwrap_or_else(|e| format!("Fehler: {e}")).into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let database_path = path.clone();
        ui.on_backup_choose_restore(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Some(source) = rfd::FileDialog::new()
                .add_filter("SQLite Sicherung", &["db", "sqlite"])
                .pick_file()
            {
                ui.set_backup_restore_path(source.to_string_lossy().to_string().into());
                ui.set_backup_status(
                    "Sicherung ausgewaehlt. Wiederherstellung separat bestaetigen.".into(),
                );
            }
        });
        let _ = &database_path;
    }
    {
        let weak = ui.as_weak();
        let database_path = path.clone();
        ui.on_backup_confirm_restore(move || {
            let Some(ui) = weak.upgrade() else { return };
            let source = PathBuf::from(ui.get_backup_restore_path().as_str());
            let result = backup_090::schedule_restore(&database_path, &source);
            ui.set_backup_status(result.unwrap_or_else(|e| format!("Fehler: {e}")).into());
            ui.set_backup_restore_confirm(false);
        });
    }
    {
        let weak = ui.as_weak();
        let path = path.clone();
        ui.on_backup_auto_toggle(move |enabled| {
            if let Some(ui) = weak.upgrade() {
                match backup_090::set_auto_enabled(&path, enabled) {
                    Ok(()) => {
                        ui.set_backup_auto_enabled(enabled);
                        ui.set_backup_auto_status(if enabled {
                            "Automatische Sicherung aktiviert. Nächste Prüfung beim Programmstart."
                                .into()
                        } else {
                            "Automatische Sicherung deaktiviert.".into()
                        });
                    }
                    Err(e) => {
                        ui.set_backup_auto_enabled(!enabled);
                        ui.set_backup_auto_status(
                            format!("Einstellung konnte nicht gespeichert werden: {e}").into(),
                        );
                    }
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let db = db.clone();
        let path_for_integrity = path.clone();
        ui.on_backup_integrity_check(move || {
        let result=backup_090::check_live_integrity(&db.borrow());
        if let Err(ref e)=result {let _=error_log_090::record(&path_for_integrity,"INTEGRITAET",e);}
        if let Some(ui)=weak.upgrade() {
          ui.set_backup_integrity_status(match result {
            Ok(message)=>message.into(),
            Err(message)=>format!("WARNUNG: {message} Bitte Sicherungen pruefen; keine automatische Reparatur.").into()
          });
        }
      });
    }
    {
        let weak = ui.as_weak();
        let path = path.clone();
        ui.on_open_error_log(move || {
            let result = error_log_090::open_log(&path);
            if let Some(ui) = weak.upgrade() {
                ui.set_error_log_status(match result {
                    Ok(()) => "Fehlerprotokoll im Editor geoeffnet.".into(),
                    Err(e) => format!("Fehlerprotokoll konnte nicht geoeffnet werden: {e}").into(),
                });
            }
        });
    }
    ui.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn money_roundtrip() {
        assert_eq!(parse_cents("-1.234,50").unwrap(), -123450);
        assert_eq!(format_cents(-123450), "-1.234,50 €");
    }
    #[test]
    fn dates() {
        assert!(parse_date("29.02.2024").is_ok());
        assert!(parse_date("29.02.2025").is_err());
    }
}
