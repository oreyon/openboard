//! Board Kanban: satu kolom 304 px per lane (Backlog ikut), board scroll horizontal,
//! tiap lane scroll vertikal. Icon status, type, dan priority disederhanakan dari app GTK.

use gpui_kit::component::input::{Escape, Input};
use gpui_kit::*;
use openboard_core::{Lane, Priority, TaskItem, TaskKind, TaskStatus};

use crate::assets;
use crate::theme::{Palette, Rgb};
use crate::workspace::{DraggedCard, Workspace};

const LANE_WIDTH: f32 = 304.0;

/// Warna label atau project: token sistem (`indigo`) atau `#RRGGBB`.
pub fn color(text: &str, dark: bool) -> Rgb {
    if text.starts_with('#') { Rgb::hex(text).unwrap_or_else(|| Rgb::token("", dark)) } else { Rgb::token(text, dark) }
}

pub fn board(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> impl IntoElement {
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let lanes = workspace.lanes.iter().map(|lane| {
        let tasks: Vec<&TaskItem> = workspace.tasks.iter().filter(|t| t.lane_id == lane.id).collect();
        lane_column(workspace, palette, &key, lane, &tasks, cx).into_any_element()
    });
    let lanes: Vec<AnyElement> = lanes.collect();
    // Lane jadi child langsung board supaya lebar konten masuk hitungan scroll horizontal.
    div().id("board").size_full().overflow_x_scroll().flex().gap(px(14.0)).p(px(14.0)).children(lanes).test_support()
}

fn lane_column(
    workspace: &Workspace,
    palette: &Palette,
    key: &str,
    lane: &Lane,
    tasks: &[&TaskItem],
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let dim = palette.page_fg.alpha(0.55);
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_1()
        .pb_2()
        .child(status_icon(lane.status, palette.dark))
        .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(lane.name.clone()))
        .child(
            div()
                .px_1p5()
                .rounded_full()
                .bg(palette.page_fg.alpha(0.08))
                .text_size(px(11.0))
                .text_color(dim)
                .child(tasks.len().to_string()),
        );
    let cards = tasks.iter().map(|task| card(workspace, palette, key, task));
    // Bounds card dicatat tiap prepaint (sudah termasuk offset scroll lane) untuk menghitung posisi drop.
    let ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    let store = workspace.card_bounds.clone();
    let lane_key = lane.id.clone();
    let list = div()
        .on_children_prepainted(move |bounds, _, _| {
            store.borrow_mut().insert(lane_key.clone(), ids.iter().cloned().zip(bounds).collect());
        })
        .id(SharedString::from(format!("lane-list-{}", lane.id)))
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .children(cards);
    let lane_id = lane.id.clone();
    let drop_target = palette.page_fg.alpha(0.06);
    div()
        .id(SharedString::from(format!("lane-{}", lane.id)))
        .drag_over::<DraggedCard>(move |style, _, _, _| style.bg(drop_target))
        .on_drop(cx.listener(move |this, card: &DraggedCard, window, cx| {
            this.drop_card(card, &lane_id, window.mouse_position().y, cx);
        }))
        .flex()
        .flex_col()
        .flex_none()
        .w(px(LANE_WIDTH))
        .h_full()
        .p_2()
        .rounded(px(12.0))
        .bg(palette.lane.rgba())
        .child(header)
        .child(list)
        .child(new_task_row(workspace, palette, lane, cx))
        .test_support()
}

/// Tombol "New task" di bawah lane, atau field input bila sedang terbuka di lane ini.
fn new_task_row(workspace: &Workspace, palette: &Palette, lane: &Lane, cx: &mut Context<Workspace>) -> AnyElement {
    if let Some(new_task) = workspace.new_task.as_ref().filter(|n| n.lane_id == lane.id) {
        return div()
            .id(SharedString::from(format!("new-task-input-{}", lane.id)))
            .flex_none()
            .pt_2()
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_new_task(cx)))
            .child(Input::new(&new_task.state))
            .test_support()
            .into_any_element();
    }
    let fg = palette.page_fg;
    let lane_id = lane.id.clone();
    div()
        .id(SharedString::from(format!("new-task-{}", lane.id)))
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .mt_2()
        .px_2()
        .py_1p5()
        .rounded_lg()
        .cursor_pointer()
        .text_color(fg.alpha(0.6))
        .hover(move |style| style.bg(fg.alpha(0.06)))
        .on_click(cx.listener(move |this, _, window, cx| this.open_new_task(lane_id.clone(), window, cx)))
        .child("+ New task")
        .test_support()
        .into_any_element()
}

/// Gambar card yang mengikuti pointer saat drag.
struct CardPreview {
    title: String,
    background: Rgba,
    border: Rgba,
    foreground: Rgba,
}

