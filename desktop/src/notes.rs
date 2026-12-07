//! Editor notes: Markdown yang terformat sambil diketik, seperti Live Preview Obsidian dan
//! `linux/src/markdown.rs`. Baris tempat caret (saat fokus) tampil utuh dengan mark-nya; baris lain
//! menyembunyikan mark dan tampil bergaya. Model teks di `Buffer`, parser di `markdown`.
//!
//! Elemen menyusun layout sendiri: tiap baris sumber jadi satu `WrappedLine` dari `shape_text`
//! dengan ukuran font baris itu (heading lebih besar). Layout frame terakhir disimpan di entity
//! untuk IME (`bounds_for_range`) dan nanti mouse (F3.6).

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::theme::Theme;
use gpui_kit::*;

use crate::buffer::Buffer;
use crate::markdown::{self, DisplayLine, Mark};

actions!(
    notes,
    [
        MoveLeft,
        MoveRight,
        SelectLeft,
        SelectRight,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        LineStart,
        LineEnd,
        SelectLineStart,
        SelectLineEnd,
        TextStart,
        TextEnd,
        SelectTextStart,
        SelectTextEnd,
        DeleteBack,
        DeleteForward,
        DeleteWordBack,
        DeleteWordForward,
        NewLine,
        SelectEverything,
        UndoEdit,
        RedoEdit,
        ToggleBold,
        ToggleItalic,
        FocusNextField,
        FocusPrevField,
    ]
);

/// Key context editor. Escape tidak di-bind di sini, jadi naik ke panel dan menutupnya.
const CONTEXT: &str = "Notes";

/// Ukuran teks dasar notes, sama dengan GTK.
const BASE_SIZE: f32 = 13.0;
/// Tinggi baris relatif terhadap ukuran font.
const LINE_HEIGHT: f32 = 1.45;
/// Indent quote.
const QUOTE_INDENT: f32 = 14.0;

pub fn init(cx: &mut App) {
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", MoveLeft, c),
        KeyBinding::new("right", MoveRight, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("ctrl-left", WordLeft, c),
        KeyBinding::new("ctrl-right", WordRight, c),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, c),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, c),
        KeyBinding::new("home", LineStart, c),
        KeyBinding::new("end", LineEnd, c),
        KeyBinding::new("shift-home", SelectLineStart, c),
        KeyBinding::new("shift-end", SelectLineEnd, c),
        KeyBinding::new("ctrl-home", TextStart, c),
        KeyBinding::new("ctrl-end", TextEnd, c),
        KeyBinding::new("ctrl-shift-home", SelectTextStart, c),
        KeyBinding::new("ctrl-shift-end", SelectTextEnd, c),
        KeyBinding::new("backspace", DeleteBack, c),
        KeyBinding::new("shift-backspace", DeleteBack, c),
        KeyBinding::new("delete", DeleteForward, c),
        KeyBinding::new("ctrl-backspace", DeleteWordBack, c),
        KeyBinding::new("ctrl-delete", DeleteWordForward, c),
        KeyBinding::new("enter", NewLine, c),
        KeyBinding::new("shift-enter", NewLine, c),
        KeyBinding::new("ctrl-a", SelectEverything, c),
        KeyBinding::new("ctrl-z", UndoEdit, c),
        KeyBinding::new("ctrl-shift-z", RedoEdit, c),
        KeyBinding::new("ctrl-y", RedoEdit, c),
        KeyBinding::new("ctrl-b", ToggleBold, c),
        KeyBinding::new("ctrl-i", ToggleItalic, c),
        // Tab memindahkan fokus, bukan mengetik tab.
        KeyBinding::new("tab", FocusNextField, c),
        KeyBinding::new("shift-tab", FocusPrevField, c),
    ]);
}

pub enum NotesEvent {
    /// Teks berubah karena user (bukan `set_text`).
    Change,
    Blur,
}

/// Satu baris sumber yang sudah di-layout.
struct Row {
    /// Range byte baris di sumber, tanpa newline.
    source: Range<usize>,
    line: DisplayLine,
    wrapped: WrappedLine,
    /// Posisi atas relatif ke elemen.
    top: Pixels,
    line_height: Pixels,
    indent: Pixels,
}

