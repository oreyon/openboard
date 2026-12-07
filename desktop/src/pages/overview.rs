//! Overview project: Progress (bar, persen, open/done/overdue) dan Lanes (jumlah per lane).
//! Port dari `overview` di `linux/src/pages.rs`.

use gpui_kit::*;
use openboard_core::{TaskItem, TaskStatus};

use crate::dates;
use crate::pages::home::is_overdue;
use crate::parts;
use crate::theme::Palette;
use crate::workspace::Workspace;

pub fn percent(done: usize, total: usize) -> String {
    format!("{}%", done * 100 / total.max(1))
}

/// Kalimat di bawah bar Progress: "3 open, 2 done, 1 overdue".
pub fn summary(tasks: &[TaskItem], today: &str) -> String {
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
    let overdue = tasks.iter().filter(|t| is_overdue(t, today)).count();
    format!("{} open, {} done, {} overdue", tasks.len() - done, done, overdue)
}

pub fn page(workspace: &Workspace, palette: &Palette, _cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let tasks = &workspace.tasks;
    let today = dates::day_from(workspace.clock.today(), 0);
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();

    let numbers = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(parts::progress(done, tasks.len(), fg, palette.accent))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(percent(done, tasks.len())));
    let progress = parts::block("grid", "Progress", palette)
        .id("overview-progress")
        .child(numbers)
        .child(div().text_color(fg.alpha(0.6)).child(summary(tasks, &today)))
        .test_support();

    let mut lanes = parts::block("kanban", "Lanes", palette);
    for lane in &workspace.lanes {
        let count = tasks.iter().filter(|t| t.lane_id == lane.id).count();
        let row = div()
            .id(SharedString::from(format!("overview-lane-{}", lane.id)))
            .flex()
            .items_center()
            .gap(px(10.0))
            .mt(px(4.0))
            .child(parts::status_icon(lane.status, palette.dark))
            .child(div().w(px(130.0)).flex_none().truncate().child(lane.name.clone()))
            .child(parts::progress(count, tasks.len(), fg, palette.accent))
            .child(div().w(px(36.0)).flex_none().text_right().text_color(fg.alpha(0.6)).child(count.to_string()));
        lanes = lanes.child(row.test_support());
    }

    let body = div().flex().flex_col().gap(px(14.0)).p(px(18.0)).child(progress).child(lanes);
    let page = div().id("page-overview").flex_1().min_h(px(0.0)).overflow_y_scroll().child(body);
    parts::reveal_in(page, workspace.scroll("page-overview")).test_support().into_any_element()
}
