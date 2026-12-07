//! OpenBoard di GPUI. Satu executable: window tanpa argumen, command `openboard` dengan argumen.
//! Store default sama dengan command dan app GTK; `OPENBOARD_STORE` mengalahkannya.
// Di release tidak ada jendela console di belakang app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod board;
// Model teks editor notes.
mod buffer;
mod dates;
mod dialogs;
mod emoji;
mod env;
mod forms;
mod grain;
// Parser Markdown editor notes.
mod markdown;
mod menu;
mod notes;
mod pages;
mod palette;
mod panel;
mod parts;
/// Path SVG icon project (Phosphor, grid 256).
mod phosphor;
mod pickers;
mod project_form;
mod settings;
mod settings_dialog;
mod shortcuts;
mod sidebar;
mod state;
mod theme;
mod theme_edit;
mod theme_editor;
mod transfer;
#[cfg(test)]
mod ui_tests;
mod workspace;

use std::borrow::Cow;
use std::process::ExitCode;
use std::sync::Arc;

use gpui_kit::component::theme::Theme;
use gpui_kit::*;
use openboard_core::ProjectStore;

use crate::env::Config;
use crate::workspace::Workspace;

/// Inter yang sama dengan app GTK (SIL OFL).
const INTER: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");

fn main() -> ExitCode {
    // Argumen berarti command agent: selesai tanpa membuka window (di semua OS).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(openboard_core::cli::run(args));
    }
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("openboard-desktop: {message}");
            return ExitCode::from(2);
        }
    };
    let store = match open_store(&config) {
        Ok(store) => store,
        Err(message) => {
            eprintln!("openboard-desktop: {message}");
            return ExitCode::from(1);
        }
    };

    gpui_kit::application().with_assets(assets::AppAssets::new()).with_quit_mode(QuitMode::LastWindowClosed).run(
        move |cx| {
            gpui_kit::init(cx);
            parts::init(cx);
            dialogs::init(cx);
            panel::init(cx);
            pickers::init(cx);
            notes::init(cx);
            palette::init(cx);
            // Setelah `gpui_kit::init`: binding di dalam Input harus didaftarkan belakangan.
            shortcuts::init(cx);
            let family = load_font(cx);
            Theme::update(cx, |theme| theme.font_family = family.clone());

            let options = WindowOptions {
                // Wayland app_id / X11 WM_CLASS, sama dengan `StartupWMClass` di desktop file.
                app_id: Some("io.github.igorsyrbu.OpenBoard".into()),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.0), px(800.0)), cx))),
                // Lebih sempit dari ini notes di panel tinggal belasan piksel.
                window_min_size: Some(size(px(720.0), px(520.0))),
                titlebar: Some(TitlebarOptions { title: Some("OpenBoard".into()), ..Default::default() }),
                ..Default::default()
            };
            let startup_log = config.startup_log.clone();
            gpui_kit::open_window(options, cx, |window, cx| {
                if let Some(path) = startup_log {
                    // Frame pertama: dipakai F1.2 untuk mengukur waktu start.
                    window.on_next_frame(move |_, _| env::write_startup_log(&path));
                }
                cx.new(|cx| {
                    let mut workspace = Workspace::new(store, config.options, family, window, cx);
                    workspace.start_polling(cx);
                    workspace
                })
            })
            .expect("gagal membuka window");
            cx.activate(true);
        },
    );
    ExitCode::SUCCESS
}

fn open_store(config: &Config) -> Result<Arc<ProjectStore>, String> {
    let store = ProjectStore::open(config.store.clone()).map_err(|e| format!("tidak bisa membuka store: {e}"))?;
    if let Some(seed) = &config.seed {
        env::seed_if_empty(&store, seed)?;
    }
    Ok(store)
}

/// Daftarkan Inter dan kembalikan nama family yang dipakai.
fn load_font(cx: &mut App) -> SharedString {
    if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(INTER)]) {
        eprintln!("openboard-desktop: Inter gagal dimuat: {error}");
    }
    pick_family(&cx.text_system().all_font_names())
}

/// Nama family Inter beda per platform: `Inter Variable Text` di Windows (DirectWrite),
/// `Inter Variable` di Linux (cosmic-text). Kalau tidak ada sama sekali, pakai font sistem.
fn pick_family(names: &[String]) -> SharedString {
    let first_of = |wanted: &[&'static str]| wanted.iter().copied().find(|name| names.iter().any(|n| n == name));
    if let Some(name) = first_of(&["Inter Variable", "Inter Variable Text", "Inter"]) {
        return name.into();
    }
    let fallback: SharedString = if cfg!(windows) {
        "Segoe UI".into()
    } else {
        match first_of(&["Noto Sans", "DejaVu Sans", "Liberation Sans"]) {
            Some(name) => name.into(),
            None => names.first().cloned().unwrap_or_default().into(),
        }
    };
    eprintln!("openboard-desktop: family Inter tidak ditemukan, pakai {fallback}");
    fallback
}

#[cfg(test)]
mod tests {
    use super::pick_family;

    fn pick(names: &[&str]) -> String {
        pick_family(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>()).to_string()
    }

    #[test]
    fn inter_wins_over_system_fonts() {
        assert_eq!(pick(&["DejaVu Sans", "Inter Variable"]), "Inter Variable");
        assert_eq!(pick(&["Segoe UI", "Inter Variable Text"]), "Inter Variable Text");
    }

    #[cfg(windows)]
    #[test]
    fn without_inter_windows_uses_segoe() {
        assert_eq!(pick(&["Arial"]), "Segoe UI");
    }

    #[cfg(not(windows))]
    #[test]
    fn without_inter_uses_a_font_that_exists() {
        assert_eq!(pick(&["Liberation Sans", "DejaVu Sans"]), "DejaVu Sans");
        assert_eq!(pick(&["Ubuntu", "Unifont"]), "Ubuntu");
    }
}
