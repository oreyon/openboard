//! Sidebar: satu project sekaligus, tab-nya, Pinned, Modules, Labels, lalu dot project di bawah.
//! Port dari `linux/src/sidebar.rs`.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::{PinKind, Project};

use crate::assets;
use crate::menu::{self, MenuItem};
use crate::parts;
use crate::pickers::IconTarget;
use crate::state::{Filter, View};
use crate::theme::{Palette, Rgb};
use crate::theme_editor::ThemeTarget;
use crate::workspace::Workspace;

/// Tab project di sidebar, urut seperti app GTK.
/// Lebar sidebar (`.ob-sidebar` di app GTK).
const SIDEBAR_WIDTH: f32 = 240.0;

const TABS: [(View, &str, &str); 5] = [
    (View::Home, "home", "Home"),
    (View::Overview, "grid", "Overview"),
    (View::Items, "layers", "Work items"),
    (View::Modules, "cube", "Modules"),
    (View::Labels, "tag", "Labels"),
];

/// Satu baris sidebar: padding 6x10, radius 8, hover 0.08, terpilih 0.16 (`.ob-row`). Pemanggil
/// memasang `test_support` paling akhir, karena di test tipenya berubah jadi `Observed`.
fn row(
    id: SharedString,
    leading: AnyElement,
    text: String,
    trailing: Option<String>,
    fg: Rgb,
    selected: bool,
    ring: (bool, Rgb),
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(9.0))
        .py(px(5.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(fg.alpha(0.0))
        .cursor_pointer()
        .child(leading)
        .child(div().flex_1().min_w(px(0.0)).truncate().child(text))
        .children(trailing.map(|t| div().flex_none().text_size(px(11.0)).text_color(fg.alpha(0.6)).child(t)));
    let row = parts::focus_stop(row, ring.0, ring.1);
    if selected { row.bg(fg.alpha(0.16)) } else { row.hover(move |style| style.bg(fg.alpha(0.08))) }
}

fn section(title: &'static str, fg: Rgb) -> Div {
    div()
        .px(px(10.0))
        .pt(px(12.0))
        .pb(px(4.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg.alpha(0.6))
        .child(title)
}

pub fn sidebar(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.sidebar_fg;
    let weak = cx.weak_entity();
    let ring = (!workspace.blocked(), palette.accent);
    let mut list = div().id("sidebar-lists").flex_1().min_h(px(0.0)).overflow_y_scroll().flex().flex_col().gap(px(1.0));

    // Baris module atau label di bawah terpilih bila filter persis baris itu; tab jadi tidak terpilih.
    let shortcut = workspace.modules.iter().any(|m| workspace.filter == Filter::module(&m.id))
        || workspace.labels.iter().any(|l| workspace.filter == Filter::label(&l.id));
    for (view, icon, title) in TABS {
        if view != View::Home && workspace.pid.is_empty() {
            continue;
        }
        let selected = workspace.view == view && !shortcut;
        let tab = row(
            format!("nav-{}", view.slug()).into(),
            parts::icon(icon, 16.0, fg.rgba()).into_any_element(),
            title.to_string(),
            None,
            fg,
            selected,
            ring,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.go(view, cx)));
        list = list.child(if view == View::Home { tab.mb(px(10.0)) } else { tab }.test_support());
    }

    if !workspace.pins.is_empty() {
        list = list.child(section("Pinned", fg));
    }
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let last = workspace.pins.len().saturating_sub(1);
    for (at, pin) in workspace.pins.iter().enumerate() {
        let id: SharedString = format!("pin-{}", pin.id).into();
        let pin_row = match pin.kind {
            PinKind::Task => {
                let Some(task) = workspace.tasks.iter().find(|t| t.id == pin.item_id) else { continue };
                let selected = workspace.selected.as_ref() == Some(&task.id);
                let task_id = task.id.clone();
                row(
                    id,
                    parts::kind_icon(task.kind, 16.0, palette.side_dark).into_any_element(),
                    task.title.clone(),
                    Some(format!("{key}-{}", task.number)),
                    fg,
                    selected,
                    ring,
                )
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    this.view = View::Items;
                    this.select(Some(task_id.clone()), cx);
                    // Dari keyboard fokus tetap di baris, supaya Tab tidak mulai dari awal.
                    if !matches!(event, ClickEvent::Keyboard(_)) {
                        window.focus(&this.focus, cx);
                    }
                }))
            }
            PinKind::Module => {
                let Some(module) = workspace.modules.iter().find(|m| m.id == pin.item_id) else { continue };
                let module_id = module.id.clone();
                row(
                    id,
                    parts::icon("cube", 16.0, fg.rgba()).into_any_element(),
                    module.name.clone(),
                    None,
                    fg,
                    false,
                    ring,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.show_items(Filter::module(&module_id), cx)))
            }
            // Cycle sudah dibuang dari app; core masih menyimpannya.
            PinKind::Cycle => continue,
        };
        let mut items = Vec::new();
        for (title, to) in [("Move up", at.wrapping_sub(1)), ("Move down", at + 1)] {
            if to <= last {
                let pin_id = pin.id.clone();
                items.push(MenuItem::new(title, move |ws: &mut Workspace, _, cx| {
                    ws.act(ws.store.move_pin(pin_id.clone(), to as u32), cx);
                }));
            }
        }
        let (kind, item_id) = (pin.kind, pin.item_id.clone());
        items.push(MenuItem::new("Unpin", move |ws: &mut Workspace, _, cx| ws.toggle_pin(kind, &item_id, true, cx)));
        list = list.child(menu::context(pin_row.test_support(), weak.clone(), items));
    }

    if !workspace.modules.is_empty() {
        list = list.child(section("Modules", fg));
    }
    for module in &workspace.modules {
        let selected = workspace.filter == Filter::module(&module.id);
        let module_id = module.id.clone();
        let module_row = row(
            format!("side-module-{}", module.id).into(),
            parts::icon("cube", 16.0, fg.rgba()).into_any_element(),
            module.name.clone(),
            None,
            fg,
            selected,
            ring,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.show_items(Filter::module(&module_id), cx)));
        let pinned = workspace.pins.iter().any(|p| p.kind == PinKind::Module && p.item_id == module.id);
        let module_id = module.id.clone();
        let pin = MenuItem::new(if pinned { "Unpin" } else { "Pin" }, move |ws: &mut Workspace, _, cx| {
            ws.toggle_pin(PinKind::Module, &module_id, pinned, cx)
        });
        list = list.child(menu::context(module_row.test_support(), weak.clone(), vec![pin]));
    }

    if !workspace.labels.is_empty() {
        list = list.child(section("Labels", fg));
    }
    for label in &workspace.labels {
        let selected = workspace.filter == Filter::label(&label.id);
        let dot = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.0))
            .child(div().size(px(9.0)).rounded_full().bg(parts::color(&label.color, palette.side_dark).rgba()));
        let label_id = label.id.clone();
        let label_row = row(
            format!("side-label-{}", label.id).into(),
            dot.into_any_element(),
            label.name.clone(),
            None,
            fg,
            selected,
            ring,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.show_items(Filter::label(&label_id), cx)));
        list = list.child(label_row.test_support());
    }

    div()
        // Swipe dua jari ke samping: project sebelah (`Workspace::swipe_sidebar`).
        .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.swipe_sidebar(event, cx)))
        .flex()
        .flex_col()
        .w(px(SIDEBAR_WIDTH))
        .flex_none()
        .h_full()
        .pl(px(10.0))
        .pr(px(10.0))
        .pt(px(4.0))
        .pb(px(8.0))
        .text_color(fg.rgba())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(8.0))
                .font_weight(FontWeight::BOLD)
                .text_size(px(14.0))
                .child(
                    div()
                        .id("app-logo")
                        .flex_none()
                        .size(px(20.0))
                        .child(img(assets::app_icon_path(&workspace.settings.icon)).size(px(20.0)))
                        .test_support(),
                )
                .child("OpenBoard"),
        )
        .child(
            row(
                "side-new-item".into(),
                parts::icon("compose", 16.0, fg.rgba()).into_any_element(),
                "New work item".to_string(),
                Some("Ctrl N".to_string()),
                fg,
                false,
                ring,
            )
            .mt(px(10.0))
            .on_click(cx.listener(|this, _, window, cx| this.new_item(None, window, cx)))
            .test_support(),
        )
        .child(
            row(
                "side-search".into(),
                parts::icon("search", 16.0, fg.rgba()).into_any_element(),
                "Search".to_string(),
                Some("Ctrl K".to_string()),
                fg,
                false,
                ring,
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_palette(window, cx)))
            .test_support(),
        )
        .child(parts::reveal_in(list, workspace.scroll("sidebar-lists")).mt(px(10.0)))
        .child(project_dots(workspace, palette, cx))
}

