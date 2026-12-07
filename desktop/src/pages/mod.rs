//! Halaman di samping sidebar: header (project lalu tab), toolbar opsional, lalu isi sesuai
//! `view`. Port dari `build` dan `shell` di `linux/src/pages.rs`.

mod archived;
mod home;
mod labels;
mod list;
mod modules;
mod overview;

use gpui_kit::*;
use openboard_core::Project;

use crate::board;
use crate::menu;
use crate::parts;
use crate::sidebar;
use crate::state::View;
use crate::theme::Palette;
use crate::workspace::Workspace;

/// Isi halaman tanpa kartunya; kartu (latar, radius, margin) dipasang di `Workspace::render`.
pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let Some(project) = workspace.project() else {
        return if workspace.view == View::Home {
            column(head_only(palette, "home", "Home"), home::page(workspace, palette, cx))
        } else {
            welcome(palette)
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
            shell(workspace, palette, project, "layers", "Work items", None, body, cx)
        }
        View::Modules => {
            shell(workspace, palette, project, "cube", "Modules", None, modules::page(workspace, palette, cx), cx)
        }
        View::Labels => {
            shell(workspace, palette, project, "tag", "Labels", None, labels::page(workspace, palette, cx), cx)
        }
        View::Archived => {
            shell(workspace, palette, project, "archive", "Archived", None, archived::page(workspace, palette, cx), cx)
        }
    }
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
        .child(parts::project_tile(project, 24.0, fg.rgba()))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(16.0)).truncate().child(project.name.clone()))
        .child(parts::icon("chevron", 14.0, dim))
        .child(parts::icon(icon, 16.0, fg.rgba()))
        .child(div().text_color(dim).child(title))
        .child(div().flex_1())
        .child(menu::dots("project-menu", cx.weak_entity(), sidebar::project_items(workspace, project)));
    div().flex_1().min_h(px(0.0)).flex().flex_col().child(head).children(toolbar).child(body).into_any_element()
}

/// Tanpa project: kalimat sambutan di tengah. Tombol New project menyusul di F4.
fn welcome(palette: &Palette) -> AnyElement {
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
        .test_support()
        .into_any_element()
}