impl Render for CardPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(LANE_WIDTH - 16.0))
            .p_2p5()
            .rounded(px(10.0))
            .bg(self.background)
            .border_1()
            .border_color(self.border)
            .shadow_lg()
            .opacity(0.9)
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.foreground)
            .child(self.title.clone())
    }
}

fn card(workspace: &Workspace, palette: &Palette, key: &str, task: &TaskItem) -> impl IntoElement {
    let dark = palette.dark;
    let dim = palette.page_fg.alpha(0.55);
    let (kind_icon, kind_color) = match task.kind {
        TaskKind::Task => ("kind-task", "blue"),
        TaskKind::Bug => ("kind-bug", "red"),
        TaskKind::Feature => ("kind-feature", "indigo"),
        TaskKind::Improvement => ("kind-improvement", "green"),
    };
    let top = div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(11.0))
        .text_color(dim)
        .child(
            svg()
                .path(assets::ui_path(kind_icon))
                .size(px(14.0))
                .flex_none()
                .text_color(Rgb::token(kind_color, dark).rgba()),
        )
        .child(format!("{key}-{}", task.number));

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(bars) = priority_bars(task.priority, palette) {
        chips.push(chip(palette).child(bars).into_any_element());
    }
    for label in workspace.labels.iter().filter(|l| task.label_ids.contains(&l.id)) {
        let dot = div().size(px(7.0)).rounded_full().bg(color(&label.color, dark).rgba());
        chips.push(chip(palette).child(dot).child(label.name.clone()).into_any_element());
    }
    if let Some(module) = task.module_id.as_ref().and_then(|id| workspace.modules.iter().find(|m| &m.id == id)) {
        let icon = svg().path(assets::ui_path("cube")).size(px(11.0)).text_color(dim);
        chips.push(chip(palette).child(icon).child(module.name.clone()).into_any_element());
    }
    if let Some(due) = task.due_date.as_deref().and_then(short_date) {
        let icon = svg().path(assets::ui_path("calendar")).size(px(11.0)).text_color(dim);
        chips.push(chip(palette).child(icon).child(due).into_any_element());
    }

    let body = div()
        .id(SharedString::from(format!("card-{}", task.id)))
        .flex()
        .flex_col()
        .flex_none()
        .gap_1p5()
        .p_2p5()
        .rounded(px(10.0))
        .bg(palette.card.rgba())
        .border_1()
        .border_color(palette.border)
        .cursor_grab()
        .on_drag(DraggedCard { id: task.id.clone(), title: task.title.clone() }, {
            let (background, border, foreground) = (palette.card.rgba(), palette.border, palette.page_fg.rgba());
            move |card, _, _, cx| cx.new(|_| CardPreview { title: card.title.clone(), background, border, foreground })
        })
        .child(top)
        .child(div().font_weight(FontWeight::SEMIBOLD).text_size(px(14.0)).child(task.title.clone()));
    let body = if chips.is_empty() { body } else { body.child(div().flex().flex_wrap().gap_1().children(chips)) };
    body.test_support()
}

fn chip(palette: &Palette) -> Div {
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
        .text_color(palette.page_fg.alpha(0.75))
}

/// Tiga bar sinyal; urgent jadi kotak merah dengan tanda seru. `None` untuk tanpa priority.
fn priority_bars(priority: Priority, palette: &Palette) -> Option<AnyElement> {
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
    let fg = palette.page_fg;
    let bars = (1..=3).map(|i| {
        let alpha = if i <= level { 0.8 } else { 0.2 };
        div().w(px(3.0)).h(px(3.0 + 3.0 * i as f32)).rounded_sm().bg(fg.alpha(alpha))
    });
    Some(div().flex().items_end().gap(px(1.5)).h(px(12.0)).children(bars).into_any_element())
}

/// Icon status lane: lingkaran putus-putus untuk Backlog, lingkaran untuk To Do,
/// setengah isi untuk In Progress, dan centang untuk Done.
fn status_icon(status: TaskStatus, dark: bool) -> AnyElement {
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
            .child(svg().path(assets::ui_path("check")).size(px(10.0)).text_color(Rgb::gray(1.0).rgba()))
            .into_any_element(),
    }
}

/// `2026-12-07` jadi `Dec 7`.
fn short_date(date: &str) -> Option<String> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = date.split('-');
    let (_, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let month: usize = month.parse().ok()?;
    let day: u32 = day.parse().ok()?;
    Some(format!("{} {day}", MONTHS.get(month.checked_sub(1)?)?))
}

#[cfg(test)]
mod tests {
    use super::short_date;

    #[::core::prelude::v1::test]
    fn short_dates() {
        assert_eq!(short_date("2026-12-07").as_deref(), Some("Dec 7"));
        assert_eq!(short_date("2026-01-31").as_deref(), Some("Jan 31"));
        assert_eq!(short_date("2026-13-01"), None);
        assert_eq!(short_date("nonsense"), None);
    }
}