/// Menu satu project untuk dot di bawah dan tombol `dots` di header halaman.
pub fn project_items(workspace: &Workspace, project: &Project) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let (pid, icon) = (project.id.clone(), project.icon.clone());
    items.push(MenuItem::new("Change Icon…", move |ws: &mut Workspace, window, cx| {
        // Di kanan sidebar, setinggi pointer saat item dipilih; tanpa sidebar di tepi kiri.
        let x = if ws.sidebar_shown(window) { px(SIDEBAR_WIDTH + 8.0) } else { px(8.0) };
        let anchor = point(x, window.mouse_position().y);
        ws.open_icon_picker(IconTarget::Project(pid.clone()), icon.clone(), anchor, window, cx);
    }));
    let target = project.clone();
    items.push(MenuItem::new("Edit Theme…", move |ws: &mut Workspace, window, cx| {
        let x = if ws.sidebar_shown(window) { px(SIDEBAR_WIDTH + 8.0) } else { px(8.0) };
        let anchor = point(x, window.mouse_position().y);
        let project = ws.projects.iter().find(|p| p.id == target.id).cloned().unwrap_or_else(|| target.clone());
        ws.open_theme_editor(ThemeTarget::Project(project.id.clone()), project, anchor, window, cx);
    }));
    let target = project.clone();
    items.push(MenuItem::new("Project Settings…", move |ws: &mut Workspace, window, cx| {
        let project = ws.projects.iter().find(|p| p.id == target.id).cloned().unwrap_or_else(|| target.clone());
        ws.open_project_form(Some(project), window, cx);
    }));
    let at = workspace.projects.iter().position(|p| p.id == project.id).unwrap_or(0);
    let count = workspace.projects.len();
    for (title, to) in [("Move left", at.wrapping_sub(1)), ("Move right", at + 1)] {
        if to < count {
            let pid = project.id.clone();
            items.push(MenuItem::new(title, move |ws: &mut Workspace, _, cx| {
                ws.act(ws.store.move_project(pid.clone(), to as u32), cx);
            }));
        }
    }
    let pid = project.id.clone();
    items.push(MenuItem::new("Archived work items", move |ws: &mut Workspace, _, cx| {
        ws.open_project(pid.clone(), cx);
        ws.go(View::Archived, cx);
    }));
    let target = project.clone();
    items.push(MenuItem::new("Export project…", move |ws: &mut Workspace, window, cx| {
        let project = ws.projects.iter().find(|p| p.id == target.id).cloned().unwrap_or_else(|| target.clone());
        ws.export(Some(project), window, cx);
    }));
    let pid = project.id.clone();
    items.push(MenuItem::new("Archive project", move |ws: &mut Workspace, _, cx| {
        ws.act(ws.store.set_project_archived(pid.clone(), true), cx);
    }));
    let (pid, name) = (project.id.clone(), project.name.clone());
    items.push(MenuItem::new("Delete project…", move |ws: &mut Workspace, window, cx| {
        let pid = pid.clone();
        ws.confirm(
            format!("Delete “{name}”?"),
            "The project and all of its work items are deleted. This can't be undone.",
            "Delete",
            move |ws, _, cx| {
                ws.act(ws.store.delete_project(pid.clone()), cx);
            },
            window,
            cx,
        );
    }));
    items
}

