//! Work items sebagai List: per lane satu header (icon status, nama, jumlah) lalu baris task.
//! Semua lane tampil, termasuk Backlog. Port dari `list` dan `line` di `linux/src/pages.rs`.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::TaskItem;

use crate::board;
use crate::menu;
use crate::parts;
use crate::theme::Palette;
use crate::workspace::Workspace;

pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let fg = palette.page_fg;
    let mut column = div().flex().flex_col().px(px(18.0)).pb(px(18.0));
    for lane in &workspace.lanes {
        let tasks = workspace.shown(lane);
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .mt(px(14.0))
            .pb_1p5()
            .border_b_1()
            .border_color(palette.border)
            .child(parts::status_icon(lane.status, palette.dark))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(lane.name.clone()))
            .child(parts::badge(tasks.len(), fg))
            .child(div().flex_1())
            .child({
                let lid = lane.id.clone();
                parts::icon_button(format!("list-add-{}", lane.id), "plus", fg, !workspace.blocked())
                    .tooltip(|window, cx| Tooltip::new("New work item here").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.new_item(Some(lid.clone()), window, cx)))
                    .test_support()
            });
        column = column.child(header);
        for task in tasks {
            let line = task_line(workspace, palette, &key, task, cx).test_support();
            column = column.child(menu::context(line, cx.weak_entity(), board::task_items(workspace, task)));
        }
    }
    let page = div().id("page-items").flex_1().min_h(px(0.0)).overflow_y_scroll().child(column);
    parts::reveal_in(page, workspace.scroll("page-items")).test_support().into_any_element()
}

/// Satu baris task (`row-<task id>`): icon type, id, judul, chip. Klik membuka task di board
/// project-nya. Dipakai List dan Home.
pub fn task_line(
    workspace: &Workspace,
    palette: &Palette,
    key: &str,
    task: &TaskItem,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let fg = palette.page_fg;
    let selected = workspace.selected.as_ref() == Some(&task.id);
    let title = div().flex_1().min_w(px(0.0)).truncate().child(task.title.clone());
    let title = if task.status == openboard_core::TaskStatus::Done { title.opacity(0.55) } else { title };
    let mut row = div()
        .id(SharedString::from(format!("row-{}", task.id)))
        .flex()
        .items_center()
        .gap_2()
        .px(px(3.0))
        .py(px(7.0))
        .border_1()
        .border_color(fg.alpha(0.0))
        .relative()
        .child(div().absolute().left_0().right_0().bottom_0().h(px(1.0)).bg(palette.border))
        .cursor_pointer()
        .hover(move |style| style.bg(fg.alpha(0.06)))
        .child(parts::kind_icon(task.kind, 16.0, palette.dark));
    if selected {
        row = row.bg(fg.alpha(0.06));
    }
    // Id selalu tampil di List dan Home; setting "ID" hanya untuk card, sama dengan GTK.
    let id = div().flex_none().text_size(px(11.0)).text_color(fg.alpha(0.55)).child(board::task_id(key, task));
    let opened = task.clone();
    parts::focus_stop(row, !workspace.blocked(), palette.accent)
        .child(id)
        .child(title)
        .child(div().flex().flex_none().gap_1().children(board::chips(workspace, palette, task, false)))
        .on_click(cx.listener(move |this, _, _, cx| this.open_task(&opened, cx)))
}
