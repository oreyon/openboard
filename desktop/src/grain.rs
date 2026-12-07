//! Grain tema: port `grain_tile` dari `linux/src/ui.rs`. Tile 128 px dengan seed yang sama
//! (jadi polanya sama dengan app GTK dan Mac), digambar berulang 64 x 64 px di atas gradient.
//! Gambarnya dibuat sekali per (gelap, kekuatan) lalu di-cache; render hanya mengulang sprite.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

/// Sisi tile dalam piksel gambar.
pub const SIDE: usize = 128;
/// Sisi tile di layar (`background-size: 64px 64px` di GTK).
const TILE: f32 = 64.0;

/// Piksel RGBA (straight alpha) tile grain untuk kekuatan `permille`. Bintik putih di latar gelap,
/// hitam di latar terang; hitungannya persis `grain_tile` GTK.
pub fn pixels(dark: bool, permille: i64) -> Vec<u8> {
    let strength = permille as f64 / 1000.0 * if dark { 0.08 } else { 0.14 };
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for _ in 0..SIDE * SIDE {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let noise = (state >> 56) as f64 / 255.0;
        let (shade, amount) = if dark { (255, noise) } else { (0, 1.0 - noise) };
        out.extend([shade, shade, shade, (amount * strength * 255.0) as u8]);
    }
    out
}

/// Cache tile per (gelap, permil). `RenderImage` dengan id yang sama dipakai ulang, jadi atlas GPU
/// tidak menerima upload baru tiap frame.
#[derive(Default)]
pub struct GrainCache(HashMap<(bool, i64), Arc<RenderImage>>);

impl GrainCache {
    pub fn tile(&mut self, dark: bool, permille: i64) -> Option<Arc<RenderImage>> {
        if permille <= 0 {
            return None;
        }
        let image = self.0.entry((dark, permille)).or_insert_with(|| {
            // Data abu-abu: urutan RGBA dan BGRA yang diharapkan `RenderImage` sama saja.
            let buffer = image::RgbaImage::from_raw(SIDE as u32, SIDE as u32, pixels(dark, permille))
                .expect("ukuran buffer grain");
            Arc::new(RenderImage::new([image::Frame::new(buffer)]))
        });
        Some(image.clone())
    }
}

/// Lapisan grain yang memenuhi parent (parent harus `relative`); taruh sebagai child pertama supaya
/// tergambar di bawah isi.
pub fn layer(tile: Arc<RenderImage>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let side = px(TILE);
            let mut y = bounds.origin.y;
            while y < bounds.bottom() {
                let mut x = bounds.origin.x;
                while x < bounds.right() {
                    let tile_bounds = Bounds::new(point(x, y), size(side, side));
                    // Gagal menggambar grain tidak penting; lapisan ini hanya hiasan.
                    window.paint_image(tile_bounds, bounds, Corners::default(), tile.clone(), 0, false).ok();
                    x += side;
                }
                y += side;
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::{GrainCache, SIDE, pixels};

    #[test]
    fn grain_tile_matches_gtk() {
        // Dihitung terpisah (Node BigInt) dari LCG yang sama: noise piksel pertama = 44/255,
        // lalu 170, 179, 188, 55, 100.
        let alpha = |dark, permille| pixels(dark, permille).chunks(4).take(6).map(|p| p[3]).collect::<Vec<_>>();
        assert_eq!(alpha(true, 1000), [3, 13, 14, 15, 4, 8]);
        assert_eq!(alpha(false, 1000), [29, 11, 10, 9, 28, 21]);
        assert_eq!(alpha(true, 200), [0, 2, 2, 3, 0, 1]);
        let dark = pixels(true, 1000);
        assert_eq!(&dark[..3], &[255, 255, 255]);
        let light = pixels(false, 1000);
        assert_eq!(&light[..3], &[0, 0, 0]);
        assert_eq!(dark.len(), SIDE * SIDE * 4);
    }

    #[test]
    fn no_tile_without_grain() {
        let mut cache = GrainCache::default();
        assert!(cache.tile(true, 0).is_none());
        let a = cache.tile(false, 200).unwrap();
        let b = cache.tile(false, 200).unwrap();
        assert_eq!(a.id, b.id);
    }
}
