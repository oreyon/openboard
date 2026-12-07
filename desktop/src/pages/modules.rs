//! Halaman Modules: tombol New module di toolbar, lalu satu kartu per module berisi jumlah
//! open dan progress. Port dari `modules` di `linux/src/pages.rs`.

use gpui_kit::*;
use openboard_core::{Module, PinKind, TaskStatus};

use crate::menu::{self, MenuItem};
use crate::pages::{count_bar, list_body};
use crate::parts;
use crate::state::Filter;
use crate::theme::Palette;
use crate::workspace::Workspace;

/// Toolbar: icon, judul, jumlah module, tombol New module.
pub fn toolbar(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let add = parts::primary("new-module", "New module", palette.accent, !workspace.blocked())
        .on_click(cx.listener(|this, _, window, cx| {
            this.prompt(
                "New module",
                "",
                |ws, name, _, cx| {
                    let pid = ws.pid.clone();
                    ws.act(ws.store.create_module(pid, name, String::new()), cx);
                },
                window,
                cx,
            )
        }))
        .test_support();
    count_bar(palette, "cube", "Modules", workspace.modules.len(), add)
}

pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let mut body = div().flex().flex_col().gap(px(14.0)).p(px(18.0));
    if workspace.modules.is_empty() {
        body = body
            .child(div().text_color(fg.alpha(0.6)).child("A module groups work items into a larger piece of work."));
    }
    for module in &workspace.modules {
        let tasks: Vec<_> = workspace.tasks.iter().filter(|t| t.module_id.as_ref() == Some(&module.id)).collect();
        let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(parts::icon("cube", 16.0, fg.rgba()))
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(module.name.clone()))
            .child(div().flex_1().min_w(px(0.0)).truncate().text_color(fg.alpha(0.6)).child(module.description.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(fg.alpha(0.6))
                    .child(format!("{} open", tasks.len() - done)),
            )
            .child(menu::dots_tip(
                SharedString::from(format!("module-menu-{}", module.id)),
                "Module",
                !workspace.blocked(),
                cx.weak_entity(),
                items(workspace, module),
            ));
        let card = div()
            .id(SharedString::from(format!("module-{}", module.id)))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(18.0))
            .py(px(16.0))
            .rounded(px(12.0))
            .bg(palette.card.rgba())
            .child(head)
            .child(div().flex().child(parts::progress(done, tasks.len(), fg, palette.accent)));
        body = body.child(menu::context(card.test_support(), cx.weak_entity(), items(workspace, module)));
    }
    list_body(workspace, "page-modules", body)
}

/// Menu module: Show work items, Pin/Unpin, Rename, Description, Delete.
fn items(workspace: &Workspace, module: &Module) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let id = module.id.clone();
    items.push(MenuItem::new("Show work items", move |ws: &mut Workspace, _, cx| {
        ws.show_items(Filter::module(&id), cx)
    }));
    let pinned = workspace.pins.iter().any(|p| p.kind == PinKind::Module && p.item_id == module.id);
    let id = module.id.clone();
    items.push(MenuItem::new(if pinned { "Unpin" } else { "Pin to sidebar" }, move |ws: &mut Workspace, _, cx| {
        ws.toggle_pin(PinKind::Module, &id, pinned, cx)
    }));
    for (title, describe) in [("Rename…", false), ("Description…", true)] {
        let module = module.clone();
        items.push(MenuItem::new(title, move |_: &mut Workspace, window, cx| {
            let module = module.clone();
            // Dialog dibuka setelah menu menutup, supaya fokusnya tidak diambil balik oleh menu.
            cx.defer_in(window, move |ws, window, cx| {
                let current = if describe { module.description.clone() } else { module.name.clone() };
                let id = module.id.clone();
                ws.prompt(
                    title.trim_end_matches('…'),
                    current,
                    move |ws, text, _, cx| {
                        // Agent bisa mengubah module selama prompt terbuka: hanya satu field
                        // yang ditimpa, di atas isi terbaru.
                        ws.reload();
                        let Some(mut edited) = ws.modules.iter().find(|m| m.id == id).cloned() else { return };
                        if describe {
                            edited.description = text;
                        } else {
                            edited.name = text;
                        }
                        ws.act(ws.store.update_module(edited), cx);
                    },
                    window,
                    cx,
                );
            });
        }));
    }
    let (id, name) = (module.id.clone(), module.name.clone());
    items.push(MenuItem::danger("Delete…", move |_: &mut Workspace, window, cx| {
        let (id, name) = (id.clone(), name.clone());
        cx.defer_in(window, move |ws, window, cx| {
            let id = id.clone();
            ws.confirm(
                format!("Delete the module “{name}”?"),
                "Its work items stay.",
                "Delete",
                move |ws, _, cx| {
                    ws.act(ws.store.delete_module(id.clone()), cx);
                },
                window,
                cx,
            );
        });
    }));
    items
}
