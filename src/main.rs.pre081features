#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use rusqlite::{params, Connection};
use slint::{ModelRc, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

mod accounts_extension;
mod lists_extension;
mod pivot_extension;
mod chart_extension;
mod transfer_extension;
mod manual_080;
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
    if parts.len() != 3 { return Err("Datum bitte als TT.MM.JJJJ eingeben.".into()); }
    let (d, m, y) = (parts[0].parse::<u32>(), parts[1].parse::<u32>(), parts[2].parse::<i32>());
    if let (Ok(d), Ok(m), Ok(y)) = (d,m,y) {
        if (1..=12).contains(&m) && (1900..=2200).contains(&y) {
            let max = match m { 2 if y%400==0 || (y%4==0 && y%100!=0) => 29, 2 => 28, 4|6|9|11 => 30, _ => 31 };
            if (1..=max).contains(&d) { return Ok(format!("{y:04}-{m:02}-{d:02}")); }
        }
    }
    Err("Ungültiges Datum.".into())
}
fn display_date(s: &str) -> String {
    let v: Vec<&str> = s.split('-').collect();
    if v.len()==3 { format!("{}.{}.{}",v[2],v[1],v[0]) } else { s.into() }
}
fn parse_cents(s: &str) -> Result<i64, String> {
    let s = s.trim().replace(' ', "").replace('€', "");
    let s = if s.contains(',') { s.replace('.', "").replace(',', ".") } else { s };
    let negative = s.starts_with('-');
    let s = s.trim_start_matches(['-','+']);
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len()>2 || parts[0].is_empty() || !parts[0].chars().all(|c| c.is_ascii_digit()) { return Err("Betrag bitte als Zahl eingeben, z. B. -12,50.".into()); }
    let euros = parts[0].parse::<i64>().map_err(|_| "Betrag zu groß.")?;
    let cents = if parts.len()==2 { let frac=parts[1]; if frac.is_empty() || frac.len()>2 || !frac.chars().all(|c|c.is_ascii_digit()) { return Err("Maximal zwei Nachkommastellen erlaubt.".into()); } format!("{frac:0<2}").parse::<i64>().map_err(|_| "Ungültiger Betrag.")? } else { 0 };
    let sum = euros.checked_mul(100).and_then(|n| n.checked_add(cents)).ok_or("Betrag zu groß.")?;
    Ok(if negative { -sum } else { sum })
}
fn format_cents(c: i64) -> String {
    let abs = (c as i128).abs();
    let euros = (abs/100).to_string();
    let mut grouped = String::new();
    for (i,ch) in euros.chars().enumerate() { if i>0 && (euros.len()-i)%3==0 { grouped.push('.'); } grouped.push(ch); }
    format!("{}{grouped},{:02} €", if c<0 {"-"} else {""}, abs%100)
}

fn load(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let search = ui.get_search_text().to_string().to_lowercase();
    let mut stmt = conn.prepare("SELECT id, datum, kategorie, beschreibung, konto, betrag_cent, paypal, regelmaessig FROM bookings ORDER BY datum DESC, id DESC")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?,r.get::<_,i64>(7)?)))?;
    let mut items=Vec::new();
    for row in rows {
        let (id,date,cat,desc,acc,cents,paypal,regular)=row?;
        if !search.is_empty() && !format!("{cat} {desc} {acc} {date}").to_lowercase().contains(&search) {continue;}
        items.push(BookingRow { id: id as i32, date: display_date(&date).into(), category: cat.into(), description: desc.into(), account: acc.into(), amount: format_cents(cents).into(), paypal: paypal!=0, regular: regular!=0 });
    }
    ui.set_bookings(ModelRc::new(VecModel::from(items)));
    let (income,expenses):(i64,i64)=conn.query_row("SELECT COALESCE(SUM(CASE WHEN betrag_cent > 0 THEN betrag_cent ELSE 0 END),0), COALESCE(SUM(CASE WHEN betrag_cent < 0 THEN -betrag_cent ELSE 0 END),0) FROM bookings",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    ui.set_income_text(format_cents(income).into());
    ui.set_expense_text(format_cents(expenses).into());
    accounts_extension::refresh(ui, conn)?;
    lists_extension::refresh(ui, conn)?;
    pivot_extension::refresh(ui, conn)?;
    chart_extension::refresh(ui, conn)?;
    refresh_manual_transfers(ui,conn)?;
    Ok(())
}

