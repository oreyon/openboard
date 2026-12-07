//! Komponen kecil yang dipakai semua halaman: chip, icon status/type/priority, tile project,
//! tombol, badge, progress, dan block. Angka jarak dan warna dari `linux/src/style.css`.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;
use openboard_core::{Priority, Project, TaskKind, TaskStatus};

use crate::assets;
use crate::theme::{Palette, Rgb};

/// Token warna sistem yang bisa dipilih untuk label dan project.
pub const TOKENS: [&str; 10] = ["indigo", "blue", "teal", "green", "yellow", "orange", "red", "pink", "purple", "gray"];
pub const KINDS: [TaskKind; 4] = [TaskKind::Task, TaskKind::Feature, TaskKind::Improvement, TaskKind::Bug];
pub const PRIOS: [Priority; 5] =
    [Priority::Urgent, Priority::High, Priority::Medium, Priority::Low, Priority::NoPriority];

/// Merah teks overdue.
pub const OVERDUE: Rgb = Rgb(1.0, 69.0 / 255.0, 58.0 / 255.0);

pub fn kind_title(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Task => "Task",
        TaskKind::Feature => "Feature",
        TaskKind::Improvement => "Improvement",
        TaskKind::Bug => "Bug",
    }
}

actions!(parts, [Reveal]);

/// Bounds elemen yang baru difokus Tab, dibaca bertahap oleh container scroll di atasnya.
#[derive(Default)]
struct Target(Option<Bounds<Pixels>>);

impl Global for Target {}

/// Setelah Tab memindah fokus, kirim `Reveal` dari elemen fokus ke atas, supaya container
/// `reveal_in` menggulirnya ke dalam layar (perilaku GTK).
pub fn init(cx: &mut App) {
    cx.observe_keystrokes(|event, window, cx| {
        if event.keystroke.key == "tab" {
            cx.default_global::<Target>().0 = None;
            window.dispatch_action(Box::new(Reveal), cx);
        }
    })
    .detach();
}

