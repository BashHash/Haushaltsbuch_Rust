use std::{path::Path, process::Command};

pub fn run(action: &str, path: &str, apply: bool) -> Result<String,String> {
    let path=path.trim();
    if path.is_empty() {return Err("Bitte einen vollstaendigen Dateipfad eingeben.".into());}
    let file=Path::new(path);
    let ext=file.extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
    if !["csv","json","xlsx"].contains(&ext.as_str()) {
        return Err("Nur CSV, JSON und XLSX werden unterstuetzt.".into());
    }
    let script=Path::new(env!("CARGO_MANIFEST_DIR")).join("haushaltsbuch_transfer.py");
    if !script.exists() {return Err("Transfer-Skript fehlt im Projektordner.".into());}
    let mut cmd=Command::new("python");
    cmd.env("PYTHONIOENCODING","utf-8").arg(&script).arg(action).arg(file);
    if apply {cmd.arg("--apply");}
    let out=cmd.output().map_err(|e|format!("Python konnte nicht gestartet werden: {e}"))?;
    let stdout=String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr=String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {return Err(if stderr.is_empty() {stdout} else {stderr});}
    Ok(stdout.replace('\n'," | "))
}