/// Layout frame terakhir.
struct Frame {
    /// Teks sumber saat layout dibuat; layout basi bila beda.
    text: String,
    rows: Vec<Row>,
    bounds: Bounds<Pixels>,
}

impl Frame {
    /// Baris yang memuat offset sumber.
    fn row_for(&self, offset: usize) -> Option<&Row> {
        self.rows.iter().find(|r| offset >= r.source.start && offset <= r.source.end)
    }

    /// Posisi (window) offset sumber, sudut kiri atas caret, beserta tinggi barisnya.
    fn caret(&self, offset: usize) -> Option<(Point<Pixels>, Pixels)> {
        let row = self.row_for(offset)?;
        let index = row.line.to_display(offset - row.source.start);
        let pos = row.wrapped.position_for_index(index, row.line_height).unwrap_or_default();
        Some((self.bounds.origin + point(row.indent + pos.x, row.top + pos.y), row.line_height))
    }
}

pub struct NotesEditor {
    buffer: Buffer,
    focus: FocusHandle,
    scroll: ScrollHandle,
    last: Option<Rc<Frame>>,
    /// Gulir sampai caret terlihat di frame berikutnya.
    reveal: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<NotesEvent> for NotesEditor {}

impl Focusable for NotesEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl NotesEditor {
    pub fn new(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let on_focus = cx.on_focus(&focus, window, |_, _, cx| cx.notify());
        let on_blur = cx.on_blur(&focus, window, |this, _, cx| {
            this.buffer.unmark();
            cx.emit(NotesEvent::Blur);
            cx.notify();
        });
        NotesEditor {
            buffer: Buffer::new(text),
            focus,
            scroll: ScrollHandle::new(),
            last: None,
            reveal: false,
            _subscriptions: vec![on_focus, on_blur],
        }
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    /// Ganti isi dari luar (store); tidak mengirim `Change`.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.buffer.set_text(text);
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    #[cfg(test)]
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.buffer.select_all();
        cx.notify();
    }

    /// Tinggi tiap baris sumber di layout frame terakhir.
    #[cfg(test)]
    pub fn row_heights(&self) -> Vec<Pixels> {
        let Some(frame) = self.frame() else { return Vec::new() };
        frame.rows.iter().map(|r| r.wrapped.size(r.line_height).height.max(r.line_height)).collect()
    }

    #[cfg(test)]
    pub fn is_composing(&self) -> bool {
        self.buffer.marked().is_some()
    }

    /// Baris yang tampil. Saat `focused`, baris caret tampil utuh (raw); baris lain terformat.
    pub fn shown(&self, focused: bool) -> Vec<DisplayLine> {
        let text = self.buffer.text();
        let caret = focused.then(|| self.buffer.line_at(self.buffer.head()));
        let mut in_fence = false;
        self.buffer
            .lines()
            .into_iter()
            .enumerate()
            .map(|(i, range)| {
                let line = &text[range];
                let spans = markdown::line_spans(line, &mut in_fence);
                markdown::display(line, &spans, caret == Some(i))
            })
            .collect()
    }

