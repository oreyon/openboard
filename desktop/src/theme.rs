//! Warna app: port dari `linux/src/ui.rs` (`Rgb`, `theme_colors`, `stylesheet`) tanpa CSS; grain di `grain.rs`.
//! Mode gelap jadi parameter, bukan thread-local seperti di app GTK.

use gpui_kit::{Background, Hsla, Rgba, linear_color_stop, linear_gradient};
use openboard_core::{Project, ThemeMode};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb(pub f64, pub f64, pub f64);

impl From<Rgb> for Hsla {
    fn from(color: Rgb) -> Self {
        color.rgba().into()
    }
}

impl Rgb {
    pub fn hex(text: &str) -> Option<Rgb> {
        let digits = text.strip_prefix('#').unwrap_or(text);
        if digits.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(digits, 16).ok()?;
        Some(Rgb(((v >> 16) & 255) as f64 / 255.0, ((v >> 8) & 255) as f64 / 255.0, (v & 255) as f64 / 255.0))
    }

    pub fn gray(v: f64) -> Rgb {
        Rgb(v, v, v)
    }

    pub fn mix(self, o: Rgb, t: f64) -> Rgb {
        Rgb(self.0 + (o.0 - self.0) * t, self.1 + (o.1 - self.1) * t, self.2 + (o.2 - self.2) * t)
    }

    /// `#RRGGBB`, sama dengan `Rgb::css` di app GTK; dipakai editor tema dan test untuk membandingkan angka.
    pub fn css(self) -> String {
        let b = |c: f64| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02X}{:02X}{:02X}", b(self.0), b(self.1), b(self.2))
    }

    /// Warna sistem macOS untuk sebuah token, terang atau gelap. Token tak dikenal jadi gray.
    pub fn token(token: &str, dark: bool) -> Rgb {
        let (light, dark_hex) = match token {
            "indigo" => ("5856D6", "5E5CE6"),
            "blue" => ("007AFF", "0A84FF"),
            "teal" => ("59ADC4", "6AC4DC"),
            "green" => ("28CD41", "32D74B"),
            "yellow" => ("FFCC00", "FFD60A"),
            "orange" => ("FF9500", "FF9F0A"),
            "red" => ("FF3B30", "FF453A"),
            "pink" => ("FF2D55", "FF375F"),
            "purple" => ("AF52DE", "BF5AF2"),
            _ => ("8E8E93", "98989D"),
        };
        Rgb::hex(if dark { dark_hex } else { light }).unwrap_or(Rgb::gray(0.55))
    }

    /// Warna GPUI opaque, dibulatkan ke 8 bit seperti CSS supaya sama dengan app GTK.
    pub fn rgba(self) -> Rgba {
        self.alpha(1.0)
    }

    pub fn alpha(self, a: f32) -> Rgba {
        let q = |c: f64| ((c.clamp(0.0, 1.0) * 255.0).round() / 255.0) as f32;
        Rgba { r: q(self.0), g: q(self.1), b: q(self.2), a }
    }
}

/// Warna accent dari settings: token sistem, `system` (dan kosong) jadi blue.
pub fn accent(setting: &str, dark: bool) -> Rgb {
    match setting {
        "" | "system" => Rgb::token("blue", dark),
        token => Rgb::token(token, dark),
    }
}

/// Warna theme sebuah project, atau token warnanya kalau belum diatur.
pub fn theme_colors(project: &Project, dark: bool) -> Vec<Rgb> {
    let colors: Vec<Rgb> = project.theme_colors.iter().filter_map(|c| Rgb::hex(c)).collect();
    if colors.is_empty() { vec![Rgb::token(&project.color, dark)] } else { colors }
}

/// Semua warna satu project dan satu appearance. Gradient GPUI hanya dua warna, jadi window dan
/// halaman memakai stop pertama dan terakhir; stop tengah tetap disimpan untuk warna rata.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Sidebar gelap atau terang; bisa beda dengan `dark` karena `ThemeMode` per project.
    pub side_dark: bool,
    pub win: [Rgb; 3],
    pub sidebar_fg: Rgb,
    pub page_a: Rgb,
    pub page_c: Rgb,
    pub page: Rgb,
    pub page_fg: Rgb,
    pub lane: Rgb,
    pub card: Rgb,
    /// Border: hitam atau putih dengan alpha 0.10.
    pub border: Rgba,
    pub accent: Rgb,
    /// Kekuatan grain (permil) di window dan di halaman; 0 berarti tanpa grain. Angkanya sama
    /// dengan `stylesheet` GTK: window `theme_grain x 10`, halaman setengahnya dan hanya bila ada wash.
    pub window_grain: i64,
    pub page_grain: i64,
}

