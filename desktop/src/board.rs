//! Board Kanban: satu kolom 304 px per lane (Backlog ikut), board scroll horizontal,
//! tiap lane scroll vertikal. Icon status, type, dan priority disederhanakan dari app GTK.

use gpui_kit::component::input::{Escape, Input};
use gpui_kit::*;
use openboard_core::{Lane, TaskItem};

use crate::dates;
use crate::parts::{self, chip};
use crate::theme::Palette;
use crate::workspace::{DraggedCard, Workspace};

const LANE_WIDTH: f32 = 304.0;

pub fn board(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> impl IntoElement {
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let lanes = workspace.lanes.iter().map(|lane| {
        let tasks: Vec<&TaskItem> = workspace.shown(lane);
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
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_1()
        .pb_2()
        .child(parts::status_icon(lane.status, palette.dark))
        .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(lane.name.clone()))
        .child(parts::badge(tasks.len(), palette.page_fg));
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
    let top = div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_size(px(11.0))
        .text_color(dim)
        .child(parts::kind_icon(task.kind, 14.0, dark))
        .child(format!("{key}-{}", task.number));

    let mut chips: Vec<AnyElement> = Vec::new();
    if let Some(bars) = parts::priority_bars(task.priority, palette) {
        chips.push(chip(palette, None).child(bars).into_any_element());
    }
    for label in workspace.labels.iter().filter(|l| task.label_ids.contains(&l.id)) {
        let dot = div().size(px(7.0)).rounded_full().bg(parts::color(&label.color, dark).rgba());
        chips.push(chip(palette, None).child(dot).child(label.name.clone()).into_any_element());
    }
    if let Some(module) = task.module_id.as_ref().and_then(|id| workspace.modules.iter().find(|m| &m.id == id)) {
        let icon = parts::icon("cube", 11.0, dim);
        chips.push(chip(palette, None).child(icon).child(module.name.clone()).into_any_element());
    }
    if let Some(due) = task.due_date.as_deref().and_then(dates::short_date) {
        let icon = parts::icon("calendar", 11.0, dim);
        chips.push(chip(palette, None).child(icon).child(due).into_any_element());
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
