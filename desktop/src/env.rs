//! Kontrak env prototype. Nama variabel dipakai kartu lain, jangan diubah.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use openboard_core::{ImportMode, ProjectStore};

/// `OPENBOARD_APPEARANCE`: paksa terang atau gelap, atau ikut sistem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
    System,
}

impl Appearance {
    pub fn parse(value: Option<&str>) -> Appearance {
        match value.map(str::trim) {
            Some("light") => Appearance::Light,
            Some("dark") => Appearance::Dark,
            _ => Appearance::System,
        }
    }
}

pub struct Config {
    pub store: String,
    pub seed: Option<PathBuf>,
    pub appearance: Appearance,
    pub startup_log: Option<PathBuf>,
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        // Pengaman F1: tanpa store eksplisit app tidak pernah menyentuh data asli.
        let store = var("OPENBOARD_STORE").ok_or("OPENBOARD_STORE kosong; isi dengan path SQLite di $TEMP")?;
        Ok(Config {
            store,
            seed: var("OPENBOARD_SEED").map(PathBuf::from),
            appearance: Appearance::parse(var("OPENBOARD_APPEARANCE").as_deref()),
            startup_log: var("OPENBOARD_STARTUP_LOG").map(PathBuf::from),
        })
    }
}

/// Import file export ke store yang belum punya project.
pub fn seed_if_empty(store: &ProjectStore, seed: &PathBuf) -> Result<(), String> {
    let projects = store.projects(true).map_err(|e| format!("tidak bisa membaca project: {e}"))?;
    if !projects.is_empty() {
        return Ok(());
    }
    let json = std::fs::read_to_string(seed).map_err(|e| format!("tidak bisa membaca {}: {e}", seed.display()))?;
    store.import_json(json, ImportMode::Merge).map_err(|e| format!("import {} gagal: {e}", seed.display()))?;
    Ok(())
}

/// Tulis waktu sekarang (Unix milidetik) ke `OPENBOARD_STARTUP_LOG`.
pub fn write_startup_log(path: &PathBuf) {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    if let Err(error) = std::fs::write(path, millis.to_string()) {
        eprintln!("openboard-desktop: gagal menulis {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_parse() {
        assert_eq!(Appearance::parse(Some("light")), Appearance::Light);
        assert_eq!(Appearance::parse(Some("dark")), Appearance::Dark);
        assert_eq!(Appearance::parse(Some("auto")), Appearance::System);
        assert_eq!(Appearance::parse(None), Appearance::System);
    }

    #[test]
    fn seed_imports_once() {
        let store = ProjectStore::open(":memory:".into()).unwrap();
        let seed = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/sample-data.json"));
        seed_if_empty(&store, &seed).unwrap();
        let count = store.projects(true).unwrap().len();
        assert!(count > 0);
        // Store sudah berisi: tidak di-import ulang.
        seed_if_empty(&store, &seed).unwrap();
        assert_eq!(store.projects(true).unwrap().len(), count);
    }
}
