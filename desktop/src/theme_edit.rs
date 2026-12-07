//! Logika editor tema tanpa GPUI: handle warna di field, preset, wave (kekuatan tema), dan dial
//! (grain). Port dari `linux/src/pickers.rs` (`theme_editor`, `Draft`) dan `linux/src/ui.rs` (`Hsb`);
//! angkanya harus sama dengan app GTK. Widget dan gambarnya di `theme_editor.rs`.

use std::f64::consts::PI;

use openboard_core::Project;

use crate::theme::{Rgb, theme_colors};

/// Warna sebagai hue, saturation, dan brightness, masing-masing 0 sampai 1: yang digerakkan handle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsb(pub f64, pub f64, pub f64);

impl Hsb {
    pub fn of(c: Rgb) -> Hsb {
        let (max, min) = (c.0.max(c.1).max(c.2), c.0.min(c.1).min(c.2));
        let d = max - min;
        let hue = if d == 0.0 {
            0.0
        } else if max == c.0 {
            ((c.1 - c.2) / d).rem_euclid(6.0)
        } else if max == c.1 {
            (c.2 - c.0) / d + 2.0
        } else {
            (c.0 - c.1) / d + 4.0
        };
        Hsb(hue / 6.0, if max == 0.0 { 0.0 } else { d / max }, max)
    }

    pub fn rgb(self) -> Rgb {
        let h = self.0.rem_euclid(1.0) * 6.0;
        let f = |n: f64| {
            let k = (n + h).rem_euclid(6.0);
            self.2 - self.2 * self.1 * k.min(4.0 - k).clamp(0.0, 1.0)
        };
        Rgb(f(5.0), f(3.0), f(1.0))
    }
}

/// Preset warna, sembilan per halaman: vivid, pastel, dan neutral.
pub const PRESETS: [&[&str]; 3] = [
    &["#E5484D", "#F76B15", "#FFC53D", "#46A758", "#12A594", "#0090FF", "#3E63DD", "#8E4EC6", "#D6409F"],
    &["#F4C2C2", "#F8D5B5", "#F6E7A8", "#C8E6C0", "#B8E3DC", "#BBD8F2", "#C9C8F2", "#DCC6EE", "#F1C4DD"],
    &["#FFFFFF", "#E4E4E4", "#C4C4C4", "#9C9C9C", "#747474", "#4E4E4E", "#2C2C2C", "#000000"],
];
pub const PAGE_NAMES: [&str; 3] = ["Vivid", "Pastel", "Neutral"];

/// Batas handle di field, sama dengan GTK: paling banyak tiga warna.
const MAX_HANDLES: usize = 3;

/// Draft editor tema: project yang sedang diedit dan handle-nya. `opened` adalah keadaan saat dibuka,
/// dipakai untuk tahu apakah ada perubahan.
#[derive(Clone, Debug)]
pub struct Draft {
    pub project: Project,
    /// Warna tema sebagai handle field; yang pertama adalah handle besar.
    pub handles: Vec<Hsb>,
    pub selected: usize,
    pub page: usize,
    opened: Project,
}

impl Draft {
    /// Membuka editor untuk `project`. Handle diambil dari warna tema (paling banyak tiga); warna
    /// project lalu ditulis ulang dari handle, dan hasilnya jadi keadaan "dibuka".
    pub fn new(project: Project, dark: bool) -> Draft {
        let handles = theme_colors(&project, dark).into_iter().take(MAX_HANDLES).map(Hsb::of).collect();
        let mut draft = Draft { project: project.clone(), handles, selected: 0, page: 0, opened: project };
        draft.sync();
        draft.opened = draft.project.clone();
        draft
    }

    /// Menulis handle ke warna project. Dipanggil di akhir setiap fungsi yang mengubah handle.
    pub fn sync(&mut self) {
        self.project.theme_colors = self.handles.iter().map(|handle| handle.rgb().css()).collect();
    }

    /// Menambah handle baru (sampai tiga) dan memilihnya.
    pub fn add(&mut self) {
        if let Some(&last) = self.handles.last()
            && self.handles.len() < MAX_HANDLES
        {
            self.handles.push(Hsb((last.0 + 0.18).rem_euclid(1.0), last.1.max(0.35), last.2));
            self.selected = self.handles.len() - 1;
        }
        self.sync();
    }

    /// Menghapus handle yang terpilih, tapi tidak pernah yang terakhir.
    pub fn remove(&mut self) {
        if self.handles.len() > 1 {
            let at = self.selected.min(self.handles.len() - 1);
            self.handles.remove(at);
            self.selected = self.selected.min(self.handles.len() - 1);
        }
        self.sync();
    }