/// Tab stop dengan cincin accent saat fokus datang dari keyboard (daftar `tab_stop` GTK). Elemen
/// harus sudah punya id dan border, supaya cincin tidak menggeser layout. `stop` mati selama ada
/// lapis di atas halaman, jadi Tab tidak masuk ke belakang dialog.
pub fn focus_stop<E: InteractiveElement + ParentElement>(element: E, stop: bool, ring: impl Into<Hsla>) -> E {
    let ring: Hsla = ring.into();
    // Canvas transparan seukuran elemen: satu-satunya cara tahu bounds-nya saat `Reveal` datang.
    let bounds = Rc::new(Cell::new(Bounds::default()));
    let store = bounds.clone();
    element
        .tab_index(0)
        .tab_stop(stop)
        .focus_visible(move |style| style.border_color(ring))
        .on_action(move |_: &Reveal, _, cx| {
            cx.default_global::<Target>().0 = Some(bounds.get());
            cx.propagate();
        })
        // Canvas absolute ada di dalam border 1px, jadi dilebarkan lagi sebesar itu.
        .child(
            canvas(move |area, _, _| store.set(area.dilate(px(1.0))), |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
}

/// Container scroll yang menggulir elemen fokus ke dalam layar. Bounds target ikut digeser supaya
/// container di luarnya (lane lalu board) menghitung dari posisi yang baru.
pub fn reveal_in<E: StatefulInteractiveElement>(element: E, handle: ScrollHandle) -> E {
    element.track_scroll(&handle).on_action(move |_: &Reveal, window, cx| {
        cx.propagate();
        let Some(mut target) = cx.default_global::<Target>().0 else { return };
        let view = handle.bounds();
        let delta = point(
            shift(target.left(), target.right(), view.left(), view.right()),
            shift(target.top(), target.bottom(), view.top(), view.bottom()),
        );
        if delta == Point::default() {
            return;
        }
        handle.set_offset(handle.offset() + delta);
        target.origin += delta;
        cx.default_global::<Target>().0 = Some(target);
        window.refresh();
    })
}

/// Geseran satu sumbu supaya `lo..hi` masuk ke `view_lo..view_hi`; awal elemen didahulukan bila
/// elemennya lebih besar dari view.
fn shift(lo: Pixels, hi: Pixels, view_lo: Pixels, view_hi: Pixels) -> Pixels {
    if lo < view_lo {
        view_lo - lo
    } else if hi > view_hi {
        (view_hi - hi).max(view_lo - lo)
    } else {
        px(0.0)
    }
}

pub fn prio_title(priority: Priority) -> &'static str {
    match priority {
        Priority::Urgent => "Urgent",
        Priority::High => "High",
        Priority::Medium => "Medium",
        Priority::Low => "Low",
        Priority::NoPriority => "No priority",
    }
}

/// Warna label atau project: token sistem (`indigo`) atau `#RRGGBB`.
pub fn color(text: &str, dark: bool) -> Rgb {
    if text.starts_with('#') { Rgb::hex(text).unwrap_or_else(|| Rgb::token("", dark)) } else { Rgb::token(text, dark) }
}

/// Icon UI dari `assets::ui_icon` dengan ukuran dan warna.
pub fn icon(name: &str, size: f32, color: Rgba) -> Svg {
    svg().path(assets::ui_path(name)).size(px(size)).flex_none().text_color(color)
}

/// Icon type task dengan warnanya.
pub fn kind_icon(kind: TaskKind, size: f32, dark: bool) -> Svg {
    let (name, token) = match kind {
        TaskKind::Task => ("kind-task", "blue"),
        TaskKind::Bug => ("kind-bug", "red"),
        TaskKind::Feature => ("kind-feature", "indigo"),
        TaskKind::Improvement => ("kind-improvement", "green"),
    };
    icon(name, size, Rgb::token(token, dark).rgba())
}

/// Chip bergaris untuk properti task. `text` `None` memakai warna teks halaman yang diredupkan;
/// isi dengan warna lain untuk, misalnya, due date overdue.
pub fn chip(palette: &Palette, text: Option<Rgba>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .h(px(20.0))
        .px_1p5()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .text_size(px(11.0))
        .text_color(text.unwrap_or(palette.page_fg.alpha(0.75)))
}

/// Tiga bar sinyal dengan warna `fg` (warna teks tempat bar duduk, `currentColor` di GTK);
/// urgent jadi kotak merah dengan tanda seru. `None` untuk tanpa priority.
pub fn priority_bars(priority: Priority, palette: &Palette, fg: Rgb) -> Option<AnyElement> {
    let level = match priority {
        Priority::NoPriority => return None,
        Priority::Low => 1,
        Priority::Medium => 2,
        Priority::High => 3,
        Priority::Urgent => {
            let red = Rgb::token("red", palette.dark);
            return Some(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(12.0))
                    .rounded_sm()
                    .bg(red.rgba())
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(Rgb::gray(1.0).rgba())
                    .child("!")
                    .into_any_element(),
            );
        }
    };
    let bars = (1..=3).map(|i| {
        let alpha = if i <= level { 0.8 } else { 0.2 };
        div().w(px(3.0)).h(px(3.0 + 3.0 * i as f32)).rounded_sm().bg(fg.alpha(alpha))
    });
    Some(div().flex().items_end().gap(px(1.5)).h(px(12.0)).children(bars).into_any_element())
}

/// Icon status lane: lingkaran putus-putus untuk Backlog, lingkaran untuk To Do,
/// setengah isi untuk In Progress, dan centang untuk Done.
pub fn status_icon(status: TaskStatus, dark: bool) -> AnyElement {
    let ring = |token: &str| {
        div().size(px(14.0)).flex_none().rounded_full().border_2().border_color(Rgb::token(token, dark).rgba())
    };
    match status {
        TaskStatus::Backlog => ring("gray").border_dashed().into_any_element(),
        TaskStatus::Todo => ring("gray").into_any_element(),
        TaskStatus::Doing => ring("yellow")
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(6.0)).rounded_full().bg(Rgb::token("yellow", dark).rgba()))
            .into_any_element(),
        TaskStatus::Done => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(14.0))
            .rounded_full()
            .bg(Rgb::token("indigo", dark).rgba())
            .child(icon("check", 10.0, Rgb::gray(1.0).rgba()))
            .into_any_element(),
    }
}