/// Dot project di bawah sidebar; yang terpilih menampilkan icon-nya, seperti Arc.
fn project_dots(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.sidebar_fg;
    let weak = cx.weak_entity();
    let dots = workspace.projects.iter().enumerate().map(|(index, project)| {
        let current = project.id == workspace.pid;
        let inner: AnyElement = if !current {
            let tint = if project.color.is_empty() { fg } else { Rgb::token(&project.color, palette.side_dark) };
            div().size(px(8.0)).rounded_full().bg(tint.alpha(0.7)).into_any_element()
        } else {
            parts::project_tile(project, 16.0, fg.rgba())
        };
        let id = project.id.clone();
        let tip: SharedString = if index < 9 {
            format!("{} (Alt {})", project.name, index + 1).into()
        } else {
            project.name.clone().into()
        };
        let dot = div()
            .id(SharedString::from(format!("project-{}", project.id)))
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.0))
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(|style| style.bg(fg.alpha(0.08)))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open_project(id.clone(), cx)))
            .child(inner);
        let dot = if current { dot.bg(fg.alpha(0.12)) } else { dot };
        let dot = parts::focus_stop(dot, !workspace.blocked(), palette.accent);
        menu::context(dot.test_support(), weak.clone(), project_items(workspace, project))
    });
    let add = parts::icon_button("new-project", "plus", fg, !workspace.blocked())
        .tooltip(|window, cx| Tooltip::new("New project (Ctrl Shift N)").build(window, cx))
        .on_click(cx.listener(|this, _, window, cx| this.open_project_form(None, window, cx)))
        .test_support();
    // Selebar tombol plus, jadi dot tetap di tengah.
    let gear = parts::icon_button("settings", "gear", fg, !workspace.blocked())
        .tooltip(|window, cx| Tooltip::new("Settings (Ctrl ,)").build(window, cx))
        .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)))
        .test_support();
    div()
        .flex()
        .flex_none()
        .items_center()
        .pt_2()
        .child(gear)
        .child(div().flex_1().min_w(px(0.0)).flex().flex_wrap().justify_center().gap_1().children(dots))
        .child(add)
}