    /// Ubah teks lewat `Buffer`; `Change` hanya bila isinya benar-benar berubah.
    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Buffer)) {
        let before = self.buffer.text().to_string();
        change(&mut self.buffer);
        self.reveal = true;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
        if self.buffer.text() != before {
            cx.emit(NotesEvent::Change);
        }
    }

    /// Gerak caret atau seleksi.
    fn motion(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Buffer)) {
        change(&mut self.buffer);
        self.reveal = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn on_key_action(&mut self, action: &dyn Action, window: &mut Window, cx: &mut Context<Self>) {
        let a = action.as_any();
        macro_rules! go {
            ($($ty:ty => $method:ident($extend:expr)),* $(,)?) => {
                $(if a.is::<$ty>() {
                    return self.motion(window, cx, |b| b.$method($extend));
                })*
            };
        }
        go!(
            MoveLeft => move_left(false),
            MoveRight => move_right(false),
            SelectLeft => move_left(true),
            SelectRight => move_right(true),
            WordLeft => move_word_left(false),
            WordRight => move_word_right(false),
            SelectWordLeft => move_word_left(true),
            SelectWordRight => move_word_right(true),
            LineStart => move_line_start(false),
            LineEnd => move_line_end(false),
            SelectLineStart => move_line_start(true),
            SelectLineEnd => move_line_end(true),
            TextStart => move_text_start(false),
            TextEnd => move_text_end(false),
            SelectTextStart => move_text_start(true),
            SelectTextEnd => move_text_end(true),
        );
        if a.is::<SelectEverything>() {
            self.motion(window, cx, |b| b.select_all());
        } else if a.is::<DeleteBack>() {
            self.edit(window, cx, |b| b.backspace());
        } else if a.is::<DeleteForward>() {
            self.edit(window, cx, |b| b.delete());
        } else if a.is::<DeleteWordBack>() {
            self.edit(window, cx, |b| b.backspace_word());
        } else if a.is::<DeleteWordForward>() {
            self.edit(window, cx, |b| b.delete_word());
        } else if a.is::<NewLine>() {
            // Enter saat komposisi IME milik IME.
            if self.buffer.marked().is_none() {
                self.edit(window, cx, |b| b.insert("\n"));
            }
        } else if a.is::<UndoEdit>() {
            self.edit(window, cx, |b| {
                b.undo();
            });
        } else if a.is::<RedoEdit>() {
            self.edit(window, cx, |b| {
                b.redo();
            });
        } else if a.is::<ToggleBold>() {
            self.edit(window, cx, |b| {
                b.toggle_mark("**");
            });
        } else if a.is::<ToggleItalic>() {
            self.edit(window, cx, |b| {
                b.toggle_mark("*");
            });
        } else if a.is::<FocusNextField>() {
            window.focus_next(cx);
        } else if a.is::<FocusPrevField>() {
            window.focus_prev(cx);
        }
    }

    /// Layout frame terakhir, hanya bila masih cocok dengan teks.
    fn frame(&self) -> Option<&Frame> {
        self.last.as_deref().filter(|f| f.text == self.buffer.text())
    }
}

impl Render for NotesEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root =
            div().id("notes-editor").key_context(CONTEXT).track_focus(&self.focus).size_full().flex().flex_col();
        macro_rules! bind {
            ($($ty:ty),* $(,)?) => {
                $(root = root.on_action(cx.listener(|this, action: &$ty, window, cx| {
                    this.on_key_action(action, window, cx)
                }));)*
            };
        }
        bind!(
            MoveLeft,
            MoveRight,
            SelectLeft,
            SelectRight,
            WordLeft,
            WordRight,
            SelectWordLeft,
            SelectWordRight,
            LineStart,
            LineEnd,
            SelectLineStart,
            SelectLineEnd,
            TextStart,
            TextEnd,
            SelectTextStart,
            SelectTextEnd,
            DeleteBack,
            DeleteForward,
            DeleteWordBack,
            DeleteWordForward,
            NewLine,
            SelectEverything,
            UndoEdit,
            RedoEdit,
            ToggleBold,
            ToggleItalic,
            FocusNextField,
            FocusPrevField,
        );
        root.child(
            div()
                .id("notes-scroll")
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(NotesElement { editor: cx.entity() }),
        )
    }
}

