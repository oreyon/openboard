//! Kontrak env app. Nama variabel dipakai kartu lain, jangan diubah.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::Date;
use openboard_core::{ImportMode, ProjectStore};

use crate::dates;
use crate::settings::Settings;
use crate::state::View;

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

    /// Nilai `appearance` di settings: 0 sistem, 1 terang, 2 gelap.
    pub fn from_setting(value: u8) -> Appearance {
        match value {
            1 => Appearance::Light,
            2 => Appearance::Dark,
            _ => Appearance::System,
        }
    }
}

/// `OPENBOARD_OPEN`: dialog atau picker yang dibuka sekali saat start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    NewTask,
    NewProject,
    Project,
    Settings,
    Search,
    Icon,
    Theme,
}

impl Open {
    pub fn parse(value: &str) -> Option<Open> {
        Some(match value.trim() {
            "new-task" => Open::NewTask,
            "new-project" => Open::NewProject,
            "project" => Open::Project,
            "settings" => Open::Settings,
            "search" => Open::Search,
            "icon" => Open::Icon,
            "theme" => Open::Theme,
            _ => return None,
        })
    }
}

/// Nilai env yang mengalahkan settings untuk satu sesi dan tidak ikut disimpan.
/// `Workspace::new` menerimanya utuh supaya test bisa mengatur semuanya.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// File store, untuk folder backup; `None` untuk store `:memory:`.
    pub store: Option<PathBuf>,
    /// File settings; `None` untuk store `:memory:`.
    pub settings_path: Option<PathBuf>,
    /// `OPENBOARD_APPEARANCE`.
    pub appearance: Option<Appearance>,
    /// `OPENBOARD_VIEW`, dengan `list` mengalahkan mode list dari settings.
    pub view: Option<View>,
    pub list: Option<bool>,
    /// `OPENBOARD_PROJECT`: key project.
    pub project_key: Option<String>,
    /// `OPENBOARD_TODAY`: hari tetap, jam di akhir hari itu.
    pub today: Option<Date>,
    /// `OPENBOARD_RELOAD_LOG`: satu baris Unix ms per frame setelah reload dari polling.
    pub reload_log: Option<PathBuf>,
    /// `OPENBOARD_TASK`: `OB-7`, `OB-7/history`, atau `OB-7/notes`; task terpilih sejak start.
    pub task: Option<String>,
    /// `OPENBOARD_OPEN`.
    pub open: Option<Open>,
}

pub struct Config {
    pub store: String,
    pub seed: Option<PathBuf>,
    pub startup_log: Option<PathBuf>,
    pub options: Options,
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        Config::from_vars(|name| std::env::var(name).ok(), openboard_core::cli::default_store)
    }

    /// Sumber env dan store default disuntikkan supaya test tidak menyentuh data asli.
    /// Nilai kosong atau hanya spasi dianggap tidak diisi.
    pub fn from_vars(
        var: impl Fn(&str) -> Option<String>,
        default_store: impl FnOnce() -> String,
    ) -> Result<Config, String> {
        let var = |name: &str| var(name).filter(|v| !v.trim().is_empty());
        // Hanya dipanggil tanpa override: `default_store` bisa menyalin data nama lama app.
        let store = var("OPENBOARD_STORE").unwrap_or_else(default_store);
        let view = var("OPENBOARD_VIEW");
        let today = match var("OPENBOARD_TODAY") {
            Some(day) => Some(dates::parse_day(&day).ok_or(format!("OPENBOARD_TODAY bukan YYYY-MM-DD: {day}"))?),
            None => None,
        };
        // Nilai asing ditolak supaya screenshot tanpa dialog tidak dikira benar.
        let open = match var("OPENBOARD_OPEN") {
            Some(name) => Some(Open::parse(&name).ok_or(format!("OPENBOARD_OPEN tidak dikenal: {name}"))?),
            None => None,
        };
        let options = Options {
            store: (store != ":memory:").then(|| PathBuf::from(&store)),
            settings_path: Settings::path_for(&store),
            appearance: var("OPENBOARD_APPEARANCE").map(|v| Appearance::parse(Some(&v))),
            view: view.as_deref().and_then(View::parse),
            list: view.as_deref().and_then(|v| match v.trim() {
                "board" => Some(false),
                "list" => Some(true),
                _ => None,
            }),
            project_key: var("OPENBOARD_PROJECT").map(|v| v.trim().to_string()),
            today,
            reload_log: var("OPENBOARD_RELOAD_LOG").map(PathBuf::from),
            task: var("OPENBOARD_TASK").map(|v| v.trim().to_string()),
            open,
        };
        Ok(Config {
            store,
            seed: var("OPENBOARD_SEED").map(PathBuf::from),
            startup_log: var("OPENBOARD_STARTUP_LOG").map(PathBuf::from),
            options,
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

fn unix_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Tulis waktu sekarang (Unix milidetik) ke `OPENBOARD_STARTUP_LOG`.
pub fn write_startup_log(path: &PathBuf) {
    if let Err(error) = std::fs::write(path, unix_ms().to_string()) {
        eprintln!("openboard-desktop: gagal menulis {}: {error}", path.display());
    }
}

/// Tambah satu baris waktu sekarang (Unix milidetik) ke `OPENBOARD_RELOAD_LOG`.
pub fn append_reload_log(path: &Path) {
    use std::io::Write;
    let result = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| writeln!(file, "{}", unix_ms()));
    if let Err(error) = result {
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
    fn config_defaults_to_real_store() {
        // Variabel yang hanya spasi sama dengan tidak diisi.
        for value in [None, Some(""), Some("  ")] {
            let config =
                Config::from_vars(|_| value.map(String::from), || "C:/x/OpenBoard.sqlite".to_string()).unwrap();
            assert_eq!(config.store, "C:/x/OpenBoard.sqlite");
            assert_eq!(config.options.store, Some(PathBuf::from("C:/x/OpenBoard.sqlite")));
            assert_eq!(config.options.settings_path, Some(Path::new("C:/x").join("settings")));
        }
    }

    #[test]
    fn config_store_env_wins() {
        let var = |name: &str| (name == "OPENBOARD_STORE").then(|| "C:/y/other.sqlite".to_string());
        let config = Config::from_vars(var, || panic!("store default tidak boleh dipanggil")).unwrap();
        assert_eq!(config.store, "C:/y/other.sqlite");
        assert_eq!(config.options.settings_path, Some(Path::new("C:/y").join("settings")));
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
