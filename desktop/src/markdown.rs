//! Parser Markdown per baris untuk editor notes. Logika murni tanpa GPUI: aturannya sama dengan
//! `linux/src/markdown.rs`. Bedanya, span memakai byte dan jenis styling memakai `Mark`, bukan nama
//! tag GTK. `display` menghasilkan teks yang tampil (mark tersembunyi dibuang) dan memetakan posisi
//! dari sumber ke tampilan, supaya caret tetap di tempat yang benar.

use std::ops::Range;

/// Jenis styling satu run dalam baris.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    H1,
    H2,
    H3,
    Bold,
    Italic,
    Strike,
    Code,
    Quote,
    Link,
    Dim,
    Hide,
}

/// Satu run bergaya dalam baris, dalam byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub mark: Mark,
}

/// Span dalam indeks karakter; diubah ke byte di `line_spans`.
type CharSpan = (usize, usize, Mark);

/// Span satu baris. `in_fence` membawa blok ``` dari baris ke baris.
pub fn line_spans(line: &str, in_fence: &mut bool) -> Vec<Span> {
    let chars: Vec<char> = line.chars().collect();
    // offsets[i] = byte tempat karakter ke-i mulai; offsets[n] = panjang baris.
    let offsets: Vec<usize> = line.char_indices().map(|(at, _)| at).chain([line.len()]).collect();
    char_spans(&chars, in_fence)
        .into_iter()
        .map(|(from, to, mark)| Span { range: offsets[from]..offsets[to], mark })
        .collect()
}

// shortcut: marks don't nest (bold inside italic stays plain); a real parser if notes need it.
fn char_spans(line: &[char], in_fence: &mut bool) -> Vec<CharSpan> {
    let n = line.len();
    let indent = line.iter().take_while(|c| **c == ' ').count();
    let rest = &line[indent..];
    let starts = |text: &str| rest.len() >= text.len() && rest.iter().zip(text.chars()).all(|(a, b)| *a == b);
    if starts("```") {
        *in_fence = !*in_fence;
        return vec![(0, n, Mark::Code), (0, n, Mark::Dim)];
    }
    if *in_fence {
        return vec![(0, n, Mark::Code)];
    }
    let mut spans = Vec::new();
    let mut from = 0;
    let hashes = line.iter().take_while(|c| **c == '#').count();
    if (1..=6).contains(&hashes) && line.get(hashes) == Some(&' ') {
        spans.push((0, hashes + 1, Mark::Hide));
        spans.push((hashes + 1, n, [Mark::H1, Mark::H2, Mark::H3][hashes.min(3) - 1]));
        from = hashes + 1;
    } else if starts("> ") {
        spans.push((indent, indent + 2, Mark::Hide));
        spans.push((indent + 2, n, Mark::Quote));
        from = indent + 2;
    } else if rest.len() >= 3 && rest.iter().all(|c| *c == '-') {
        return vec![(0, n, Mark::Dim)];
    } else if starts("- ") || starts("* ") || starts("+ ") {
        spans.push((indent, indent + 1, Mark::Dim));
        from = indent + 2;
        let done = starts("- [x] ") || starts("- [X] ");
        if done || starts("- [ ] ") {
            spans.push((indent + 2, indent + 5, Mark::Code));
            from = indent + 6;
        }
        if done {
            spans.push((from, n, Mark::Strike));
            spans.push((from, n, Mark::Dim));
        }
    }
    inline(line, from, &mut spans);
    spans
}

/// Satu run diapit dua mark selebar `width`; mengembalikan posisi untuk membaca lanjut.
fn wrap(spans: &mut Vec<CharSpan>, open: usize, close: usize, width: usize, mark: Mark) -> usize {
    spans.push((open, open + width, Mark::Hide));
    spans.push((open + width, close, mark));
    spans.push((close, close + width, Mark::Hide));
    close + width
}

