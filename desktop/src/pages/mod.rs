//! Halaman di samping sidebar: header (project lalu tab), toolbar opsional, lalu isi sesuai
//! `view`. Port dari `build` dan `shell` di `linux/src/pages.rs`.

mod archived;
mod home;
mod labels;
mod list;
mod menus;
mod modules;
pub mod overview;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::{Lane, Project, TaskStatus};

use crate::board;
use crate::menu;
use crate::parts;
use crate::pickers::IconTarget;
use crate::sidebar;
use crate::state::{Filter, View};
use crate::theme::{Palette, Rgb};
use crate::workspace::Workspace;

/// Isi halaman tanpa kartunya; kartu (latar, radius, margin) dipasang di `Workspace::render`.
pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let Some(project) = workspace.project() else {
        return if workspace.view == View::Home {
            column(head_only(palette, "home", "Home"), home::page(workspace, palette, cx))
        } else {
            welcome(palette, !workspace.blocked(), cx)
        };
    };
    match workspace.view {
        View::Home => column(head_only(palette, "home", "Home"), home::page(workspace, palette, cx)),
        View::Overview => {
            shell(workspace, palette, project, "grid", "Overview", None, overview::page(workspace, palette, cx), cx)
        }
        View::Items => {
            let body = if workspace.list {
                list::page(workspace, palette, cx)
            } else {
                div()
                    .id("page-items")
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .child(board::board(workspace, palette, cx))
                    .test_support()
                    .into_any_element()
            };
            let toolbar = items_toolbar(workspace, palette, cx);
            shell(workspace, palette, project, "layers", "Work items", Some(toolbar), body, cx)
        }
        View::Modules => {
            let toolbar = modules::toolbar(workspace, palette, cx);
            shell(
                workspace,
                palette,
                project,
                "cube",
                "Modules",
                Some(toolbar),
                modules::page(workspace, palette, cx),
                cx,
            )
        }
        View::Labels => {
            let toolbar = labels::toolbar(workspace, palette, cx);
            shell(workspace, palette, project, "tag", "Labels", Some(toolbar), labels::page(workspace, palette, cx), cx)
        }
        View::Archived => {
            shell(workspace, palette, project, "archive", "Archived", None, archived::page(workspace, palette, cx), cx)
        }
    }
}

/// Toolbar Work items (`items_bar` di GTK): icon, judul, jumlah; lalu chip module aktif (silang
/// kembali ke semua item), Kanban, List, Filters, Display, dan Add work item. Saat compact, Kanban
/// dan List tinggal icon.
fn items_toolbar(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let hidden = |lane: &&Lane| !workspace.list && !workspace.settings.backlog && lane.status == TaskStatus::Backlog;
    let count: usize = workspace.lanes.iter().filter(|l| !hidden(l)).map(|lane| workspace.shown(lane).len()).sum();
    let mut trailing = div().flex().flex_none().items_center().gap(px(10.0));
    let module = workspace.modules.iter().find(|m| Some(&m.id) == workspace.filter.module.as_ref());
    if let Some(module) = module {
        let chip = parts::pill("module-filter", module.name.clone(), fg, true, !workspace.blocked())
            .child(parts::icon("close", 12.0, fg.alpha(0.75)))
            .tooltip(|window, cx| Tooltip::new("Show every work item").build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.show_items(Filter::default(), cx)));
        trailing = trailing.child(chip);
    }
    for (list, icon, title, id) in [(false, "kanban", "Kanban", "mode-kanban"), (true, "list", "List", "mode-list")] {
        let pill = div()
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
            .bg(fg.alpha(if workspace.list == list { 0.22 } else { 0.1 }))
            .hover(move |style| style.bg(fg.alpha(0.16)))
            .child(parts::icon(icon, 14.0, fg.rgba()))
            .children(
                (!workspace.compact)
                    .then(|| div().id(SharedString::from(format!("{id}-text"))).child(title).test_support()),
            )
            .tooltip(move |window, cx| Tooltip::new(title).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.set_list(list, cx)));
        let pill = parts::focus_stop(pill, !workspace.blocked(), fg.alpha(0.6));
        trailing = trailing.child(pill.test_support());
    }
    let add = parts::primary("add-item", "Add work item", palette.accent, !workspace.blocked())
        .on_click(cx.listener(|this, _, window, cx| this.new_item(None, window, cx)))
        .test_support();
    let trailing = trailing
        .child(menus::filter_menu(workspace, palette, cx))
        .child(menus::display_menu(workspace, palette, cx))
        .child(add);
    count_bar(palette, "layers", "Work items", count, trailing)
}