    /// Tekan di `(x, y)`: handle dalam 28 px yang terdekat jadi terpilih; kalau tidak ada, pilihan
    /// tetap. Mengembalikan indeks handle yang dipilih, yang akan digerakkan `drag`.
    pub fn press(&mut self, x: f64, y: f64, frame: (f64, f64, f64)) -> usize {
        let near = |handle: &Hsb| {
            let (hx, hy) = handle_point(*handle, frame);
            (hx - x).hypot(hy - y)
        };
        let nearest = (0..self.handles.len())
            .filter(|i| near(&self.handles[*i]) < 28.0)
            .min_by(|a, b| near(&self.handles[*a]).total_cmp(&near(&self.handles[*b])));
        self.selected = nearest.unwrap_or(self.selected);
        self.selected
    }

    /// Menggeser handle `index` ke titik `(x, y)` di field.
    pub fn drag(&mut self, index: usize, x: f64, y: f64, frame: (f64, f64, f64)) {
        let (hue, saturation) = hue_and_saturation(x, y, frame);
        move_handle(&mut self.handles, index, hue, saturation);
        self.sync();
    }

    /// Warna preset dipilih: intensity 0 naik ke 50 supaya warnanya terlihat, lalu handle diwarnai.
    pub fn swatch(&mut self, color: Rgb) {
        if self.project.theme_intensity == 0 {
            self.project.theme_intensity = 50;
        }
        recolor(&mut self.handles, Hsb::of(color));
        self.sync();
    }

    /// Tombol "No color": tint dimatikan dengan intensity 0.
    pub fn no_color(&mut self) {
        self.project.theme_intensity = 0;
        self.sync();
    }

    /// Project kalau ada perubahan dibanding saat dibuka; `None` kalau tidak ada.
    pub fn changed(&self) -> Option<&Project> {
        (self.project != self.opened).then_some(&self.project)
    }
}

/// Pusat field dan jari-jari tempat warna tersaturasi penuh, dari lebar dan tinggi area.
pub fn field_frame(w: f64, h: f64) -> (f64, f64, f64) {
    (w / 2.0, h / 2.0, w.min(h) / 2.0 - 18.0)
}

/// Sudut dari pusat memilih hue, jaraknya dari pusat memilih saturation.
pub fn hue_and_saturation(x: f64, y: f64, (cx, cy, radius): (f64, f64, f64)) -> (f64, f64) {
    let (dx, dy) = (x - cx, cy - y);
    (dy.atan2(dx).rem_euclid(2.0 * PI) / (2.0 * PI), (dx.hypot(dy) / radius).min(1.0))
}

/// Titik di field untuk sebuah handle.
pub fn handle_point(handle: Hsb, (cx, cy, radius): (f64, f64, f64)) -> (f64, f64) {
    let (angle, distance) = (handle.0 * 2.0 * PI, handle.1 * radius);
    (cx + angle.cos() * distance, cy - angle.sin() * distance)
}

/// Memindah handle `index` ke titik field. Handle besar memutar seluruh set supaya warnanya tetap
/// harmonis; handle kecil bergerak sendiri.
pub fn move_handle(handles: &mut [Hsb], index: usize, hue: f64, saturation: f64) {
    if index > 0 {
        if let Some(handle) = handles.get_mut(index) {
            (handle.0, handle.1) = (hue, saturation);
        }
        return;
    }
    let Some(&first) = handles.first() else { return };
    let (turn, reach) = (hue - first.0, saturation - first.1);
    for (at, handle) in handles.iter_mut().enumerate() {
        *handle = if at == 0 {
            Hsb(hue, saturation, handle.2)
        } else {
            Hsb((handle.0 + turn).rem_euclid(1.0), (handle.1 + reach).clamp(0.0, 1.0), handle.2)
        };
    }
}

/// Memindah handle pertama ke `swatch` dan memutar yang lain bersamanya, dengan jarak tetap. Swatch
/// netral membuat setiap handle jadi abu-abu itu.
pub fn recolor(handles: &mut [Hsb], swatch: Hsb) {
    let Some(&first) = handles.first() else { return };
    for handle in handles.iter_mut() {
        *handle = if swatch.1 < 0.05 {
            Hsb(handle.0, 0.0, swatch.2)
        } else {
            Hsb(
                (swatch.0 + handle.0 - first.0).rem_euclid(1.0),
                (swatch.1 + handle.1 - first.1).clamp(0.15, 1.0),
                swatch.2,
            )
        };
    }
    handles[0] = swatch;
}

/// Nilai wave (0 sampai 100) dari posisi x di area selebar `width`. Ujung kiri 0, ujung kanan 100.
pub fn wave_value(x: f64, width: f64) -> i64 {
    let travel = (width - 22.0).max(1.0);
    (((x - 11.0) / travel).clamp(0.0, 1.0) * 100.0).round() as i64
}

