//! Menu Filters dan Display di toolbar Work items, port dari `filter_menu` dan `display_menu` di
//! `linux/src/pages.rs`. Beda dengan GTK: tiap centang berlaku langsung, tidak menunggu popover
//! tertutup. Isi popover dibangun dari salinan state di render ini; open state disimpan
//! `Popover` per id, jadi popover tetap terbuka saat board digambar ulang.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::*;
use openboard_core::{Module, TaskLabel};

use crate::assets;
use crate::parts;
use crate::settings::Settings;
use crate::state::Filter;
use crate::theme::{Palette, Rgb};
use crate::workspace::Workspace;

/// Hari untuk "Done lanes show": 7, 30, atau 0 (semua).
const DAYS: [(i64, &str, &str); 3] =
    [(7, "7", "Last 7 days"), (30, "30", "Last 30 days"), (0, "all", "All work items")];

/// Nama checkbox "Show on cards", urut sama dengan `Settings::show`.
const SHOW: [(&str, &str); 5] =
    [("id", "ID"), ("priority", "Priority"), ("due", "Due date"), ("labels", "Labels"), ("module", "Module")];

/// Nama pendek type dan priority untuk id elemen.
fn slug(title: &str) -> String {
    title.to_lowercase().replace(' ', "-")
}

/// Popover memindahkan fokus ke handle miliknya, yang tidak dirender lagi setelah popover
/// menutup. Tanpa ini Escape berikutnya tidak sampai ke root, jadi panel tidak bisa ditutup.
fn refocus(workspace: &Workspace) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let focus = workspace.focus.clone();
    move |open, window, cx| {
        if !*open {
            window.focus(&focus, cx);
        }
    }
}

/// Tombol icon pembuka popover; icon berwarna accent saat `on`.
fn trigger(id: &'static str, icon: &str, color: Rgba, tip: &'static str, stop: bool) -> Button {
    Button::new(id)
        .tab_stop(stop)
        .icon(Icon::empty().path(assets::ui_path(icon)).text_color(color))
        .ghost()
        .small()
        .tooltip(tip)
}

/// Kotak isi popover: lebar tetap, scroll vertikal bila tinggi (label banyak).
fn body(id: &'static str) -> Stateful<Div> {
    div().id(id).w(px(220.0)).max_h(px(420.0)).overflow_y_scroll().flex().flex_col().gap(px(2.0))
}

