//! File `settings` di folder store, format sama dengan app GTK (`key=value` per baris).

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Id project terakhir yang dibuka.
    pub project: String,
    pub list: bool,
    /// 0 ikut sistem, 1 terang, 2 gelap.
    pub appearance: u8,
    pub accent: String,
    pub sidebar: bool,
    /// Yang tampil di card: id, priority, due date, labels, module.
    pub show: [bool; 5],
    pub backlog: bool,
    pub dense: bool,
    pub solid: bool,
    /// Lane Done menampilkan item yang selesai dalam sekian hari; 0 menampilkan semua.
    pub done: i64,
    pub icon: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            project: String::new(),
            list: false,
            appearance: 0,
            accent: "blue".into(),
            sidebar: true,
            show: [true; 5],
            backlog: true,
            dense: false,
            solid: false,
            done: 30,
            icon: String::new(),
        }
    }
}

impl Settings {
    /// Baris yang tidak dikenal atau rusak diabaikan; nilai awal tetap dipakai.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key {
                "project" => s.project = value.into(),
                "list" => s.list = value == "true",
                "appearance" => s.appearance = value.parse().unwrap_or(0),
                "accent" => s.accent = value.into(),
                "sidebar" => s.sidebar = value != "false",
                "show" => value.chars().zip(s.show.iter_mut()).for_each(|(c, on)| *on = c != '0'),
                "backlog" => s.backlog = value != "false",
                "dense" => s.dense = value == "true",
                "solid" => s.solid = value == "true",
                "done" => s.done = value.parse().unwrap_or(30),
                "icon" => s.icon = value.into(),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let show: String = self.show.iter().map(|on| if *on { '1' } else { '0' }).collect();
        format!(
            "project={}\nlist={}\nappearance={}\naccent={}\nsidebar={}\nshow={show}\nbacklog={}\ndense={}\nsolid={}\ndone={}\nicon={}\n",
            self.project,
            self.list,
            self.appearance,
            self.accent,
            self.sidebar,
            self.backlog,
            self.dense,
            self.solid,
            self.done,
            self.icon
        )
    }

    /// `settings` di folder store; `None` untuk store `:memory:`.
    pub fn path_for(store: &str) -> Option<PathBuf> {
        if store.trim().is_empty() || store == ":memory:" {
            return None;
        }
        let folder = Path::new(store).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Some(folder.join("settings"))
    }

    pub fn load(path: Option<&Path>) -> Settings {
        path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Settings::parse(&t)).unwrap_or_default()
    }

    pub fn save(&self, path: Option<&Path>) {
        let Some(path) = path else { return };
        if let Err(error) = std::fs::write(path, self.to_text()) {
            eprintln!("openboard-desktop: gagal menulis {}: {error}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let settings = Settings {
            project: "p1".into(),
            list: true,
            appearance: 2,
            accent: "pink".into(),
            sidebar: false,
            show: [true, false, true, false, true],
            backlog: false,
            dense: true,
            solid: true,
            done: 7,
            icon: "columns-dark".into(),
        };
        let text = settings.to_text();
        assert!(text.ends_with("icon=columns-dark\n"));
        assert!(text.contains("show=10101\n"));
        assert_eq!(Settings::parse(&text), settings);
        // Baris tak dikenal dan tanpa `=` diabaikan.
        let noisy = format!("theme=old\ngarbage\n{text}future=1\n");
        assert_eq!(Settings::parse(&noisy), settings);
        // File kosong memberi nilai awal yang sama dengan app GTK.
        let empty = Settings::parse("");
        assert_eq!(empty, Settings::default());
        assert!(empty.sidebar && empty.backlog && empty.show == [true; 5]);
        assert_eq!((empty.done, empty.accent.as_str()), (30, "blue"));
        assert_eq!(Settings::path_for(":memory:"), None);
        assert_eq!(Settings::path_for("C:/tmp/x/store.sqlite"), Some(PathBuf::from("C:/tmp/x/settings")));
    }
}