/// Icon project: emoji, atau SVG Phosphor dengan warna `fg`. Project tanpa icon jadi folder.
pub fn project_tile(project: &Project, size: f32, fg: Rgba) -> AnyElement {
    if assets::is_emoji(&project.icon) {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(size))
            .text_size(px(size * 0.9))
            .line_height(px(size))
            .child(project.icon.clone())
            .into_any_element()
    } else {
        svg()
            .path(assets::project_icon_path(&project.icon))
            .size(px(size))
            .flex_none()
            .text_color(fg)
            .into_any_element()
    }
}

/// Tombol pill: latar `currentColor` 0.1 (hover 0.16, aktif 0.22), radius 6, padding 3x10.
pub fn pill(id: impl Into<ElementId>, label: impl Into<SharedString>, fg: Rgb, on: bool, stop: bool) -> Stateful<Div> {
    let button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px(px(9.0))
        .py(px(2.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg.rgba())
        .bg(fg.alpha(if on { 0.22 } else { 0.1 }))
        .hover(move |style| style.bg(fg.alpha(if on { 0.22 } else { 0.16 })))
        .child(label.into());
    focus_stop(button, stop, fg.alpha(0.6))
}

/// Tombol utama: latar accent, teks putih.
pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>, accent: Rgb, stop: bool) -> Stateful<Div> {
    let hover = accent.mix(Rgb::gray(0.0), 0.12);
    let button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(11.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .text_color(Rgb::gray(1.0).rgba())
        .bg(accent.rgba())
        .hover(move |style| style.bg(hover.rgba()))
        .child(label.into());
    // Cincin accent di atas latar accent tidak kelihatan, jadi digelapkan.
    focus_stop(button, stop, accent.mix(Rgb::gray(0.0), 0.5).rgba())
}

/// Tombol icon bulat kecil (24 px) tanpa latar; hover `currentColor` 0.1.
pub fn icon_button(id: impl Into<ElementId>, name: &str, fg: Rgb, stop: bool) -> Stateful<Div> {
    let button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.0))
        .rounded_full()
        .cursor_pointer()
        .hover(move |style| style.bg(fg.alpha(0.1)))
        .border_1()
        .border_color(transparent_black())
        .child(icon(name, 14.0, fg.alpha(0.75)));
    focus_stop(button, stop, fg.alpha(0.6))
}

/// Badge hitungan: radius 9, padding 0x7, 11 px semibold.
pub fn badge(count: usize, fg: Rgb) -> Div {
    div()
        .flex_none()
        .px(px(7.0))
        .rounded(px(9.0))
        .bg(fg.alpha(0.1))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg.alpha(0.6))
        .child(count.to_string())
}

/// Progress bar 5 px, radius 3: `done` dari `total` diisi warna accent.
pub fn progress(done: usize, total: usize, fg: Rgb, accent: Rgb) -> Div {
    let fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    div()
        .flex_1()
        .h(px(5.0))
        .rounded(px(3.0))
        .overflow_hidden()
        .bg(fg.alpha(0.1))
        .child(div().h_full().w(relative(fraction.clamp(0.0, 1.0))).rounded(px(3.0)).bg(accent.rgba()))
}

/// Block halaman: latar card, radius 12, padding 16x18, header icon + judul tebal.
pub fn block(icon_name: &str, title: impl Into<SharedString>, palette: &Palette) -> Div {
    let fg = palette.page_fg;
    let head = div()
        .flex()
        .items_center()
        .gap_2()
        .mb(px(6.0))
        .child(icon(icon_name, 14.0, fg.alpha(0.75)))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()));
    div().flex().flex_col().gap_1().px(px(18.0)).py(px(16.0)).rounded(px(12.0)).bg(palette.card.rgba()).child(head)
}
