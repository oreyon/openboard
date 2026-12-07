//! Model teks editor notes: teks, seleksi, komposisi IME, dan undo. Tanpa GPUI, supaya semua
//! perilaku bisa diuji cepat. Offset dalam byte dan berada di batas grapheme (kecuali di dalam
//! teks komposisi IME, yang hanya dijamin di batas char).

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Keadaan yang disimpan satu langkah undo. Notes pendek, jadi snapshot utuh cukup.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    text: String,
    anchor: usize,
    head: usize,
}

/// Jenis edit terakhir, untuk menggabungkan edit berurutan jadi satu langkah undo.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Group {
    None,
    Typing,
    Erasing,
    Composing,
}

#[derive(Debug)]
pub struct Buffer {
    text: String,
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    group: Group,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new("")
    }
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        let mut buffer = Self {
            text: String::new(),
            anchor: 0,
            head: 0,
            marked: None,
            undo: Vec::new(),
            redo: Vec::new(),
            group: Group::None,
        };
        buffer.set_text(text);
        buffer
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn head(&self) -> usize {
        self.head
    }

    /// Seleksi berurutan (awal..akhir), kosong bila hanya caret.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    #[cfg(test)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[cfg(test)]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Mengganti isi dari luar (misalnya store berubah): riwayat undo dikosongkan dan caret
    /// dijepit ke batas grapheme yang sah.
    pub fn set_text(&mut self, text: &str) {
        self.text = normalize(text);
        self.anchor = floor_boundary(&self.text, self.anchor);
        self.head = floor_boundary(&self.text, self.head);
        self.marked = None;
        self.undo.clear();
        self.redo.clear();
        self.group = Group::None;
    }

    // ---- Edit ----

    /// Mengetik atau menempel: mengganti seleksi. `\r\n` dan `\r` jadi `\n`.
    pub fn insert(&mut self, text: &str) {
        let text = normalize(text);
        let selection = self.selection();
        if text.is_empty() && selection.is_empty() {
            return;
        }
        // Ketikan tanpa spasi atau newline digabung dengan ketikan sebelumnya.
        let word = !text.is_empty() && !text.chars().any(char::is_whitespace);
        self.record(Group::Typing, selection.is_empty() && word);
        let end = self.splice(selection, &text);
        self.set_caret(end);
        self.marked = None;
        self.group = if word { Group::Typing } else { Group::None };
    }

    /// Menempel: seperti `insert`, tapi selalu jadi satu langkah undo sendiri.
    pub fn paste(&mut self, text: &str) {
        self.break_group();
        self.insert(text);
        self.break_group();
    }

    pub fn backspace(&mut self) {
        let range = self.erase_range(prev_boundary);
        self.erase(range);
    }

    pub fn delete(&mut self) {
        let range = self.erase_range(next_boundary);
        self.erase(range);
    }

    pub fn backspace_word(&mut self) {
        let range = self.erase_range(word_left);
        self.erase(range);
    }

    pub fn delete_word(&mut self) {
        let range = self.erase_range(word_right);
        self.erase(range);
    }

    /// Membungkus seleksi dengan `mark` di kedua sisi, atau melepasnya bila sudah terbungkus,
    /// seperti `toggle_mark` di app GTK. Teks hasilnya tetap terseleksi; satu langkah undo.
    /// Tanpa seleksi tidak terjadi apa-apa.
    pub fn toggle_mark(&mut self, mark: &str) -> bool {
        let selection = self.selection();
        if selection.is_empty() || mark.is_empty() {
            return false;
        }
        let selected = &self.text[selection.clone()];
        let inner = selected.strip_prefix(mark).and_then(|t| t.strip_suffix(mark));
        let replaced = match inner {
            Some(inner) if selected.len() >= mark.len() * 2 => inner.to_string(),
            _ => format!("{mark}{selected}{mark}"),
        };
        self.record(Group::None, false);
        let start = selection.start;
        let end = self.splice(selection, &replaced);
        self.anchor = start;
        self.head = end;
        self.marked = None;
        self.group = Group::None;
        true
    }

    // ---- IME ----

    /// Teks komposisi IME. Tanpa `range` memakai teks yang sedang ditandai, lalu seleksi.
    /// `selected` relatif terhadap `text`. Satu komposisi sampai commit adalah satu langkah undo.
    pub fn replace_and_mark(&mut self, range: Option<Range<usize>>, text: &str, selected: Option<Range<usize>>) {
        let text = normalize(text);
        let range = self.resolve(range);
        if self.marked.is_none() {
            if text.is_empty() && range.is_empty() {
                return;
            }
            self.record(Group::Composing, false);
        }
        let start = range.start;
        let end = self.splice(range, &text);
        if text.is_empty() {
            // Komposisi dibatalkan: buang langkah undo yang tidak mengubah apa-apa.
            self.marked = None;
            self.set_caret(end);
            self.drop_noop();
            self.group = Group::None;
            return;
        }
        self.marked = Some(start..end);
        match selected {
            Some(r) => {
                self.anchor = floor_char(&self.text, start + r.start.min(text.len()));
                self.head = floor_char(&self.text, start + r.end.min(text.len()));
            }
            None => self.set_caret(end),
        }
        self.group = Group::Composing;
    }

    /// Commit teks (dari IME atau ketikan biasa). Tanpa `range` memakai teks yang ditandai,
    /// lalu seleksi.
    pub fn replace(&mut self, range: Option<Range<usize>>, text: &str) {
        let range = self.resolve(range);
        if self.marked.take().is_some() {
            // Langkah undo sudah dicatat saat komposisi dimulai.
            let text = normalize(text);
            let end = self.splice(range, &text);
            self.set_caret(ceil_boundary(&self.text, end));
            self.drop_noop();
            self.group = Group::None;
        } else {
            let range = floor_boundary(&self.text, range.start)..ceil_boundary(&self.text, range.end);
            if range != self.selection() {
                self.anchor = range.start;
                self.head = range.end;
                self.group = Group::None;
            }
            self.insert(text);
        }
    }

    /// Melepas tanda komposisi tanpa mengubah teks.
    pub fn unmark(&mut self) {
        self.marked = None;
        self.group = Group::None;
    }

    // ---- Gerak ----

    pub fn move_left(&mut self, extend: bool) {
        let selection = self.selection();
        if !extend && !selection.is_empty() {
            self.set_caret(selection.start);
        } else {
            let to = prev_boundary(&self.text, self.head);
            self.move_head(to, extend);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        let selection = self.selection();
        if !extend && !selection.is_empty() {
            self.set_caret(selection.end);
        } else {
            let to = next_boundary(&self.text, self.head);
            self.move_head(to, extend);
        }
    }

    pub fn move_word_left(&mut self, extend: bool) {
        let to = word_left(&self.text, self.head);
        self.move_head(to, extend);
    }

    pub fn move_word_right(&mut self, extend: bool) {
        let to = word_right(&self.text, self.head);
        self.move_head(to, extend);
    }

    pub fn move_line_start(&mut self, extend: bool) {
        let to = self.line_range(self.head).start;
        self.move_head(to, extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let to = self.line_range(self.head).end;
        self.move_head(to, extend);
    }

    pub fn move_text_start(&mut self, extend: bool) {
        self.move_head(0, extend);
    }

    pub fn move_text_end(&mut self, extend: bool) {
        self.move_head(self.text.len(), extend);
    }

    /// Caret ke `offset` (dijepit ke batas grapheme), misalnya dari klik mouse.
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        let to = floor_boundary(&self.text, offset);
        self.move_head(to, extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.head = self.text.len();
        self.break_group();
    }

    /// Memilih kata (atau potongan spasi/tanda baca) di `offset`, untuk klik dua kali.
    pub fn select_word_at(&mut self, offset: usize) {
        let offset = floor_boundary(&self.text, offset);
        let segment = self
            .text
            .split_word_bound_indices()
            .map(|(start, s)| start..start + s.len())
            .find(|r| r.contains(&offset))
            .or_else(|| self.text.split_word_bound_indices().next_back().map(|(start, s)| start..start + s.len()))
            .unwrap_or(offset..offset);
        self.anchor = segment.start;
        self.head = segment.end;
        self.break_group();
    }

    /// Memilih isi baris di `offset` (tanpa newline-nya), untuk klik tiga kali.
    pub fn select_line_at(&mut self, offset: usize) {
        let line = self.line_range(offset.min(self.text.len()));
        self.anchor = line.start;
        self.head = line.end;
        self.break_group();
    }

    // ---- Undo ----

    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else { return false };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else { return false };
        self.undo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    // ---- Konversi dan baris ----

    /// Offset byte ke jumlah unit UTF-16 sebelumnya (untuk IME dan layout).
    pub fn to_utf16(&self, offset: usize) -> usize {
        let offset = floor_char(&self.text, offset);
        self.text[..offset].encode_utf16().count()
    }

    /// Unit UTF-16 ke offset byte; posisi di tengah surrogate pair turun ke awal char-nya.
    // Nama mengikuti kontrak kartu (pasangan `to_utf16`).
    #[allow(clippy::wrong_self_convention)]
    pub fn from_utf16(&self, units: usize) -> usize {
        let mut count = 0;
        for (index, c) in self.text.char_indices() {
            if count + c.len_utf16() > units {
                return index;
            }
            count += c.len_utf16();
        }
        self.text.len()
    }

    pub fn range_to_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.to_utf16(range.start)..self.to_utf16(range.end)
    }

    pub fn range_from_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.from_utf16(range.start)..self.from_utf16(range.end)
    }

    /// Nomor baris (mulai 0) dari offset.
    pub fn line_at(&self, offset: usize) -> usize {
        let offset = floor_char(&self.text, offset);
        self.text[..offset].bytes().filter(|&b| b == b'\n').count()
    }

    /// Range byte tiap baris, tanpa newline. Teks kosong tetap punya satu baris.
    pub fn lines(&self) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for (index, _) in self.text.match_indices('\n') {
            lines.push(start..index);
            start = index + 1;
        }
        lines.push(start..self.text.len());
        lines
    }

    /// Range byte baris yang memuat `offset`, tanpa newline.
    pub fn line_range(&self, offset: usize) -> Range<usize> {
        let offset = floor_char(&self.text, offset);
        let start = self.text[..offset].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[offset..].find('\n').map_or(self.text.len(), |i| offset + i);
        start..end
    }

    // ---- Bagian dalam ----

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text.clone(), anchor: self.anchor, head: self.head }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.anchor = snapshot.anchor;
        self.head = snapshot.head;
        self.marked = None;
        self.group = Group::None;
    }

    /// Mencatat langkah undo sebelum edit, kecuali edit ini lanjutan grup yang sama.
    fn record(&mut self, group: Group, merge: bool) {
        if !(merge && self.group == group) {
            self.undo.push(self.snapshot());
        }
        self.redo.clear();
    }

    /// Membuang langkah undo teratas bila isinya sama dengan teks sekarang.
    fn drop_noop(&mut self) {
        if self.undo.last().is_some_and(|s| s.text == self.text) {
            self.undo.pop();
        }
    }

    fn splice(&mut self, range: Range<usize>, text: &str) -> usize {
        self.text.replace_range(range.clone(), text);
        range.start + text.len()
    }

    fn set_caret(&mut self, offset: usize) {
        self.anchor = offset;
        self.head = offset;
    }

    fn move_head(&mut self, to: usize, extend: bool) {
        self.head = to;
        if !extend {
            self.anchor = to;
        }
        self.break_group();
    }

    fn break_group(&mut self) {
        self.group = Group::None;
        self.marked = None;
    }

    /// Range yang dihapus: seleksi bila ada, selain itu dari caret ke `target(caret)`.
    fn erase_range(&self, target: impl Fn(&str, usize) -> usize) -> Range<usize> {
        let selection = self.selection();
        if !selection.is_empty() {
            return selection;
        }
        let to = target(&self.text, self.head);
        self.head.min(to)..self.head.max(to)
    }

    fn erase(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let caret_only = self.selection().is_empty();
        self.record(Group::Erasing, caret_only);
        self.splice(range.clone(), "");
        self.set_caret(range.start);
        self.marked = None;
        self.group = if caret_only { Group::Erasing } else { Group::None };
    }

    /// Range dari IME: `range`, lalu teks yang ditandai, lalu seleksi. Dijepit ke batas char.
    fn resolve(&self, range: Option<Range<usize>>) -> Range<usize> {
        let range = range.or_else(|| self.marked.clone()).unwrap_or_else(|| self.selection());
        let start = floor_char(&self.text, range.start);
        let end = floor_char(&self.text, range.end).max(start);
        start..end
    }
}