/// Toolbar halaman daftar (`bar` di GTK): icon, judul tebal, jumlah, lalu tombol di kanan.
fn count_bar(
    palette: &Palette,
    icon: &str,
    title: &'static str,
    count: usize,
    trailing: impl IntoElement,
) -> AnyElement {
    let fg = palette.page_fg;
    head_row(palette)
        .py(px(8.0))
        .child(parts::icon(icon, 16.0, fg.rgba()))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(parts::badge(count, fg))
        .child(div().flex_1())
        .child(trailing)
        .into_any_element()
}

/// Isi halaman daftar yang bisa di-scroll, dengan id halaman untuk test.
fn list_body(workspace: &Workspace, id: &'static str, body: Div) -> AnyElement {
    let page = div().id(id).flex_1().min_h(px(0.0)).overflow_y_scroll().child(body);
    parts::reveal_in(page, workspace.scroll(id)).test_support().into_any_element()
}

/// Header plus isi, ditumpuk vertikal mengisi kartu halaman.
fn column(head: Div, body: impl IntoElement) -> AnyElement {
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(head).child(body).into_any_element()
}

/// Baris header: padding 12x18 dan garis bawah (`.ob-page-head`).
fn head_row(palette: &Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.0))
        .px(px(18.0))
        .py(px(12.0))
        .border_b_1()
        .border_color(palette.border)
}

/// Header halaman tanpa project (Home).
fn head_only(palette: &Palette, icon: &str, title: &'static str) -> Div {
    let fg = palette.page_fg;
    head_row(palette)
        .child(parts::icon(icon, 16.0, fg.rgba()))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(16.0)).child(title))
}

/// Tile project di header; klik membuka icon picker tepat di bawahnya.
fn header_tile(project: &Project, fg: Rgb, ring: (bool, Rgb), cx: &mut Context<Workspace>) -> impl IntoElement {
    let (pid, icon) = (project.id.clone(), project.icon.clone());
    parts::focus_stop(
        div()
            .id("header-tile")
            .flex()
            .flex_none()
            .rounded(px(6.0))
            .border_1()
            .border_color(transparent_black())
            // Border tidak boleh menggeser judul.
            .m(px(-1.0))
            .cursor_pointer()
            .hover(|s| s.bg(fg.alpha(0.08)))
            .tooltip(|window, cx| Tooltip::new("Change Icon…").build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                let pointer = window.mouse_position();
                let anchor = point(pointer.x - px(12.0), pointer.y + px(20.0));
                this.open_icon_picker(IconTarget::Project(pid.clone()), icon.clone(), anchor, window, cx);
            }))
            .child(parts::project_tile(project, 24.0, fg.rgba())),
        ring.0,
        ring.1,
    )
    .test_support()
}

/// Header project (tile, nama, chevron, icon tab, judul tab, menu project), toolbar, lalu isi.
#[allow(clippy::too_many_arguments)]
fn shell(
    workspace: &Workspace,
    palette: &Palette,
    project: &Project,
    icon: &str,
    title: &'static str,
    toolbar: Option<AnyElement>,
    body: impl IntoElement,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let fg = palette.page_fg;
    let dim = fg.alpha(0.6);
    let head = head_row(palette)
        .child(header_tile(project, fg, (!workspace.blocked(), palette.accent), cx))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(16.0)).truncate().child(project.name.clone()))
        .child(parts::icon("chevron", 14.0, dim))
        .child(parts::icon(icon, 16.0, fg.rgba()))
        .child(div().text_color(dim).child(title))
        .child(div().flex_1())
        .child(menu::dots_tip(
            "project-menu",
            "Project",
            !workspace.blocked(),
            cx.weak_entity(),
            sidebar::project_items(workspace, project),
        ));
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(head).children(toolbar).child(body).into_any_element()
}

/// Tanpa project: kalimat sambutan dan tombol New project di tengah.
fn welcome(palette: &Palette, stop: bool, cx: &mut Context<Workspace>) -> AnyElement {
    div()
        .id("page-welcome")
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(26.0)).child("No projects yet"))
        .child(
            div().text_color(palette.page_fg.alpha(0.6)).child("A project holds a board, its modules, and its labels."),
        )
        .child(
            parts::primary("welcome-new-project", "New project", palette.accent, stop)
                .on_click(cx.listener(|this, _, window, cx| this.open_project_form(None, window, cx)))
                .test_support(),
        )
        .test_support()
        .into_any_element()
}