/// Code, bold, strikethrough, italic, and links inside a line.
fn inline(line: &[char], from: usize, spans: &mut Vec<CharSpan>) {
    let n = line.len();
    let find = |start: usize, mark: &[char]| {
        (start..n.saturating_sub(mark.len() - 1)).find(|at| line[*at..*at + mark.len()] == *mark)
    };
    let mut i = from;
    while i < n {
        let c = line[i];
        let doubled = line.get(i + 1) == Some(&c);
        let word_before = i > 0 && line[i - 1].is_alphanumeric();
        let next = match c {
            '`' => find(i + 1, &['`']).map(|j| wrap(spans, i, j, 1, Mark::Code)),
            '*' | '~' if doubled => find(i + 2, &[c, c])
                .filter(|j| *j > i + 2)
                .map(|j| wrap(spans, i, j, 2, if c == '*' { Mark::Bold } else { Mark::Strike })),
            // An underscore inside a word (snake_case) is not emphasis.
            '*' | '_' if line.get(i + 1).is_some_and(|c| *c != ' ') && !(c == '_' && word_before) => {
                find(i + 1, &[c]).filter(|j| *j > i + 1).map(|j| wrap(spans, i, j, 1, Mark::Italic))
            }
            '[' => find(i + 1, &[']', '(']).and_then(|j| {
                find(j + 2, &[')']).map(|k| {
                    spans.push((i, i + 1, Mark::Hide));
                    spans.push((i + 1, j, Mark::Link));
                    spans.push((j, k + 1, Mark::Hide));
                    k + 1
                })
            }),
            _ => None,
        };
        i = next.unwrap_or(i + 1);
    }
}

/// Baris yang tampil: teks tanpa bagian tersembunyi, dan span-nya dalam koordinat teks itu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayLine {
    pub text: String,
    pub spans: Vec<Span>,
    /// Bagian yang disembunyi, dalam byte baris sumber, urut dari awal.
    hidden: Vec<Range<usize>>,
}

/// Menyiapkan baris untuk tampil. `raw` (baris tempat caret) menampilkan baris utuh, tanpa
/// menyembunyikan apa pun; span `Hide` tetap dibuang.
pub fn display(line: &str, spans: &[Span], raw: bool) -> DisplayLine {
    if raw {
        let spans = spans.iter().filter(|s| s.mark != Mark::Hide).cloned().collect();
        return DisplayLine { text: line.to_string(), spans, hidden: Vec::new() };
    }
    let mut hidden: Vec<Range<usize>> =
        spans.iter().filter(|s| s.mark == Mark::Hide).map(|s| s.range.clone()).collect();
    hidden.sort_by_key(|r| r.start);
    let mut text = String::with_capacity(line.len());
    let mut at = 0;
    for r in &hidden {
        text.push_str(&line[at..r.start]);
        at = r.end;
    }
    text.push_str(&line[at..]);
    let mut out = DisplayLine { text, spans: Vec::new(), hidden };
    let shown: Vec<Span> = spans
        .iter()
        .filter(|s| s.mark != Mark::Hide)
        .filter_map(|s| {
            let range = out.to_display(s.range.start)..out.to_display(s.range.end);
            (!range.is_empty()).then_some(Span { range, mark: s.mark })
        })
        .collect();
    out.spans = shown;
    out
}

impl DisplayLine {
    /// Posisi (byte) di sumber menjadi posisi di teks tampil. Posisi di dalam bagian tersembunyi
    /// jadi tempat bagian itu menghilang.
    pub fn to_display(&self, source: usize) -> usize {
        let mut removed = 0;
        for r in &self.hidden {
            if source <= r.start {
                break;
            }
            if source < r.end {
                return r.start - removed;
            }
            removed += r.len();
        }
        source - removed
    }