fn normalize(text: &str) -> String {
    if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text.to_string() }
}

fn floor_char(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

/// Batas grapheme terdekat di `offset` atau sebelumnya.
fn floor_boundary(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    if offset == text.len() {
        return offset;
    }
    text.grapheme_indices(true).map(|(i, _)| i).take_while(|&i| i <= offset).last().unwrap_or(0)
}

/// Batas grapheme terdekat di `offset` atau sesudahnya.
fn ceil_boundary(text: &str, offset: usize) -> usize {
    let floor = floor_boundary(text, offset);
    if floor == offset { offset } else { next_boundary(text, floor) }
}

fn prev_boundary(text: &str, offset: usize) -> usize {
    text[..offset].grapheme_indices(true).next_back().map_or(0, |(i, _)| i)
}

fn next_boundary(text: &str, offset: usize) -> usize {
    text[offset..].graphemes(true).next().map_or(text.len(), |g| offset + g.len())
}

/// Kata = potongan word bound yang memuat huruf atau angka; spasi dan tanda baca dilewati.
fn is_word(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

fn word_left(text: &str, offset: usize) -> usize {
    text[..offset].split_word_bound_indices().rev().find(|(_, s)| is_word(s)).map_or(0, |(i, _)| i)
}

fn word_right(text: &str, offset: usize) -> usize {
    text[offset..]
        .split_word_bound_indices()
        .find(|(_, s)| is_word(s))
        .map_or(text.len(), |(i, s)| offset + i + s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRONAUT: &str = "👩‍🚀";

    fn typed(text: &str) -> Buffer {
        let mut buffer = Buffer::default();
        for c in text.chars() {
            buffer.insert(&c.to_string());
        }
        buffer
    }

    #[test]
    fn edits_replace_selection() {
        let mut buffer = Buffer::new("hello 世界 world");
        buffer.select_word_at(1);
        assert_eq!(buffer.selection(), 0..5);
        buffer.insert("bye");
        assert_eq!(buffer.text(), "bye 世界 world");
        assert_eq!(buffer.selection(), 3..3);

        buffer.insert("\r\nx\ry");
        assert_eq!(buffer.text(), "bye\nx\ny 世界 world");

        buffer.select_all();
        buffer.insert(&format!("a{ASTRONAUT}b"));
        buffer.move_left(false);
        buffer.backspace();
        assert_eq!(buffer.text(), "ab", "backspace removes the whole ZWJ cluster");
        buffer.move_text_start(false);
        buffer.delete();
        assert_eq!(buffer.text(), "b");

        let mut buffer = Buffer::new("one two three");
        buffer.move_text_end(false);
        buffer.backspace_word();
        assert_eq!(buffer.text(), "one two ");
        buffer.move_text_start(false);
        buffer.delete_word();
        assert_eq!(buffer.text(), " two ");

        // Dari luar: caret dijepit ke batas grapheme yang sah, undo dikosongkan.
        let mut buffer = Buffer::new(&format!("{ASTRONAUT}{ASTRONAUT}"));
        buffer.move_text_end(false);
        buffer.insert("x");
        buffer.set_text(ASTRONAUT);
        assert_eq!(buffer.head(), ASTRONAUT.len());
        assert!(!buffer.can_undo());
        buffer.set_text(&format!("{ASTRONAUT}z"));
        buffer.move_to(3, false);
        assert_eq!(buffer.head(), 0, "inside the cluster snaps back to its start");

        buffer.select_line_at(0);
        assert_eq!(buffer.selection(), 0..buffer.text().len());
        let multi = Buffer::new("a\nbc\n");
        assert_eq!(multi.lines(), vec![0..1, 2..4, 5..5]);
        assert_eq!(multi.line_at(3), 1);
        assert_eq!(multi.line_at(5), 2);
    }

    #[test]
    fn moves_by_grapheme_and_word() {
        let text = format!("a{ASTRONAUT}b 世界, foo_bar. baz\nline two");
        let mut buffer = Buffer::new(&text);
        buffer.move_right(false);
        assert_eq!(buffer.head(), 1);
        buffer.move_right(false);
        assert_eq!(buffer.head(), 1 + ASTRONAUT.len());
        buffer.move_left(false);
        assert_eq!(buffer.head(), 1);

        // Kata: emoji dilewati, CJK per ideograf, snake_case satu kata, tanda baca dilewati.
        buffer.move_text_start(false);
        let mut stops = Vec::new();
        for _ in 0..8 {
            buffer.move_word_right(false);
            stops.push(text[..buffer.head()].to_string());
        }
        let expected = vec![
            "a".to_string(),
            format!("a{ASTRONAUT}b"),
            format!("a{ASTRONAUT}b 世"),
            format!("a{ASTRONAUT}b 世界"),
            format!("a{ASTRONAUT}b 世界, foo_bar"),
            format!("a{ASTRONAUT}b 世界, foo_bar. baz"),
            format!("a{ASTRONAUT}b 世界, foo_bar. baz\nline"),
            text.clone(),
        ];
        assert_eq!(stops, expected);
        buffer.move_word_left(false);
        assert_eq!(&text[buffer.head()..], "two");
        buffer.move_word_left(false);
        assert_eq!(&text[buffer.head()..], "line two");

        // Awal dan akhir baris, extend, dan panah menutup seleksi.
        buffer.move_line_end(false);
        assert_eq!(buffer.head(), text.len());
        buffer.move_line_start(true);
        assert_eq!(&text[buffer.selection()], "line two");
        buffer.move_left(false);
        assert_eq!(buffer.selection(), buffer.head()..buffer.head());
        assert_eq!(&text[buffer.head()..], "line two");
        buffer.move_left(true);
        buffer.move_left(true);
        assert_eq!(&text[buffer.selection()], "z\n");
        buffer.move_right(false);
        assert_eq!(&text[buffer.head()..], "line two");
        buffer.move_text_start(true);
        assert_eq!(buffer.selection(), 0..buffer.anchor());
        buffer.move_text_end(false);
        buffer.move_to(0, true);
        assert_eq!(buffer.selection(), 0..text.len());
    }

    #[test]
    fn undo_groups_typing() {
        let mut buffer = typed("ab cd");
        assert_eq!(buffer.text(), "ab cd");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "ab ");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "ab");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "");
        assert!(!buffer.undo());
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "ab");
        assert_eq!(buffer.head(), 2, "caret comes back too");

        // Gerak caret memutus gabungan.
        let mut buffer = typed("ab");
        buffer.move_left(false);
        buffer.move_right(false);
        buffer.insert("c");
        buffer.insert("d");
        buffer.undo();
        assert_eq!(buffer.text(), "ab");

        // Seleksi ikut kembali, redo dibuang oleh edit baru.
        let mut buffer = Buffer::new(&format!("x{ASTRONAUT}世"));
        buffer.select_all();
        buffer.insert("y");
        buffer.undo();
        assert_eq!(buffer.selection(), 0..buffer.text().len());
        buffer.insert("z");
        assert!(!buffer.can_redo());

        // Backspace berurutan satu langkah.
        let mut buffer = typed("abc");
        buffer.move_text_end(false);
        buffer.backspace();
        buffer.backspace();
        assert_eq!(buffer.text(), "a");
        buffer.undo();
        assert_eq!(buffer.text(), "abc");
    }

    #[test]
    fn toggle_mark_wraps_and_unwraps() {
        let mut buffer = Buffer::new("say 世界 now");
        assert!(!buffer.toggle_mark("**"), "no selection, nothing to wrap");
        buffer.select_word_at(4);
        buffer.move_word_right(true);
        assert_eq!(&buffer.text()[buffer.selection()], "世界");
        assert!(buffer.toggle_mark("**"));
        assert_eq!(buffer.text(), "say **世界** now");
        assert_eq!(&buffer.text()[buffer.selection()], "**世界**");
        // Sama dengan GTK: "*" melepas satu bintang dari "**…**".
        buffer.toggle_mark("*");
        assert_eq!(buffer.text(), "say *世界* now");
        buffer.toggle_mark("*");
        assert_eq!(buffer.text(), "say 世界 now");
        assert_eq!(&buffer.text()[buffer.selection()], "世界");

        // Satu langkah undo per toggle.
        buffer.toggle_mark("*");
        buffer.undo();
        assert_eq!(buffer.text(), "say 世界 now");
        assert_eq!(&buffer.text()[buffer.selection()], "世界");

        // "*" sendirian bukan teks terbungkus.
        let mut buffer = Buffer::new("*");
        buffer.select_all();
        buffer.toggle_mark("*");
        assert_eq!(buffer.text(), "***");
    }

    #[test]
    fn utf16_round_trip() {
        let text = format!("a{ASTRONAUT}世\n𝄞b");
        let buffer = Buffer::new(&text);
        for (offset, _) in text.char_indices().chain([(text.len(), ' ')]) {
            assert_eq!(buffer.from_utf16(buffer.to_utf16(offset)), offset);
        }
        assert_eq!(buffer.to_utf16(text.len()), text.encode_utf16().count());
        assert_eq!(buffer.to_utf16(1 + ASTRONAUT.len()), 1 + 5);
        // Di tengah surrogate pair turun ke awal char.
        assert_eq!(buffer.from_utf16(2), 1);
        assert_eq!(buffer.from_utf16(999), text.len());
        let range = 1..1 + ASTRONAUT.len();
        assert_eq!(buffer.range_from_utf16(buffer.range_to_utf16(range.clone())), range);
    }

    #[test]
    fn composition_replaces_marked_text() {
        let mut buffer = Buffer::new("ab");
        buffer.move_text_end(false);
        // Pinyin: "ni" lalu "nih", lalu commit "你好".
        buffer.replace_and_mark(None, "n", None);
        buffer.replace_and_mark(None, "ni", Some(2..2));
        assert_eq!(buffer.text(), "abni");
        assert_eq!(buffer.marked(), Some(2..4));
        assert_eq!(buffer.head(), 4);
        buffer.replace_and_mark(None, "nih", Some(0..3));
        assert_eq!(buffer.selection(), 2..5);
        buffer.replace(None, "你好");
        assert_eq!(buffer.text(), "ab你好");
        assert_eq!(buffer.marked(), None);
        assert_eq!(buffer.head(), buffer.text().len());

        // Satu komposisi satu langkah undo.
        buffer.undo();
        assert_eq!(buffer.text(), "ab");
        buffer.redo();
        assert_eq!(buffer.text(), "ab你好");

        // Komposisi mengganti seleksi; range eksplisit menang.
        buffer.select_all();
        buffer.replace_and_mark(None, "か", None);
        assert_eq!(buffer.text(), "か");
        buffer.replace_and_mark(Some(0..3), "漢", None);
        buffer.replace(None, ASTRONAUT);
        assert_eq!(buffer.text(), ASTRONAUT);
        buffer.undo();
        assert_eq!(buffer.text(), "ab你好");

        // Dibatalkan: tidak ada langkah undo kosong.
        let mut buffer = Buffer::new("x");
        buffer.move_text_end(false);
        buffer.replace_and_mark(None, "k", None);
        buffer.replace_and_mark(None, "", None);
        assert_eq!(buffer.text(), "x");
        assert!(!buffer.can_undo());

        // replace tanpa komposisi sama dengan mengetik (digabung).
        buffer.replace(None, "y");
        buffer.replace(None, "z");
        assert_eq!(buffer.text(), "xyz");
        buffer.undo();
        assert_eq!(buffer.text(), "x");
    }
}
