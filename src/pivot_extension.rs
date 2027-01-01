use crate::{display_date, format_cents, MainWindow, PivotBookingRow, PivotSummaryRow};
use rusqlite::Connection;
use slint::{ModelRc, SharedString, VecModel};
use std::collections::{BTreeMap, BTreeSet};

pub fn refresh(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt=conn.prepare("SELECT datum,kategorie,beschreibung,konto,betrag_cent FROM bookings ORDER BY datum DESC,id DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    let mut all = Vec::new();
    let mut years = BTreeSet::new();
    for row in rows {
        let b = row?;
        if b.0.len() >= 7 {
            years.insert(b.0[..4].to_owned());
        }
        all.push(b);
    }
    let mut year_options = vec![SharedString::from("Alle Jahre")];
    for year in years.iter().rev() {
        year_options.push(SharedString::from(year.as_str()));
    }
    ui.set_pivot_years(ModelRc::new(VecModel::from(year_options)));
    let mut categories = vec![SharedString::from("Alle Kategorien")];
    let mut cat_stmt = conn.prepare("SELECT name FROM categories ORDER BY name COLLATE NOCASE")?;
    let cat_rows = cat_stmt.query_map([], |r| r.get::<_, String>(0))?;
    for c in cat_rows {
        categories.push(c?.into());
    }
    ui.set_pivot_categories(ModelRc::new(VecModel::from(categories)));
    let mut accounts = vec![SharedString::from("Alle Konten")];
    let mut acc_stmt = conn.prepare("SELECT name FROM accounts ORDER BY name COLLATE NOCASE")?;
    let acc_rows = acc_stmt.query_map([], |r| r.get::<_, String>(0))?;
    for a in acc_rows {
        accounts.push(a?.into());
    }
    ui.set_pivot_accounts(ModelRc::new(VecModel::from(accounts)));

    let year = ui.get_pivot_year().to_string();
    let month = ui.get_pivot_month().to_string();
    let category = ui.get_pivot_category().to_string();
    let account = ui.get_pivot_account().to_string();
    let description = ui.get_pivot_description().to_string().trim().to_lowercase();
    let month_no = match month.as_str() {
        "Januar" => "01",
        "Februar" => "02",
        "März" => "03",
        "April" => "04",
        "Mai" => "05",
        "Juni" => "06",
        "Juli" => "07",
        "August" => "08",
        "September" => "09",
        "Oktober" => "10",
        "November" => "11",
        "Dezember" => "12",
        _ => "",
    };
    let mut filtered = Vec::new();
    let mut sums: BTreeMap<String, i64> = BTreeMap::new();
    let mut total = 0_i64;
    for (date, cat, desc, acc, cents) in all {
        if year != "Alle Jahre" && !year.is_empty() && !date.starts_with(&year) {
            continue;
        }
        if !month_no.is_empty() && (date.len() < 7 || &date[5..7] != month_no) {
            continue;
        }
        if category != "Alle Kategorien" && !category.is_empty() && category != cat {
            continue;
        }
        if account != "Alle Konten" && !account.is_empty() && account != acc {
            continue;
        }
        if !description.is_empty() && !desc.to_lowercase().contains(&description) {
            continue;
        }
        total = total.saturating_add(cents);
        let entry = sums.entry(cat.clone()).or_default();
        *entry = entry.saturating_add(cents);
        filtered.push(PivotBookingRow {
            date: display_date(&date).into(),
            category: cat.into(),
            description: desc.into(),
            account: acc.into(),
            amount: format_cents(cents).into(),
        });
    }
    let mut summary: Vec<PivotSummaryRow> = sums
        .into_iter()
        .map(|(category, cents)| PivotSummaryRow {
            category: category.into(),
            amount: format_cents(cents).into(),
        })
        .collect();
    summary.push(PivotSummaryRow {
        category: "Gesamtsumme".into(),
        amount: format_cents(total).into(),
    });
    ui.set_pivot_rows(ModelRc::new(VecModel::from(filtered)));
    ui.set_pivot_summary(ModelRc::new(VecModel::from(summary)));
    ui.set_pivot_total(format_cents(total).into());
    Ok(())
}