impl EntityInputHandler for NotesEditor {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.buffer.range_from_utf16(range_utf16);
        actual_range.replace(self.buffer.range_to_utf16(range.clone()));
        Some(self.buffer.text()[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let range = self.buffer.selection();
        Some(UTF16Selection {
            range: self.buffer.range_to_utf16(range),
            reversed: self.buffer.head() < self.buffer.anchor(),
        })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.buffer.range_from_utf16(range_utf16);
        self.motion(window, cx, |b| {
            b.move_to(range.start, false);
            b.move_to(range.end, true);
        });
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.to_utf16(self.buffer.text().len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.buffer.marked().map(|r| self.buffer.range_to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer.unmark();
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Karakter kontrol (tab, newline dari platform) lewat action, bukan teks.
        if text.chars().any(|c| c.is_control()) && text.chars().all(|c| c.is_control()) {
            return;
        }
        let range = range_utf16.map(|r| self.buffer.range_from_utf16(r));
        self.edit(window, cx, |b| b.replace(range, text));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        selected_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16.map(|r| self.buffer.range_from_utf16(r));
        // Seleksi UTF-16 relatif ke `text` diubah ke byte dalam `text`.
        let selected = selected_utf16.map(|r| utf16_to_byte(text, r.start)..utf16_to_byte(text, r.end));
        self.edit(window, cx, |b| b.replace_and_mark(range, text, selected));
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.buffer.range_from_utf16(range_utf16);
        let frame = self.frame()?;
        let (start, height) = frame.caret(range.start)?;
        let (end, _) = frame.caret(range.end)?;
        let end = if end.y == start.y { end } else { start };
        Some(Bounds::from_corners(start, point(end.x.max(start.x), start.y + height)))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let frame = self.frame()?;
        let local = position - frame.bounds.origin;
        let row = frame.rows.iter().rev().find(|r| local.y >= r.top).or(frame.rows.first())?;
        let inside = point(local.x - row.indent, local.y - row.top);
        let index = match row.wrapped.closest_index_for_position(inside, row.line_height) {
            Ok(i) | Err(i) => i,
        };
        Some(self.buffer.to_utf16(row.source.start + row.line.to_source(index)))
    }
}

/// Offset UTF-16 dalam `text` jadi byte, dibulatkan ke batas karakter.
fn utf16_to_byte(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (i, c) in text.char_indices() {
        if count >= units {
            return i;
        }
        count += c.len_utf16();
    }
    text.len()
}

/// Gaya per baris dan per run dari span Markdown.
#[derive(Clone)]
struct Look {
    font: Font,
    mono: SharedString,
    fg: Hsla,
}

fn gray() -> Hsla {
    hsla(0.0, 0.0, 0.5, 1.0)
}

/// Ukuran font baris dari heading-nya.
fn line_size(line: &DisplayLine) -> f32 {
    let scale = line
        .spans
        .iter()
        .map(|s| match s.mark {
            Mark::H1 => 1.45,
            Mark::H2 => 1.25,
            Mark::H3 => 1.1,
            _ => 1.0,
        })
        .fold(1.0_f32, f32::max);
    BASE_SIZE * scale
}

fn line_indent(line: &DisplayLine) -> Pixels {
    if line.spans.iter().any(|s| s.mark == Mark::Quote) { px(QUOTE_INDENT) } else { px(0.0) }
}

/// Run untuk satu baris: dipotong di semua batas span, tiap potongan memakai gabungan mark yang
/// menutupinya (span boleh bertumpuk, mis. Strike + Dim).
fn runs(line: &DisplayLine, look: &Look) -> Vec<TextRun> {
    let len = line.text.len();
    if len == 0 {
        return Vec::new();
    }
    let mut cuts = vec![0, len];
    for s in &line.spans {
        cuts.push(s.range.start.min(len));
        cuts.push(s.range.end.min(len));
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let (start, end) = (w[0], w[1]);
            let mut font = look.font.clone();
            let mut color = look.fg;
            let mut background = None;
            let mut underline = None;
            let mut strike = None;
            for s in line.spans.iter().filter(|s| s.range.start <= start && s.range.end >= end) {
                match s.mark {
                    Mark::H1 | Mark::H2 | Mark::H3 | Mark::Bold => font.weight = FontWeight::BOLD,
                    Mark::Italic => font.style = FontStyle::Italic,
                    Mark::Strike => strike = Some(StrikethroughStyle { thickness: px(1.0), color: None }),
                    Mark::Code => {
                        font.family = look.mono.clone();
                        background = Some(hsla(0.0, 0.0, 0.5, 0.18));
                    }
                    Mark::Quote => {
                        font.style = FontStyle::Italic;
                        color = gray();
                    }
                    Mark::Link => underline = Some(UnderlineStyle { thickness: px(1.0), color: None, wavy: false }),
                    Mark::Dim => color = gray(),
                    Mark::Hide => {}
                }
            }
            TextRun { len: end - start, font, color, background_color: background, underline, strikethrough: strike }
        })
        .collect()
}

struct NotesElement {
    editor: Entity<NotesEditor>,
}

type Shared = Rc<RefCell<Vec<Row>>>;

impl Element for NotesElement {
    type RequestLayoutState = Shared;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let editor = self.editor.read(cx);
        let focused = editor.focus.is_focused(window);
        let shown = editor.shown(focused);
        let sources = editor.buffer.lines();
        let style = window.text_style();
        let look = Look { font: style.font(), mono: Theme::global(cx).mono_font_family.clone(), fg: style.color };
        let shared: Shared = Rc::default();
        let out = shared.clone();
        let mut layout_style = Style::default();
        layout_style.size.width = relative(1.0).into();
        layout_style.min_size.height = relative(1.0).into();
        let id = window.request_measured_layout(layout_style, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                _ => px(400.0),
            });
            let mut rows = Vec::with_capacity(shown.len());
            let mut top = px(0.0);
            for (line, source) in shown.iter().zip(&sources) {
                let size = line_size(line);
                let line_height = px((size * LINE_HEIGHT).round());
                let indent = line_indent(line);
                let runs = runs(line, &look);
                let wrapped = window
                    .text_system()
                    .shape_text(line.text.clone().into(), px(size), &runs, Some((width - indent).max(px(1.0))), None)
                    .ok()
                    .and_then(|lines| lines.into_iter().next())
                    .unwrap_or_default();
                let height = wrapped.size(line_height).height.max(line_height);
                rows.push(Row { source: source.clone(), line: line.clone(), wrapped, top, line_height, indent });
                top += height;
            }
            *out.borrow_mut() = rows;
            size(width, top)
        });
        (id, shared)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        shared: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let rows = std::mem::take(&mut *shared.borrow_mut());
        let editor = self.editor.read(cx);
        let focus = editor.focus.clone();
        let focused = focus.is_focused(window);
        let selection = editor.buffer.selection();
        let head = editor.buffer.head();
        let frame = Rc::new(Frame { text: editor.buffer.text().to_string(), rows, bounds });
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.editor.clone()), cx);

        let selection_color = Theme::global(cx).selection;
        if focused && !selection.is_empty() {
            for row in &frame.rows {
                let start = selection.start.max(row.source.start);
                let end = selection.end.min(row.source.end);
                // Seleksi melewati newline: baris kosong tetap diberi sedikit sorotan.
                let through = selection.end > row.source.end && selection.start <= row.source.end;
                if start > end || (start == end && !through) {
                    continue;
                }
                paint_selection(window, &frame, row, start, end, through, selection_color);
            }
        }
        for row in &frame.rows {
            let origin = bounds.origin + point(row.indent, row.top);
            row.wrapped.paint_background(origin, row.line_height, TextAlign::Left, None, window, cx).ok();
            row.wrapped.paint(origin, row.line_height, TextAlign::Left, None, window, cx).ok();
        }
        let caret = frame.caret(head);
        if focused && let Some((at, height)) = caret {
            let color = window.text_style().color;
            window.paint_quad(fill(Bounds::new(at, size(px(1.5), height)), color));
        }

        let editor = self.editor.clone();
        let reveal = editor.update(cx, |editor, _| {
            editor.last = Some(frame);
            std::mem::take(&mut editor.reveal)
        });
        if reveal
            && focused
            && let Some((at, height)) = caret
        {
            let scroll = editor.read(cx).scroll.clone();
            let view = scroll.bounds();
            let mut offset = scroll.offset();
            if at.y < view.top() {
                offset.y += view.top() - at.y;
            } else if at.y + height > view.bottom() {
                offset.y -= at.y + height - view.bottom();
            }
            if offset != scroll.offset() {
                scroll.set_offset(offset);
                window.refresh();
            }
        }
    }
}

/// Sorotan seleksi dalam satu baris sumber, dari `start` sampai `end` (byte sumber), mengikuti wrap.
fn paint_selection(
    window: &mut Window,
    frame: &Frame,
    row: &Row,
    start: usize,
    end: usize,
    through: bool,
    color: Hsla,
) {
    let Some((a, height)) = frame.caret(start) else { return };
    let Some((b, _)) = frame.caret(end) else { return };
    let left = frame.bounds.left() + row.indent;
    let right = frame.bounds.right();
    let tail = if through { px(6.0) } else { px(0.0) };
    if a.y == b.y {
        window.paint_quad(fill(Bounds::from_corners(a, point(b.x + tail, b.y + height)), color));
        return;
    }
    window.paint_quad(fill(Bounds::from_corners(a, point(right, a.y + height)), color));
    if b.y > a.y + height {
        window.paint_quad(fill(Bounds::from_corners(point(left, a.y + height), point(right, b.y)), color));
    }
    window.paint_quad(fill(Bounds::from_corners(point(left, b.y), point(b.x + tail, b.y + height)), color));
}