/// Nilai dial grain (0 sampai 100) dari titik (x, y) relatif ke pusat dial (38, 38). Lurus ke atas
/// 50; ujung kiri 0, ujung kanan 100.
pub fn dial_value(x: f64, y: f64) -> i64 {
    let degrees = (x - 38.0).atan2(38.0 - y).to_degrees().clamp(-150.0, 150.0);
    ((degrees / 150.0 + 1.0) * 50.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use openboard_core::ThemeMode;

    fn hexes(handles: &[Hsb]) -> Vec<String> {
        handles.iter().map(|handle| handle.rgb().css()).collect()
    }

    fn project(colors: &[&str]) -> Project {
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
            theme_mode: ThemeMode::Auto,
            theme_intensity: 50,
            theme_grain: 0,
        }
    }

    #[test]
    fn hue_saturation_brightness_round_trips() {
        for hex in ["#E5484D", "#12A594", "#3E63DD", "#FFFFFF", "#000000", "#747474"] {
            let color = Rgb::hex(hex).unwrap();
            assert_eq!(Hsb::of(color).rgb().css(), hex);
        }
        assert_eq!(Hsb(0.0, 1.0, 1.0).rgb().css(), "#FF0000");
        assert_eq!(Hsb(1.0 / 3.0, 1.0, 1.0).rgb().css(), "#00FF00");
    }

    #[test]
    fn a_point_of_the_field_and_its_color_agree() {
        let frame = field_frame(312.0, 230.0);
        for handle in [Hsb(0.0, 1.0, 0.9), Hsb(0.3, 0.5, 0.9), Hsb(0.75, 0.2, 0.9)] {
            let (x, y) = handle_point(handle, frame);
            let (hue, saturation) = hue_and_saturation(x, y, frame);
            assert!((hue - handle.0).abs() < 1e-9 && (saturation - handle.1).abs() < 1e-9);
        }
        // Past the edge the color is fully saturated, not more.
        assert_eq!(hue_and_saturation(10_000.0, 115.0, frame).1, 1.0);
    }

    #[test]
    fn the_big_handle_turns_the_set_and_a_small_one_moves_alone() {
        let mut handles = vec![Hsb(0.1, 0.5, 0.9), Hsb(0.3, 0.6, 0.8)];
        move_handle(&mut handles, 0, 0.9, 0.7);
        assert!((handles[1].0 - 0.1).abs() < 1e-9 && (handles[1].1 - 0.8).abs() < 1e-9 && handles[1].2 == 0.8);
        move_handle(&mut handles, 1, 0.5, 0.2);
        assert!(handles[0] == Hsb(0.9, 0.7, 0.9) && handles[1] == Hsb(0.5, 0.2, 0.8));
    }

    #[test]
    fn a_swatch_recolors_every_handle_and_keeps_their_spacing() {
        let blue = Hsb::of(Rgb::hex("#0090FF").unwrap());
        let mut handles = vec![Hsb(0.0, 0.8, 0.9), Hsb(0.25, 0.8, 0.9)];
        recolor(&mut handles, blue);
        assert_eq!(hexes(&handles)[0], "#0090FF");
        assert!((handles[1].0 - (blue.0 + 0.25)).abs() < 1e-9);
        // A gray swatch makes every handle that gray.
        recolor(&mut handles, Hsb::of(Rgb::hex("#747474").unwrap()));
        assert_eq!(hexes(&handles), ["#747474", "#747474"]);
    }

    #[test]
    fn adds_and_removes_handles() {
        let mut draft = Draft::new(project(&["#FF0000"]), false);
        assert_eq!(draft.handles.len(), 1);
        assert!(draft.changed().is_none());
        // Batas bawah: satu handle tidak bisa dihapus.
        draft.remove();
        assert_eq!(draft.handles.len(), 1);
        // Batas atas: tidak lebih dari tiga.
        draft.add();
        draft.add();
        draft.add();
        assert_eq!(draft.handles.len(), 3);
        assert_eq!(draft.project.theme_colors.len(), 3);
        assert!(draft.changed().is_some());
        draft.remove();
        assert_eq!(draft.handles.len(), 2);
        assert_eq!(draft.selected, 1);
    }

    #[test]
    fn wave_and_dial_values() {
        // Wave: ujung kiri 0, ujung kanan 100, dan di luar area tetap dijepit.
        assert_eq!(wave_value(11.0, 312.0), 0);
        assert_eq!(wave_value(301.0, 312.0), 100);
        assert_eq!(wave_value(-50.0, 312.0), 0);
        assert_eq!(wave_value(1000.0, 312.0), 100);
        // Dial: lurus ke atas 50; sudut ekstrem dijepit di 0 dan 100.
        assert_eq!(dial_value(38.0, 0.0), 50);
        assert_eq!(dial_value(37.0, 1038.0), 0);
        assert_eq!(dial_value(39.0, 1038.0), 100);
    }
}
