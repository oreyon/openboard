//! Data emoji untuk picker: kategori, daftar emoji, dan pencariannya. Tanpa GPUI, jadi bisa diuji
//! sendiri. Datanya `assets/emoji.tsv` (dibuat dari emojibase 17.0.0, lisensi di
//! `assets/emoji-LICENSE.txt`): satu emoji per baris, `<kategori>\t<emoji>\t<kata>`.

use std::sync::LazyLock;

/// Satu emoji di katalog.
pub struct Emoji {
    /// Indeks kategori, sama dengan urutan `CATEGORIES`.
    pub category: usize,
    /// Karakter emoji.
    pub text: &'static str,
    /// Nama dan kata kunci, huruf kecil, dipisah spasi.
    pub words: &'static str,
}

/// Nama kategori dan nama icon-nya, sama dengan category bar di app GTK dan Mac.
pub const CATEGORIES: [(&str, &str); 8] = [
    ("Smileys & People", "face.smiling"),
    ("Animals & Nature", "sun.max.fill"),
    ("Food & Drink", "cup.and.saucer.fill"),
    ("Activity", "medal"),
    ("Travel & Places", "car.fill"),
    ("Objects", "gift.fill"),
    ("Symbols", "heart.fill"),
    ("Flags", "flag.fill"),
];

static CATALOG: LazyLock<Vec<Emoji>> = LazyLock::new(|| {
    include_str!("../assets/emoji.tsv")
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let category = parts.next()?.parse().ok()?;
            let text = parts.next()?;
            let words = parts.next()?;
            Some(Emoji { category, text, words })
        })
        .collect()
});

/// Semua emoji, urut kategori lalu urutan di datanya.
pub fn catalog() -> &'static [Emoji] {
    &CATALOG
}

/// Emoji yang memuat semua kata `query` (tanpa peduli huruf besar). Query kosong berarti semua.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    catalog().iter().filter(|emoji| words.iter().all(|word| emoji.words.contains(word))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_every_category() {
        let all = catalog();
        assert!(all.len() > 1500, "hanya {} emoji", all.len());
        for index in 0..CATEGORIES.len() {
            assert!(all.iter().any(|emoji| emoji.category == index), "kategori {index} kosong");
        }
        assert!(all.windows(2).all(|pair| pair[0].category <= pair[1].category), "urutan kategori tidak naik");
    }

    #[test]
    fn search_needs_every_word() {
        // Data membawa variation selector (U+FE0F) di belakang ❤, jadi cocokkan awalannya.
        assert!(search("red heart").iter().any(|emoji| emoji.text.starts_with('❤')));
        assert_eq!(search("red heart").len(), search("RED HEART").len());
        assert!(search("red zzzz").is_empty());
        assert_eq!(search("").len(), catalog().len());
    }

    #[test]
    fn no_skin_tones_or_components() {
        for emoji in catalog() {
            assert!(
                !emoji.text.chars().any(|c| ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)),
                "ada skin tone di {}",
                emoji.text
            );
        }
    }
}
