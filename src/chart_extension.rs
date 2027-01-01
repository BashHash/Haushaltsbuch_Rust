use crate::{format_cents, ChartAccount, ChartBar, MainWindow};
use rusqlite::Connection;
use slint::{ModelRc, VecModel};
use std::collections::{BTreeMap, BTreeSet};

pub fn refresh(ui: &MainWindow, conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("SELECT datum,kategorie,beschreibung,konto,betrag_cent,regelmaessig FROM bookings ORDER BY datum")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, i64>(5)?,
        ))
    })?;
    let mut all = Vec::new();
    let mut years = BTreeSet::new();
    let mut cats = BTreeSet::new();
    let mut accounts = BTreeSet::new();
    for row in rows {
        let x = row?;
        if x.0.len() >= 7 {
            years.insert(x.0[..4].to_string());
        }
        cats.insert(x.1.clone());
        accounts.insert(x.3.clone());
        all.push(x);
    }
    let mut yr = vec!["Alle Jahre".to_string()];
    yr.extend(years);
    let mut ca = vec!["Alle Kategorien".to_string()];
    ca.extend(cats);
    let mut ac = vec!["Alle Konten".to_string()];
    ac.extend(accounts);
    ui.set_chart_years(ModelRc::new(VecModel::from(
        yr.into_iter().map(Into::into).collect::<Vec<_>>(),
    )));
    ui.set_chart_categories(ModelRc::new(VecModel::from(
        ca.into_iter().map(Into::into).collect::<Vec<_>>(),
    )));
    ui.set_chart_accounts(ModelRc::new(VecModel::from(
        ac.into_iter().map(Into::into).collect::<Vec<_>>(),
    )));
    let year = ui.get_chart_year().to_string();
    let month = ui.get_chart_month().to_string();
    let cat = ui.get_chart_category().to_string();
    let account = ui.get_chart_account().to_string();
    let desc = ui.get_chart_description().to_string().to_lowercase();
    let months = [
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
    let selected_month = months.iter().position(|m| *m == month).map(|n| n + 1);
    let mut timeline: Vec<(String, i64)> = Vec::new();
    // Originales Datenbankschema aus der Kontenverwaltung 0.3.0:
    // accounts(name TEXT, opening_cent INTEGER).
    // Fuer den echten Endbestand werden ALLE Buchungen je Konto beruecksichtigt,
    // unabhaengig von den Diagrammfiltern.
    let mut actual_accounts: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut account_stmt = conn.prepare(
        "SELECT a.name, a.opening_cent, COALESCE(SUM(b.betrag_cent),0) \
         FROM accounts a LEFT JOIN bookings b ON b.konto=a.name \
         GROUP BY a.name,a.opening_cent ORDER BY a.name COLLATE NOCASE",
    )?;
    let account_rows = account_stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in account_rows {
        let (name, opening, all_movements) = row?;
        actual_accounts.insert(name, (opening, all_movements));
    }
    let mut bymonth: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut regular = [(0_i64, 0_i64); 2];
    let mut byaccount: BTreeMap<String, i64> = BTreeMap::new();
    let mut total = 0_i64;
    for (date, c, d, a, value, reg) in all {
        if year != "Alle Jahre" && !date.starts_with(&year) {
            continue;
        }
        if let Some(m) = selected_month {
            if date.get(5..7).and_then(|x| x.parse::<usize>().ok()) != Some(m) {
                continue;
            }
        }
        if cat != "Alle Kategorien" && c != cat {
            continue;
        }
        if account != "Alle Konten" && a != account {
            continue;
        }
        if !d.to_lowercase().contains(&desc) {
            continue;
        }
        total += value;
        timeline.push((date.clone(), value));
        let key = date.get(0..7).unwrap_or("Unbekannt").to_string();
        let e = bymonth.entry(key).or_default();
        if value >= 0 {
            e.0 += value;
        } else {
            e.1 += -value;
        }
        let r = &mut regular[if reg != 0 { 0 } else { 1 }];
        if value >= 0 {
            r.0 += value;
        } else {
            r.1 += -value;
        }
        *byaccount.entry(a).or_default() += value;
    }
    // Draw a true chronological cumulative line, normalized into the 1000 x 200 viewbox.
    timeline.sort_by(|a, b| a.0.cmp(&b.0));
    let mut running = 0_i64;
    let mut points = vec![0_i64];
    for (_, value) in &timeline {
        running += value;
        points.push(running);
    }
    let low = *points.iter().min().unwrap_or(&0);
    let high = *points.iter().max().unwrap_or(&0);
    let midpoint = low as i128 + (high as i128 - low as i128) / 2;
    ui.set_chart_line_high(format_cents(high).into());
    ui.set_chart_line_mid(format_cents(midpoint as i64).into());
    ui.set_chart_line_low(format_cents(low).into());
    let span = (high as i128 - low as i128).max(1) as f64;
    let count = points.len().max(2);
    let path = points
        .iter()
        .enumerate()
        .map(|(idx, val)| {
            let x = idx as f64 * 1000.0 / (count - 1) as f64;
            let y = 190.0 - 180.0 * (*val as i128 - low as i128) as f64 / span;
            format!("{} {:.2} {:.2}", if idx == 0 { "M" } else { "L" }, x, y)
        })
        .collect::<Vec<_>>()
        .join(" ");
    ui.set_chart_line_path(path.into());
    ui.set_chart_line_start(
        timeline
            .first()
            .map(|x| x.0.as_str())
            .unwrap_or("Keine Daten")
            .into(),
    );
    ui.set_chart_line_end(timeline.last().map(|x| x.0.as_str()).unwrap_or("").into());
    ui.set_chart_scale_text(
        format!(
            "Bewegungssaldo: {} bis {} (EUR)",
            format_cents(low),
            format_cents(high)
        )
        .into(),
    );
    let max = bymonth
        .values()
        .flat_map(|(i, e)| [*i, *e])
        .chain(regular.iter().flat_map(|(i, e)| [*i, *e]))
        .max()
        .unwrap_or(1)
        .max(1) as f32;
    ui.set_chart_axis_max(format_cents(max as i64).into());
    ui.set_chart_axis_mid(format_cents((max / 2.0) as i64).into());
    let bars = bymonth
        .into_iter()
        .map(|(label, (income, expense))| ChartBar {
            label: label.into(),
            income: income as f32 / max,
            expense: expense as f32 / max,
            balance: (income - expense) as f32 / max,
        })
        .collect::<Vec<_>>();
    ui.set_chart_bars(ModelRc::new(VecModel::from(bars)));
    let regs = regular
        .into_iter()
        .enumerate()
        .map(|(n, (i, e))| ChartBar {
            label: if n == 0 {
                "Regelmäßig"
            } else {
                "Unregelmäßig"
            }
            .into(),
            income: i as f32 / max,
            expense: e as f32 / max,
            balance: 0.0,
        })
        .collect::<Vec<_>>();
    ui.set_chart_regular(ModelRc::new(VecModel::from(regs)));
    // Konten immer anzeigen, auch wenn der aktuelle Filter keine Buchungen liefert.
    // Anfangsbestand und aktueller Kontostand sind echte Kontowerte;
    // Veraenderung zeigt die Buchungen des gewaehlten Diagrammfilters.
    let mut result: Vec<ChartAccount> = Vec::new();
    for (name, (opening, all_movements)) in actual_accounts {
        let filtered_delta = byaccount.get(&name).copied().unwrap_or(0);
        let actual_balance = opening.saturating_add(all_movements);
        result.push(ChartAccount {
            name: name.into(),
            opening: format_cents(opening).into(),
            ending: format_cents(actual_balance).into(),
            change: format_cents(filtered_delta).into(),
        });
    }
    ui.set_chart_account_rows(ModelRc::new(VecModel::from(result)));
    ui.set_chart_total(format_cents(total).into());
    Ok(())
}
