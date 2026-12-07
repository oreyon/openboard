//! Halaman Labels: tombol New label di toolbar (warna bergiliran dari `TOKENS`), lalu satu
//! baris per label dengan jumlah work item. Port dari `labels` di `linux/src/pages.rs`.

use gpui_kit::*;
use openboard_core::TaskLabel;

use crate::menu::{self, MenuItem};
use crate::pages::{count_bar, list_body};
use crate::parts::{self, TOKENS};
use crate::theme::Palette;
use crate::workspace::Workspace;

/// Toolbar: icon, judul, jumlah label, tombol New label.
pub fn toolbar(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let add = parts::primary("new-label", "New label", palette.accent, !workspace.blocked())
        .on_click(cx.listener(|this, _, window, cx| {
            this.prompt(
                "New label",
                "",
                |ws, name, _, cx| {
                    let (pid, count) = (ws.pid.clone(), ws.labels.len());
                    ws.act(ws.store.create_label(pid, name, TOKENS[count % TOKENS.len()].into()), cx);
                },
                window,
                cx,
            )
        }))
        .test_support();
    count_bar(palette, "tag", "Labels", workspace.labels.len(), add)
}

pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let mut body = div().flex().flex_col().gap(px(14.0)).p(px(18.0));
    if workspace.labels.is_empty() {
        body = body.child(div().text_color(fg.alpha(0.6)).child("Labels mark work items across the board."));
    }
    for label in &workspace.labels {
        let count = workspace.tasks.iter().filter(|t| t.label_ids.contains(&label.id)).count();
        let row = div()
            .id(SharedString::from(format!("label-{}", label.id)))
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(18.0))
            .py(px(16.0))
            .rounded(px(12.0))
            .bg(palette.card.rgba())
            .child(div().size(px(10.0)).flex_none().rounded_full().bg(parts::color(&label.color, palette.dark).rgba()))
            .child(div().flex_1().min_w(px(0.0)).truncate().font_weight(FontWeight::SEMIBOLD).child(label.name.clone()))
            .child(div().flex_none().text_size(px(12.0)).text_color(fg.alpha(0.6)).child(format!("{count} work items")))
            .child(menu::dots_tip(
                SharedString::from(format!("label-menu-{}", label.id)),
                "Label",
                !workspace.blocked(),
                cx.weak_entity(),
                items(label),
            ));
        body = body.child(menu::context(row.test_support(), cx.weak_entity(), items(label)));
    }
    list_body(workspace, "page-labels", body)
}

/// Judul menu warna: token dengan huruf pertama kapital ("Indigo").
fn color_title(token: &str) -> String {
    let mut title = token.to_string();
    title[..1].make_ascii_uppercase();
    title
}

/// Menu label: Rename, warna selain warna sekarang, Delete.
fn items(label: &TaskLabel) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let current = label.clone();
    items.push(MenuItem::new("Rename…", move |_: &mut Workspace, window, cx| {
        let label = current.clone();
        // Dialog dibuka setelah menu menutup, supaya fokusnya tidak diambil balik oleh menu.
        cx.defer_in(window, move |ws, window, cx| {
            let (id, name) = (label.id.clone(), label.name.clone());
            ws.prompt(
                "Rename label",
                name,
                move |ws, name, _, cx| {
                    // Warna bisa diubah agent selama prompt terbuka: ambil label terbaru.
                    ws.reload();
                    let Some(label) = ws.labels.iter().find(|l| l.id == id).cloned() else { return };
                    ws.act(ws.store.update_label(TaskLabel { name, ..label }), cx);
                },
                window,
                cx,
            );
        });
    }));
    for token in TOKENS.iter().filter(|token| **token != label.color) {
        let label = label.clone();
        items.push(MenuItem::new(color_title(token), move |ws: &mut Workspace, _, cx| {
            ws.act(ws.store.update_label(TaskLabel { color: token.to_string(), ..label.clone() }), cx);
        }));
    }
    let (id, name) = (label.id.clone(), label.name.clone());
    items.push(MenuItem::danger("Delete…", move |_: &mut Workspace, window, cx| {
        let (id, name) = (id.clone(), name.clone());
        cx.defer_in(window, move |ws, window, cx| {
            let id = id.clone();
            ws.confirm(
                format!("Delete the label “{name}”?"),
                "Work items lose it.",
                "Delete",
                move |ws, _, cx| {
                    ws.act(ws.store.delete_label(id.clone()), cx);
                },
                window,
                cx,
            );
        });
    }));
    items
}