    /// Posisi (byte) di teks tampil menjadi posisi di sumber. Pada batas bagian tersembunyi, hasilnya
    /// posisi setelah bagian itu.
    pub fn to_source(&self, display: usize) -> usize {
        let mut source = display;
        let mut removed = 0;
        for r in &self.hidden {
            if r.start - removed > display {
                break;
            }
            source += r.len();
            removed += r.len();
        }
        source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(from: usize, to: usize, mark: Mark) -> Span {
        Span { range: from..to, mark }
    }

    fn spans(line: &str) -> Vec<Span> {
        line_spans(line, &mut false)
    }

    #[test]
    fn headings_hide_their_marks() {
        assert_eq!(spans("## Plan"), vec![sp(0, 3, Mark::Hide), sp(3, 7, Mark::H2)]);
        assert!(spans("#hashtag").is_empty());
    }

    #[test]
    fn inline_marks() {
        assert_eq!(spans("a **b** c"), vec![sp(2, 4, Mark::Hide), sp(4, 5, Mark::Bold), sp(5, 7, Mark::Hide)]);
        assert_eq!(spans("`x`"), vec![sp(0, 1, Mark::Hide), sp(1, 2, Mark::Code), sp(2, 3, Mark::Hide)]);
        assert_eq!(spans("[a](u)"), vec![sp(0, 1, Mark::Hide), sp(1, 2, Mark::Link), sp(2, 6, Mark::Hide)]);
        assert!(spans("snake_case_name and 2 * 3 * 4").is_empty());
        assert!(spans("an open ** mark").is_empty());
    }

    #[test]
    fn checklists_and_fences() {
        assert_eq!(
            spans("- [x] done"),
            vec![sp(0, 1, Mark::Dim), sp(2, 5, Mark::Code), sp(6, 10, Mark::Strike), sp(6, 10, Mark::Dim)]
        );
        let mut fence = false;
        let lines = ["```rust", "let a = *b*;", "```", "*c*"];
        let marks: Vec<Vec<Mark>> =
            lines.iter().map(|l| line_spans(l, &mut fence).iter().map(|s| s.mark).collect()).collect();
        assert_eq!(
            marks,
            vec![
                vec![Mark::Code, Mark::Dim],
                vec![Mark::Code],
                vec![Mark::Code, Mark::Dim],
                vec![Mark::Hide, Mark::Italic, Mark::Hide],
            ]
        );
    }

    #[test]
    fn display_hides_marks() {
        let line = "a **b** c";
        let shown = display(line, &spans(line), false);
        assert_eq!(shown.text, "a b c");
        assert_eq!(shown.spans, vec![sp(2, 3, Mark::Bold)]);

        let raw = display(line, &spans(line), true);
        assert_eq!(raw.text, line);
        assert_eq!(raw.spans, vec![sp(4, 5, Mark::Bold)]);
    }

    #[test]
    fn display_maps_offsets() {
        let line = "## Plan";
        let shown = display(line, &spans(line), false);
        for x in 0..=3 {
            assert_eq!(shown.to_display(x), 0);
        }
        assert_eq!(shown.to_display(7), 4);
        assert_eq!(shown.to_source(0), 3);
        assert_eq!(shown.to_source(4), 7);

        // Karakter multi-byte dan ZWJ emoji: setiap batas yang terlihat kembali ke dirinya. Batas di
        // dalam atau tepat di sisi mark tersembunyi dilewati; itu bukan batas yang terlihat.
        let line = "日 **太** 👩\u{200d}🚀";
        let marks = spans(line);
        let shown = display(line, &marks, false);
        let hidden: Vec<Range<usize>> =
            marks.iter().filter(|s| s.mark == Mark::Hide).map(|s| s.range.clone()).collect();
        let boundaries = line.char_indices().map(|(at, _)| at).chain([line.len()]);
        for x in boundaries.filter(|x| !hidden.iter().any(|r| r.start <= *x && *x <= r.end)) {
            assert_eq!(shown.to_source(shown.to_display(x)), x, "batas {x}");
        }
    }
}
