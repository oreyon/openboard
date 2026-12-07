//! Halaman Archived: work item yang diarsipkan (`Workspace::archived`), masing-masing dengan
//! Restore dan Delete. Port dari `archived` di `linux/src/pages.rs`.

use gpui_kit::*;

use crate::board::task_id;
use crate::pages::list_body;
use crate::parts;
use crate::theme::Palette;
use crate::workspace::Workspace;

pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let mut body = div().flex().flex_col().p(px(18.0));
    if workspace.archived.is_empty() {
        body = body.child(div().text_color(fg.alpha(0.6)).child("No archived work items."));
    }
    for task in &workspace.archived {
        let id = task.id.clone();
        let restore =
            parts::pill(SharedString::from(format!("restore-{}", task.id)), "Restore", fg, false, !workspace.blocked())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.act(this.store.restore_task(id.clone()), cx);
                }))
                .test_support();
        let (id, title) = (task.id.clone(), task.title.clone());
        let delete =
            parts::pill(SharedString::from(format!("delete-{}", task.id)), "Delete…", fg, false, !workspace.blocked())
                .on_click(cx.listener(move |this, _, window, cx| {
                    let id = id.clone();
                    this.confirm(
                        format!("Delete “{title}”?"),
                        "This can't be undone.",
                        "Delete",
                        move |ws, _, cx| {
                            ws.act(ws.store.delete_task(id.clone()), cx);
                        },
                        window,
                        cx,
                    );
                }))
                .test_support();
        let row = div()
            .id(SharedString::from(format!("archived-{}", task.id)))
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(4.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(palette.border)
            .hover(move |style| style.bg(fg.alpha(0.06)))
            .child(parts::kind_icon(task.kind, 16.0, palette.dark))
            .child(div().flex_none().text_color(fg.alpha(0.6)).child(task_id(&key, task)))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(task.title.clone()))
            .child(restore)
            .child(delete);
        body = body.child(row.test_support());
    }
    list_body(workspace, "page-archived", body)
}