impl Palette {
    /// Angka sama dengan `stylesheet` di app GTK (dan `ThemeBackground` di Mac): sidebar mengambil
    /// gradient sebesar 0.25 + 0.55 x intensity, halaman wash 0.22 x intensity.
    pub fn new(project: Option<&Project>, dark: bool) -> Palette {
        let percent = project.map(|p| p.theme_grain.clamp(0, 100)).unwrap_or(0);
        let (colors, mode, intensity) = match project {
            Some(p) => (theme_colors(p, dark), p.theme_mode, p.theme_intensity.clamp(0, 100) as f64 / 100.0),
            None => (vec![Rgb::gray(0.5)], ThemeMode::Auto, 0.0),
        };
        let stops = match colors.as_slice() {
            [a] => [*a, *a, *a],
            [a, b] => [*a, a.mix(*b, 0.5), *b],
            [a, b, c, ..] => [*a, *b, *c],
            [] => [Rgb::gray(0.5); 3],
        };
        let side_dark = match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::Auto => dark,
        };
        let base = Rgb::gray(if side_dark { 0.13 } else { 0.965 });
        let strength = (0.25 + 0.55 * intensity) * if side_dark { 0.8 } else { 1.0 };
        let win = stops.map(|s| base.mix(s, strength));
        let page_base = Rgb::gray(if dark { 0.196 } else { 0.925 });
        let wash = intensity * if dark { 0.55 } else { 0.7 } * 0.22;
        let pages = stops.map(|s| page_base.mix(s, wash));
        let page = pages[1];
        let fg = |is_dark: bool| Rgb::hex(if is_dark { "#F5F5F7" } else { "#1D1D1F" }).unwrap_or(Rgb::gray(0.5));
        Palette {
            dark,
            side_dark,
            win,
            sidebar_fg: fg(side_dark),
            page_a: pages[0],
            page_c: pages[2],
            page,
            page_fg: fg(dark),
            lane: page.mix(Rgb::gray(0.0), if dark { 0.12 } else { 0.035 }),
            card: if dark { Rgb::gray(0.12) } else { Rgb::gray(1.0) },
            border: if dark { Rgb::gray(1.0).alpha(0.10) } else { Rgb::gray(0.0).alpha(0.10) },
            accent: Rgb::token("blue", dark),
            window_grain: percent * 10,
            page_grain: if wash > 0.0 { percent * 5 } else { 0 },
        }
    }

    /// Latar window (di belakang sidebar dan halaman), 135 derajat seperti CSS-nya.
    pub fn window_background(&self) -> Background {
        linear_gradient(135.0, linear_color_stop(self.win[0].rgba(), 0.0), linear_color_stop(self.win[2].rgba(), 1.0))
    }

    /// Latar kartu halaman.
    pub fn page_background(&self) -> Background {
        linear_gradient(135.0, linear_color_stop(self.page_a.rgba(), 0.0), linear_color_stop(self.page_c.rgba(), 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(colors: &[&str], mode: ThemeMode, intensity: i64) -> Project {
        Project {
            id: "p".into(),
            name: "P".into(),
            notes: String::new(),
            archived: false,
            sort_order: 0,
            created_at: 0,
            key: "P".into(),
            icon: String::new(),
            color: "indigo".into(),
            theme_colors: colors.iter().map(|c| c.to_string()).collect(),
            theme_mode: mode,
            theme_intensity: intensity,
            theme_grain: 0,
        }
    }

    #[test]
    fn token_light_and_dark() {
        assert_eq!(Rgb::token("blue", false).css(), "#007AFF");
        assert_eq!(Rgb::token("blue", true).css(), "#0A84FF");
        assert_eq!(Rgb::token("red", true).css(), "#FF453A");
        // Token tak dikenal jadi gray.
        assert_eq!(Rgb::token("magenta", false).css(), "#8E8E93");
        assert_eq!(Rgb::token("magenta", true).css(), "#98989D");
    }

    #[test]
    fn bad_hex_is_none() {
        assert_eq!(Rgb::hex("#12345"), None);
        assert_eq!(Rgb::hex("#1234567"), None);
        assert_eq!(Rgb::hex("#GGGGGG"), None);
        assert_eq!(Rgb::hex(""), None);
        assert_eq!(Rgb::hex("FF0000"), Some(Rgb(1.0, 0.0, 0.0)));
    }

    #[test]
    fn bad_theme_colors_fall_back_to_token() {
        let p = project(&["nope"], ThemeMode::Auto, 50);
        assert_eq!(theme_colors(&p, false), vec![Rgb::token("indigo", false)]);
    }

    #[test]
    fn red_full_intensity_light_sidebar() {
        // base 0.965, strength 0.25 + 0.55 x 1.0 = 0.8.
        // r = 0.965 + (1 - 0.965) x 0.8 = 0.993 -> 253.2 -> FD
        // g = b = 0.965 x (1 - 0.8) = 0.193 -> 49.2 -> 31
        let p = project(&["#FF0000"], ThemeMode::Light, 100);
        let palette = Palette::new(Some(&p), false);
        assert!(!palette.side_dark);
        for stop in palette.win {
            assert_eq!(stop.css(), "#FD3131");
        }
        // Halaman: base 0.925, wash 1.0 x 0.7 x 0.22 = 0.154.
        // r = 0.925 + 0.075 x 0.154 = 0.93655 -> 238.8 -> EF; g = b = 0.925 x 0.846 = 0.78255 -> 199.6 -> C8
        assert_eq!(palette.page.css(), "#EFC8C8");
        assert_eq!(palette.sidebar_fg.css(), "#1D1D1F");
        assert_eq!(palette.accent.css(), "#007AFF");
    }

    #[test]
    fn dark_mode_project_keeps_dark_sidebar_in_light_app() {
        let p = project(&["#FF0000"], ThemeMode::Dark, 0);
        let palette = Palette::new(Some(&p), false);
        assert!(palette.side_dark);
        // base 0.13, strength 0.25 x 0.8 = 0.2: r = 0.13 + 0.87 x 0.2 = 0.304 -> 77.5 -> 4E; g = b = 0.104 -> 26.5 -> 1B
        assert_eq!(palette.win[0].css(), "#4E1B1B");
        assert_eq!(palette.page.css(), "#ECECEC");
    }
}
