//! Asset app: icon UI kecil (SVG stroke di grid 16), icon project dari `phosphor.rs`
//! (Phosphor, grid 256), dan sisanya diteruskan ke asset bawaan gpui-kit untuk icon komponen.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

use crate::phosphor;

/// Awalan path icon project: `project-icon/<nama SF Symbol>.svg`.
const PROJECT: &str = "project-icon/";
/// Awalan path icon UI: `ob/<nama>.svg`.
const UI: &str = "ob/";
/// Awalan path icon app: `app-icon/<nama>.png`.
const APP: &str = "app-icon/";

macro_rules! app_icons {
    ($($name:literal),* $(,)?) => {
        /// Icon app yang bisa dipilih di Settings, sama dengan `linux/src/assets.rs`.
        pub const APP_ICONS: &[(&str, &[u8])] =
            &[$(($name, include_bytes!(concat!("../../site/shared/icons/", $name, ".png")))),*];
    };
}
app_icons!(
    "checklist-dark",
    "checklist-light",
    "checkmark-dark",
    "checkmark-light",
    "columns-dark",
    "columns-light",
    "cycle-dark",
    "cycle-light",
    "focus-dark",
    "focus-light",
    "forward-dark",
    "forward-light",
    "modules-dark",
    "modules-light",
    "progress-dark",
    "progress-light",
    "roadmap-dark",
    "roadmap-light",
    "stack-dark",
    "stack-light",
);
pub const DEFAULT_ICON: &str = "columns-dark";

/// Nama icon app yang dipakai: setting kosong atau tak dikenal jadi default.
pub fn app_icon_name(setting: &str) -> &'static str {
    APP_ICONS.iter().find(|(name, _)| *name == setting).map_or(DEFAULT_ICON, |(name, _)| name)
}

/// Path asset PNG icon app untuk setting `icon`.
pub fn app_icon_path(setting: &str) -> SharedString {
    format!("{APP}{}.png", app_icon_name(setting)).into()
}

/// Tempat launcher mencari icon app: `$XDG_DATA_HOME/icons/...` (atau `~/.local/share`).
/// Hanya Linux: di Windows file itu tidak dibaca siapa pun.
#[cfg(all(target_os = "linux", not(test)))]
fn launcher_icon_path() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data.join("icons/hicolor/256x256/apps/io.github.igorsyrbu.OpenBoard.png"))
}

/// Tulis icon app `name` ke tempat launcher mencarinya.
#[cfg(all(target_os = "linux", not(test)))]
pub fn write_launcher_icon(name: &str) -> std::result::Result<(), String> {
    let Some(path) = launcher_icon_path() else { return Ok(()) };
    let name = app_icon_name(name);
    let Some((_, bytes)) = APP_ICONS.iter().find(|(n, _)| *n == name) else { return Ok(()) };
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, bytes))
        .map_err(|error| format!("Couldn't write {}: {error}", path.display()))
}

/// Run pertama binary polos menaruh icon (pilihan atau default) untuk launcher, seperti app GTK;
/// icon yang sudah ada tidak ditimpa, jadi pilihan dari Settings tetap.
#[cfg(all(target_os = "linux", not(test)))]
pub fn ensure_launcher_icon(chosen: &str) {
    if launcher_icon_path().is_some_and(|path| !path.exists())
        && let Err(error) = write_launcher_icon(chosen)
    {
        eprintln!("openboard-desktop: {error}");
    }
}

pub struct AppAssets {
    kit: gpui_kit::assets::Assets,
}

impl AppAssets {
    pub fn new() -> AppAssets {
        AppAssets { kit: gpui_kit::assets::Assets::new("") }
    }
}

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path.strip_prefix(PROJECT).and_then(|p| p.strip_suffix(".svg")) {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path fill="#000" d="{}"/></svg>"##,
                symbol(name)
            );
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        if let Some(name) = path.strip_prefix(UI).and_then(|p| p.strip_suffix(".svg")) {
            return Ok(ui_icon(name).map(|body| {
                let svg = format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
                );
                Cow::Owned(svg.into_bytes())
            }));
        }
        if let Some(name) = path.strip_prefix(APP).and_then(|p| p.strip_suffix(".png")) {
            return Ok(APP_ICONS.iter().find(|(n, _)| *n == name).map(|(_, png)| Cow::Borrowed(*png)));
        }
        self.kit.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        self.kit.list(path)
    }
}