fn refresh_manual_transfers(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt=conn.prepare("SELECT t.id,b.datum,b.konto,c.konto,-b.betrag_cent,b.beschreibung FROM transfer_links t JOIN bookings b ON b.id=t.outgoing_id JOIN bookings c ON c.id=t.incoming_id ORDER BY b.datum DESC,t.id DESC")?;
    let rows=stmt.query_map([],|row|Ok(ManualTransferRow {
        id: row.get::<_,i64>(0)? as i32,
        date: display_date(&row.get::<_,String>(1)?).into(),
        source: row.get::<_,String>(2)?.into(),
        target: row.get::<_,String>(3)?.into(),
        amount: format_cents(row.get::<_,i64>(4)?).into(),
        description: row.get::<_,String>(5)?.into(),
    }))?.collect::<rusqlite::Result<Vec<_>>>()?;
    ui.set_manual_transfer_rows(ModelRc::new(VecModel::from(rows)));
    Ok(())
}
fn refresh_templates(ui:&MainWindow,conn:&Connection)->rusqlite::Result<()> {
    let mut stmt=conn.prepare("SELECT name FROM booking_templates ORDER BY name")?;
    let names=stmt.query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    ui.set_manual_template_names(ModelRc::new(VecModel::from(names.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = database_path();
    std::fs::create_dir_all(path.parent().ok_or("Ungültiger Datenbankpfad")?)?;
    let mut conn = Connection::open(&path)?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS bookings (id INTEGER PRIMARY KEY AUTOINCREMENT, datum TEXT NOT NULL, kategorie TEXT NOT NULL, beschreibung TEXT NOT NULL, konto TEXT NOT NULL, betrag_cent INTEGER NOT NULL, paypal INTEGER NOT NULL, regelmaessig INTEGER NOT NULL);")?;
    accounts_extension::migrate(&mut conn)?;
    lists_extension::migrate(&mut conn)?;
    manual_080::migrate(&conn)?;
    let db=Rc::new(RefCell::new(conn));
    let ui=MainWindow::new()?;
    ui.set_status_text(format!("Datenbank: {}",path.display()).into());
    load(&ui,&db.borrow())?;

    let weak=ui.as_weak(); let db_save=db.clone();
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
        match result { Ok(())=>{ui.set_form_open(false);ui.set_status_text("Buchung gespeichert.".into());},Err(e)=>ui.set_status_text(format!("Fehler: {e}").into()) }
    });
    let weak=ui.as_weak();let db_del=db.clone();
    ui.on_delete_booking(move |id| {
        let Some(ui)=weak.upgrade() else{return};
        let conn=db_del.borrow();
        match conn.execute("DELETE FROM bookings WHERE id=?1",params![id]) {
            Ok(_)=>match load(&ui,&conn) {Ok(())=>ui.set_status_text("Buchung gelöscht.".into()),Err(e)=>ui.set_status_text(format!("Fehler: {e}").into())},
            Err(e)=>ui.set_status_text(format!("Fehler: {e}").into()),
        }
    });
    let weak=ui.as_weak();let db_filter=db.clone();
    ui.on_refresh_bookings(move |_| {
        let Some(ui)=weak.upgrade() else{return};
        if let Err(e)=load(&ui,&db_filter.borrow()){ui.set_status_text(format!("Fehler: {e}").into());}
    });
    let weak=ui.as_weak(); let db_acc=db.clone();
    ui.on_save_account(move |old,name,opening| {
        let Some(ui)=weak.upgrade() else {return};
        let result=accounts_extension::save(&mut db_acc.borrow_mut(),old.as_str(),name.as_str(),opening.as_str());
        match result {
            Ok(())=>match load(&ui,&db_acc.borrow()) {
                Ok(())=>{ui.set_account_form_open(false);ui.set_account_error("".into());ui.set_status_text("Konto gespeichert.".into());},
                Err(e)=>ui.set_account_error(format!("Fehler: {e}").into())
            },
            Err(e)=>ui.set_account_error(e.into())
        }
    });
    let weak=ui.as_weak(); let db_remove=db.clone();
    ui.on_remove_account(move |name| {
        let Some(ui)=weak.upgrade() else {return};
        let conn=db_remove.borrow();
        match accounts_extension::delete(&conn,name.as_str()) {
            Ok(())=>match load(&ui,&conn) {
                Ok(())=>ui.set_account_error("Konto gelöscht.".into()),
                Err(e)=>ui.set_account_error(format!("Fehler: {e}").into())
            },
            Err(e)=>ui.set_account_error(e.into())
        }
    });
    let weak=ui.as_weak(); let db_lists=db.clone();
    ui.on_save_list_entry(move |kind,old,name| {
        let Some(ui)=weak.upgrade() else {return};
        let result=lists_extension::save(&mut db_lists.borrow_mut(),kind.as_str(),old.as_str(),name.as_str());
        match result {
            Ok(())=>match load(&ui,&db_lists.borrow()) {
                Ok(())=>{ui.set_list_dialog_open(false);ui.set_list_error("".into());ui.set_status_text("Eintrag gespeichert.".into());},
                Err(e)=>ui.set_list_error(format!("Fehler: {e}").into()),
            },
            Err(e)=>ui.set_list_error(e.into()),
        }
    });
    let weak=ui.as_weak(); let db_lists_delete=db.clone();
    ui.on_delete_list_entry(move |kind,name| {
        let Some(ui)=weak.upgrade() else {return};
        let conn=db_lists_delete.borrow();
        match lists_extension::delete(&conn,kind.as_str(),name.as_str()) {
            Ok(())=>match load(&ui,&conn) {
                Ok(())=>ui.set_list_error("Eintrag gelöscht.".into()),
                Err(e)=>ui.set_list_error(format!("Fehler: {e}").into()),
            },
            Err(e)=>ui.set_list_error(e.into()),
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
                    Ok(text) => { ui.set_transfer_status(text.into()); true }
                    Err(err) => { ui.set_transfer_status(err.into()); false }
                }
            } else { false }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_transfer_export(move |path| {
            let result = transfer_extension::run("export", path.as_str(), false);
            if let Some(ui) = weak.upgrade() {
                ui.set_transfer_status(result.unwrap_or_else(|e|e).into());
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
                            Ok(()) => ui.set_transfer_status(format!("{} | Alle Ansichten aktualisiert.", text).into()),
                            Err(e) => ui.set_transfer_status(format!("Import erfolgreich, aber Aktualisierung fehlgeschlagen: {e}").into()),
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
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_transfer(move |date,source,target,amount,description| {
        let Some(ui)=weak.upgrade() else {return};
        let result=(|| -> Result<(),String> {
          let d=parse_date(date.as_str())?;
          let cents=parse_cents(amount.as_str())?;
          manual_080::create_transfer(&db.borrow(),&d,source.as_str(),target.as_str(),cents,description.as_str()).map_err(|e|e.to_string())?;
          load(&ui,&db.borrow()).map_err(|e|e.to_string())?; Ok(())
        })();
        match result {Ok(())=>ui.set_status_text("Umbuchung gespeichert.".into()),Err(e)=>ui.set_status_text(format!("Umbuchung: {e}").into())}
      });
    }
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_template_save(move |name| {
        let Some(ui)=weak.upgrade() else{return};
        let result=(|| -> Result<(),String> {
          let cents=parse_cents(ui.get_form_amount().as_str())?;
          manual_080::save_template(&db.borrow(),name.as_str(),ui.get_form_category().as_str(),ui.get_form_description().as_str(),ui.get_form_account().as_str(),cents,ui.get_form_paypal(),ui.get_form_regular()).map_err(|e|e.to_string())?;
          refresh_templates(&ui,&db.borrow()).map_err(|e|e.to_string())?; Ok(())
        })();
        ui.set_status_text(match result {Ok(())=>"Vorlage gespeichert.".to_string(),Err(e)=>format!("Vorlage: {e}")}.into());
      });
    }
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_template_apply(move |name| {
        let Some(ui)=weak.upgrade() else{return};
        let result=db.borrow().query_row("SELECT kategorie,beschreibung,konto,betrag_cent,paypal,regelmaessig FROM booking_templates WHERE name=?1",[name.as_str()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?,r.get::<_,i64>(5)?)));
        match result {Ok((cat,desc,acc,cents,paypal,regular))=>{
          ui.set_editing_id(-1);ui.set_form_date("".into());ui.set_form_category(cat.into());ui.set_form_description(desc.into());ui.set_form_account(acc.into());ui.set_form_amount(format_cents(cents).into());ui.set_form_paypal(paypal!=0);ui.set_form_regular(regular!=0);ui.set_form_open(true);
        },Err(e)=>ui.set_status_text(format!("Vorlage: {e}").into())}
      });
    }
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_transfer_delete(move |id| {
        let Some(ui)=weak.upgrade() else{return};
        let result=(|| -> Result<(),String> {
          manual_080::delete_transfer(&db.borrow(),id as i64).map_err(|e|e.to_string())?;
          load(&ui,&db.borrow()).map_err(|e|e.to_string())?;
          Ok(())
        })();
        match result {Ok(())=>{ui.set_manual_delete_id(-1);ui.set_status_text("Umbuchung vollständig gelöscht.".into());},Err(e)=>ui.set_status_text(format!("Fehler beim Löschen: {e}").into())}
      });
    }
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_template_rename(move |old,new_name| {
        let Some(ui)=weak.upgrade() else{return};
        let result=(|| -> Result<(),String> {
          let name=new_name.trim();
          if name.is_empty(){return Err("Neuer Vorlagenname fehlt.".into());}
          let changed=db.borrow().execute("UPDATE booking_templates SET name=?1 WHERE name=?2",params![name,old.as_str()]).map_err(|e|e.to_string())?;
          if changed==0{return Err("Vorlage nicht gefunden.".into());}
          refresh_templates(&ui,&db.borrow()).map_err(|e|e.to_string())?;Ok(())
        })();
        match result {Ok(())=>{ui.set_manual_template_edit_old("".into());ui.set_status_text("Vorlage umbenannt.".into());},Err(e)=>ui.set_status_text(format!("Vorlage: {e}").into())}
      });
    }
    { let weak=ui.as_weak(); let db=db.clone();
      ui.on_manual_template_delete(move |name| {
        let Some(ui)=weak.upgrade() else{return};
        let result=(|| -> Result<(),String> {
          db.borrow().execute("DELETE FROM booking_templates WHERE name=?1",[name.as_str()]).map_err(|e|e.to_string())?;
          refresh_templates(&ui,&db.borrow()).map_err(|e|e.to_string())?;Ok(())
        })();
        match result {Ok(())=>{ui.set_manual_template_delete_name("".into());ui.set_status_text("Vorlage gelöscht.".into());},Err(e)=>ui.set_status_text(format!("Vorlage: {e}").into())}
      });
    }
    refresh_templates(&ui,&db.borrow())?;
    ui.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn money_roundtrip() { assert_eq!(parse_cents("-1.234,50").unwrap(),-123450); assert_eq!(format_cents(-123450),"-1.234,50 €"); }
    #[test] fn dates() { assert!(parse_date("29.02.2024").is_ok()); assert!(parse_date("29.02.2025").is_err()); }
}
