//! What the app carries inside itself, so a bare binary (a release download, `cargo run`) looks the
//! same as an installed one: the Inter font (SIL OFL, `fonts/Inter-LICENSE.txt`) and the app icons.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

use gtk4::glib;

const APP_ID: &str = "io.github.igorsyrbu.OpenBoard";
const INTER: &[u8] = include_bytes!("../fonts/InterVariable.ttf");

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        /// The app icons to choose from in Settings, by name.
        pub const ICONS: &[(&str, &[u8])] =
            &[$(($name, include_bytes!(concat!("../../site/shared/icons/", $name, ".png")))),*];
    };
}
icons!(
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

#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
    #[cfg(windows)]
    fn FcConfigCreate() -> *mut c_void;
    #[cfg(windows)]
    fn FcConfigDestroy(config: *mut c_void);
    #[cfg(windows)]
    fn FcConfigParseAndLoadFromMemory(config: *mut c_void, buffer: *const c_char, complain: c_int) -> c_int;
    #[cfg(windows)]
    fn FcConfigBuildFonts(config: *mut c_void) -> c_int;
    #[cfg(windows)]
    fn FcConfigSetCurrent(config: *mut c_void) -> c_int;
}

/// Inter as a file, which fontconfig needs; none when it couldn't be written.
fn font_file() -> Option<PathBuf> {
    let path = glib::user_cache_dir().join("OpenBoard/InterVariable.ttf");
    let current = std::fs::metadata(&path).is_ok_and(|m| m.len() == INTER.len() as u64);
    if !current && std::fs::create_dir_all(path.with_file_name("")).and_then(|_| std::fs::write(&path, INTER)).is_err()
    {
        return None;
    }
    Some(path)
}

/// Makes Inter available to this process only (fontconfig's app fonts); nothing is installed.
/// Call before GTK starts, so Pango's font map sees it. Fails quietly: the desktop font stands in.
#[cfg(not(windows))]
pub fn load_font() {
    if let Some(path) = font_file() {
        // Safe: a null config means the current one.
        unsafe { add_font(std::ptr::null_mut(), &path) };
    }
}

/// Adds the fonts in `file` to a fontconfig config; false when it couldn't.
unsafe fn add_font(config: *mut c_void, file: &Path) -> bool {
    let Ok(file) = CString::new(file.to_string_lossy().as_bytes()) else { return false };
    // Safe: the string outlives the call.
    unsafe { FcConfigAppFontAddFile(config, file.as_ptr()) != 0 }
}

/// The fonts of Windows' own the app uses beside Inter, the fallbacks in order. One that isn't there
/// is skipped. A script missing here shows as boxes.
#[cfg(windows)]
const WINDOWS_FONTS: &[&str] = &[
    "segoeui.ttf", // the interface, Arabic, Hebrew
    "segoeuib.ttf",
    "segoeuii.ttf",
    "segoeuiz.ttf",
    "consola.ttf", // code
    "consolab.ttf",
    "consolai.ttf",
    "consolaz.ttf",
    "seguiemj.ttf", // emoji, symbols
    "seguisym.ttf",
    "msyh.ttc", // Chinese
    "msyhbd.ttc",
    "msjh.ttc",
    "msjhbd.ttc",
    "YuGothR.ttc", // Japanese
    "YuGothB.ttc",
    "malgun.ttf", // Korean
    "malgunbd.ttf",
    "LeelawUI.ttf", // Thai, Lao, Khmer
    "LeelaUIb.ttf",
    "Nirmala.ttf", // Indian scripts; a .ttc on newer Windows
    "NirmalaB.ttf",
    "Nirmala.ttc",
];

/// What fontconfig's own files would say: what the generic families are, and how to slant a font that
/// has no italics (Inter).
#[cfg(windows)]
const FONT_RULES: &str = "<fontconfig>    <alias><family>monospace</family><prefer><family>Consolas</family></prefer></alias>    <alias><family>sans-serif</family><prefer><family>Segoe UI</family></prefer></alias>    <alias><family>emoji</family><prefer><family>Segoe UI Emoji</family></prefer></alias>    <match target=\"font\">    <test name=\"slant\"><const>roman</const></test>    <test target=\"pattern\" name=\"slant\" compare=\"not_eq\"><const>roman</const></test>    <edit name=\"matrix\" mode=\"assign\"><times><name>matrix</name>    <matrix><double>1</double><double>0.2</double><double>0</double><double>1</double></matrix></times></edit>    <edit name=\"slant\" mode=\"assign\"><const>oblique</const></edit>    </match>    </fontconfig>";

/// Has Pango draw with fontconfig, as on Linux, and tells fontconfig about a handful of fonts. Pango's
/// own Windows backend reads every installed font first, a second with 1,400 of them. Nothing is
/// installed. Call before GTK starts; Pango keeps its own backend if this fails.
#[cfg(windows)]
pub fn load_font() {
    unsafe extern "C" {
        fn _putenv(setting: *const c_char) -> c_int;
    }
    let Some(windows) = std::env::var_os("windir") else { return };
    let folder = Path::new(&windows).join("Fonts");
    let Ok(rules) = CString::new(FONT_RULES) else { return };
    // Safe: no other thread runs yet, the strings outlive the calls, and the config is freed only
    // while it isn't the current one.
    unsafe {
        let config = FcConfigCreate();
        if config.is_null() {
            return;
        }
        let mut ready =
            FcConfigParseAndLoadFromMemory(config, rules.as_ptr(), 0) != 0 && FcConfigBuildFonts(config) != 0;
        if ready {
            if let Some(inter) = font_file() {
                add_font(config, &inter);
            }
            // Every one of them is tried; the app can't do without Segoe UI, the first.
            let added: Vec<bool> = WINDOWS_FONTS.iter().map(|name| add_font(config, &folder.join(name))).collect();
            ready = added[0] && FcConfigSetCurrent(config) != 0;
        }
        if !ready {
            FcConfigDestroy(config);
            return;
        }
        // Not `set_var`: Pango reads the C library's copy of the environment, which that leaves alone.
        _putenv(c"PANGOCAIRO_BACKEND=fontconfig".as_ptr());
    }
}

/// The app icon `name` (or the default) as a texture, for the sidebar.
pub fn icon_texture(name: &str) -> Option<gtk4::gdk::Texture> {
    let bytes = ICONS.iter().find(|(n, _)| *n == name).map_or(ICONS[4].1, |(_, b)| b);
    gtk4::gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()
}

/// Where launchers look for the app icon.
pub fn icon_path() -> PathBuf {
    glib::user_data_dir().join(format!("icons/hicolor/256x256/apps/{APP_ID}.png"))
}

/// Writes the icon `name` where launchers look for it.
pub fn set_icon(name: &str) -> std::io::Result<()> {
    let bytes = ICONS.iter().find(|(n, _)| *n == name).map_or(ICONS[4].1, |(_, b)| b);
    let path = icon_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}

/// The first run of a bare binary puts the chosen (or default) icon in place; a chosen one stays.
pub fn ensure_icon(chosen: &str) {
    if !icon_path().exists() {
        let _ = set_icon(if chosen.is_empty() { DEFAULT_ICON } else { chosen });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn carries_the_font_and_every_icon() {
        assert!(super::INTER.len() > 100_000);
        assert_eq!(super::ICONS[4].0, super::DEFAULT_ICON);
        assert!(super::ICONS.iter().all(|(_, png)| png.starts_with(b"\x89PNG")));
    }
}