/// Path SVG untuk nama SF Symbol, sama dengan `ui::symbol` di app GTK: nama lama tanpa `.fill`
/// dicoba juga, dan nama yang tidak dikenal jadi folder.
pub fn symbol(name: &str) -> &'static str {
    let find = |name: &str| phosphor::SYMBOLS.iter().find(|(sf, _)| *sf == name).map(|(_, path)| *path);
    find(name)
        .or_else(|| find(&format!("{name}.fill")))
        .or_else(|| name.strip_suffix(".fill").and_then(find))
        .or_else(|| find("folder.fill"))
        .unwrap_or_default()
}

/// Icon project berupa emoji (karakter non-ASCII pertama), bukan nama SF Symbol.
pub fn is_emoji(icon: &str) -> bool {
    icon.chars().next().is_some_and(|c| !c.is_ascii())
}

/// Path asset icon project. Project tanpa icon memakai folder, seperti app GTK.
pub fn project_icon_path(icon: &str) -> SharedString {
    let name = if icon.is_empty() { "folder.fill" } else { icon };
    format!("{PROJECT}{name}.svg").into()
}

/// Path asset icon UI.
pub fn ui_path(name: &str) -> SharedString {
    format!("{UI}{name}.svg").into()
}

/// Isi SVG icon UI, disederhanakan dari icon Cairo di `linux/src/ui.rs`.
fn ui_icon(name: &str) -> Option<&'static str> {
    Some(match name {
        "home" => r#"<path d="M2.5 7.2 8 2.8l5.5 4.4V13a.6.6 0 0 1-.6.6H10V9.8H6v3.8H3.1a.6.6 0 0 1-.6-.6z"/>"#,
        "grid" => {
            r#"<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="1"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="1"/><rect x="9" y="9" width="4.5" height="4.5" rx="1"/>"#
        }
        "layers" => r#"<path d="M8 2.2 14 5.2 8 8.2 2 5.2z"/><path d="M2 8.2l6 3 6-3"/><path d="M2 11.2l6 3 6-3"/>"#,
        "cube" => r#"<path d="M8 1.8 13.5 4.9v6.2L8 14.2 2.5 11.1V4.9z"/><path d="M2.5 4.9 8 8l5.5-3.1M8 8v6.2"/>"#,
        "tag" => r#"<path d="M2.2 2.2h5.4l6.2 6.2-5.4 5.4-6.2-6.2z"/><circle cx="5.2" cy="5.2" r="1"/>"#,
        "calendar" => {
            r#"<rect x="2" y="3" width="12" height="11" rx="2"/><path d="M2 6.6h12M5.4 1.6v2.8M10.6 1.6v2.8"/>"#
        }
        "check" => r#"<path d="M4.2 8.4l2.5 2.5 5.1-5.6" stroke-width="2.2"/>"#,
        "kind-task" => r#"<rect x="2" y="2" width="12" height="12" rx="3.2"/><path d="M5.2 8.2l2 2 3.8-4.2"/>"#,
        "kind-bug" => {
            r#"<rect x="4.6" y="5" width="6.8" height="9" rx="3.4"/><path d="M6 2.6 7 5M10 2.6 9 5M4.6 8.4H2M14 8.4h-2.6M4.6 11.6 2.6 13.2M11.4 11.6l2 1.6"/>"#
        }
        "kind-feature" => r#"<path d="M8 1.8l1.6 4.6L14.2 8l-4.6 1.6L8 14.2l-1.6-4.6L1.8 8l4.6-1.6z"/>"#,
        "kind-improvement" => r#"<circle cx="8" cy="8" r="6"/><path d="M8 11V5M5.5 7.5 8 5l2.5 2.5"/>"#,
        "plus" => r#"<path d="M8 3v10M3 8h10"/>"#,
        "minus" => r#"<path d="M3 8h10"/>"#,
        "search" => r#"<circle cx="7" cy="7" r="4.2"/><path d="M10.2 10.2 13.5 13.5"/>"#,
        "compose" => r#"<path d="M7.5 3H3v10h10V8.5M7 9l6-6"/>"#,
        "dots" => {
            r##"<g fill="#000" stroke="none"><circle cx="3.5" cy="8" r="1.2"/><circle cx="8" cy="8" r="1.2"/><circle cx="12.5" cy="8" r="1.2"/></g>"##
        }
        "close" => r#"<path d="M4 4l8 8M12 4l-8 8"/>"#,
        "gear" => {
            r#"<circle cx="8" cy="8" r="4.2"/><circle cx="8" cy="8" r="1.6"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6 5 5M11 11l1.4 1.4M12.4 3.6 11 5M5 11l-1.4 1.4"/>"#
        }
        "chevron" => r#"<path d="M6 4l4 4-4 4"/>"#,
        "back" => r#"<path d="M10 4l-4 4 4 4"/>"#,
        "kanban" => r#"<rect x="2.5" y="3" width="11" height="10" rx="1.5"/><path d="M6.2 3v10M9.8 3v10"/>"#,
        "list" => {
            r##"<g fill="#000" stroke="none"><circle cx="3" cy="4.5" r="1"/><circle cx="3" cy="8" r="1"/><circle cx="3" cy="11.5" r="1"/></g><path d="M6 4.5h7.5M6 8h7.5M6 11.5h7.5"/>"##
        }
        "archive" => r#"<rect x="2" y="3" width="12" height="3" rx="0.8"/><path d="M3 6v7h10V6M6.5 9h3"/>"#,
        "alert" => {
            r##"<circle cx="8" cy="8" r="5.8"/><path d="M8 5v3.6"/><circle cx="8" cy="10.8" r="0.8" fill="#000" stroke="none"/>"##
        }
        "filter" => r#"<path d="M3 5h10M5 8h6M7 11h2"/>"#,
        "sliders" => {
            r#"<path d="M2.5 4.5h2.1M7.4 4.5h6.1M2.5 8h6.6M11.9 8h1.6M2.5 11.5h1.1M6.4 11.5h7.1"/><circle cx="6" cy="4.5" r="1.4"/><circle cx="10.5" cy="8" r="1.4"/><circle cx="5" cy="11.5" r="1.4"/>"#
        }
        "half" => r##"<circle cx="8" cy="8" r="5.8"/><path d="M8 2.2a5.8 5.8 0 0 1 0 11.6z" fill="#000"/>"##,
        _ => return None,
    })
}