fn section(title: &'static str, fg: Rgb) -> Div {
    div()
        .pt(px(8.0))
        .pb(px(2.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg.alpha(0.6))
        .child(title)
}

/// Checkbox yang menjalankan `run` di workspace dengan nilai barunya.
fn check(
    id: String,
    title: impl Into<SharedString>,
    on: bool,
    workspace: &WeakEntity<Workspace>,
    run: impl Fn(&mut Workspace, bool, &mut Context<Workspace>) + 'static,
) -> Checkbox {
    let workspace = workspace.clone();
    let label: SharedString = title.into();
    Checkbox::new(SharedString::from(id)).label(label).checked(on).on_click(move |checked, _, cx| {
        let checked = *checked;
        workspace.update(cx, |ws, cx| run(ws, checked, cx)).ok();
    })
}

/// Pilihan satu-dari-banyak sebagai deret pill.
fn choice(
    id: String,
    title: impl Into<SharedString>,
    on: bool,
    fg: Rgb,
    workspace: &WeakEntity<Workspace>,
    run: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static,
) -> AnyElement {
    let workspace = workspace.clone();
    parts::pill(SharedString::from(id), title, fg, on, true)
        .on_click(move |_, _, cx| {
            workspace.update(cx, |ws, cx| run(ws, cx)).ok();
        })
        .test_support()
        .into_any_element()
}

fn toggle<T: PartialEq + Clone>(list: &mut Vec<T>, item: &T, on: bool) {
    list.retain(|x| x != item);
    if on {
        list.push(item.clone());
    }
}

/// Filters: type, priority, labels, satu module, dan Clear filters.
pub fn filter_menu(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let filter = Rc::new(workspace.filter.clone());
    let labels: Rc<Vec<TaskLabel>> = Rc::new(workspace.labels.clone());
    let modules: Rc<Vec<Module>> = Rc::new(workspace.modules.clone());
    let weak = cx.weak_entity();
    let color = if filter.active() { palette.accent.rgba() } else { fg.alpha(0.75) };
    Popover::new("filter-menu")
        .anchor(Anchor::TopRight)
        .on_open_change(refocus(workspace))
        .trigger(trigger("filter-button", "filter", color, "Filters", !workspace.blocked()))
        .content(move |_, _, _| {
            let ws = &weak;
            let mut list = body("filter-list").child(section("Type", fg));
            for kind in parts::KINDS {
                let on = filter.kinds.contains(&kind);
                let id = format!("filter-kind-{}", slug(parts::kind_title(kind)));
                list = list.child(check(id, parts::kind_title(kind), on, ws, move |ws, on, cx| {
                    let mut filter = ws.filter.clone();
                    toggle(&mut filter.kinds, &kind, on);
                    ws.set_filter(filter, cx);
                }));
            }
            list = list.child(section("Priority", fg));
            for priority in parts::PRIOS {
                let on = filter.priorities.contains(&priority);
                let id = format!("filter-priority-{}", slug(parts::prio_title(priority)));
                list = list.child(check(id, parts::prio_title(priority), on, ws, move |ws, on, cx| {
                    let mut filter = ws.filter.clone();
                    toggle(&mut filter.priorities, &priority, on);
                    ws.set_filter(filter, cx);
                }));
            }
            if !labels.is_empty() {
                list = list.child(section("Labels", fg));
            }
            for label in labels.iter() {
                let on = filter.labels.contains(&label.id);
                let label_id = label.id.clone();
                list = list.child(check(
                    format!("filter-label-{}", label.id),
                    label.name.clone(),
                    on,
                    ws,
                    move |ws, on, cx| {
                        let mut filter = ws.filter.clone();
                        toggle(&mut filter.labels, &label_id, on);
                        ws.set_filter(filter, cx);
                    },
                ));
            }
            list = list.child(section("Module", fg));
            let mut row = div().flex().flex_wrap().gap(px(4.0));
            row = row.child(choice("filter-module-any".into(), "Any", filter.module.is_none(), fg, ws, |ws, cx| {
                let filter = Filter { module: None, ..ws.filter.clone() };
                ws.set_filter(filter, cx);
            }));
            for module in modules.iter() {
                let on = filter.module.as_ref() == Some(&module.id);
                let id = module.id.clone();
                row = row.child(choice(
                    format!("filter-module-{}", module.id),
                    module.name.clone(),
                    on,
                    fg,
                    ws,
                    move |ws, cx| {
                        let filter = Filter { module: Some(id.clone()), ..ws.filter.clone() };
                        ws.set_filter(filter, cx);
                    },
                ));
            }
            // Clear filters di luar area scroll, jadi selalu terlihat walau label banyak.
            div().flex().flex_col().child(list.child(row).test_support()).child(div().pt(px(8.0)).flex().child(choice(
                "filter-clear".into(),
                "Clear filters",
                false,
                fg,
                ws,
                |ws, cx| ws.set_filter(Filter::default(), cx),
            )))
        })
        .into_any_element()
}

/// Display: isi card, kolom Backlog, gaya card, density, dan rentang lane Done.
pub fn display_menu(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let settings = Rc::new(workspace.settings.clone());
    let weak = cx.weak_entity();
    Popover::new("display-menu")
        .anchor(Anchor::TopRight)
        .on_open_change(refocus(workspace))
        .trigger(trigger("display-button", "sliders", fg.alpha(0.75), "Display options", !workspace.blocked()))
        .content(move |_, _, _| {
            let ws = &weak;
            let s: &Settings = &settings;
            let mut list = body("display-list").child(section("Show on cards", fg));
            for (i, (name, title)) in SHOW.iter().enumerate() {
                list = list.child(check(format!("display-{name}"), *title, s.show[i], ws, move |ws, on, cx| {
                    ws.set_display(|s| s.show[i] = on, cx)
                }));
            }
            list = list.child(div().pt(px(8.0)).child(check(
                "display-backlog".into(),
                "Backlog column",
                s.backlog,
                ws,
                |ws, on, cx| ws.set_display(|s| s.backlog = on, cx),
            )));
            let pills = |items: Vec<AnyElement>| div().flex().flex_wrap().gap(px(4.0)).children(items);
            list = list.child(section("Cards", fg)).child(pills(vec![
                choice("display-glass".into(), "Liquid Glass", !s.solid, fg, ws, |ws, cx| {
                    ws.set_display(|s| s.solid = false, cx)
                }),
                choice("display-solid".into(), "Solid", s.solid, fg, ws, |ws, cx| {
                    ws.set_display(|s| s.solid = true, cx)
                }),
            ]));
            list = list.child(section("Density", fg)).child(pills(vec![
                choice("display-comfortable".into(), "Comfortable", !s.dense, fg, ws, |ws, cx| {
                    ws.set_display(|s| s.dense = false, cx)
                }),
                choice("display-compact".into(), "Compact", s.dense, fg, ws, |ws, cx| {
                    ws.set_display(|s| s.dense = true, cx)
                }),
            ]));
            // Nilai yang tidak dikenal tampil sebagai 30 hari, sama dengan GTK.
            let done = if DAYS.iter().any(|(d, _, _)| *d == s.done) { s.done } else { 30 };
            let days = DAYS
                .iter()
                .map(|(d, name, title)| {
                    let d = *d;
                    choice(format!("display-done-{name}"), *title, d == done, fg, ws, move |ws, cx| {
                        ws.set_display(|s| s.done = d, cx)
                    })
                })
                .collect();
            list.child(section("Done lanes show", fg)).child(pills(days)).test_support()
        })
        .into_any_element()
}