/// Semua nama icon UI; dipakai test supaya tiap nama punya SVG.
#[cfg(test)]
pub const UI_ICONS: [&str; 27] = [
    "gear",
    "home",
    "grid",
    "layers",
    "cube",
    "tag",
    "calendar",
    "check",
    "kind-task",
    "kind-bug",
    "kind-feature",
    "kind-improvement",
    "plus",
    "compose",
    "dots",
    "close",
    "chevron",
    "kanban",
    "list",
    "archive",
    "alert",
    "filter",
    "sliders",
    "half",
    "minus",
    "back",
    "search",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_icons_resolve() {
        let assets = AppAssets::new();
        let star = assets.load(&project_icon_path("star")).unwrap().unwrap();
        assert!(String::from_utf8_lossy(&star).contains(symbol("star.fill")));
        // Nama yang tidak dikenal dan icon kosong jadi folder.
        assert_eq!(symbol("tidak.ada"), symbol("folder.fill"));
        assert!(!symbol("folder.fill").is_empty());
        assert!(assets.load(&ui_path("home")).unwrap().is_some());
        assert!(is_emoji("🚀"));
        assert!(!is_emoji("star.fill"));
    }

    #[test]
    fn app_icons_resolve() {
        let assets = AppAssets::new();
        for (name, _) in APP_ICONS {
            let png = assets.load(&app_icon_path(name)).unwrap().unwrap();
            assert!(png.starts_with(b"\x89PNG"), "{name}");
        }
        assert_eq!(APP_ICONS.len(), 20);
        assert_eq!(app_icon_name(""), DEFAULT_ICON);
        assert_eq!(app_icon_name("tidak-ada"), DEFAULT_ICON);
        assert_eq!(app_icon_name("stack-light"), "stack-light");
    }

    #[test]
    fn icons_resolve() {
        let assets = AppAssets::new();
        for name in UI_ICONS {
            let svg = assets.load(&ui_path(name)).unwrap().unwrap_or_else(|| panic!("icon {name} tidak ada"));
            let text = String::from_utf8_lossy(&svg).into_owned();
            // SVG harus bisa di-parse renderer (gpui memakai usvg) dan tidak kosong.
            let tree = usvg::Tree::from_str(&text, &usvg::Options::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(tree.root().has_children(), "{name}");
        }
        assert!(assets.load(&ui_path("tidak-ada")).unwrap().is_none());
    }
}
