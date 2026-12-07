//! Menu bersama: satu daftar item dipakai tombol `dots` dan klik kanan, jadi keduanya selalu
//! menawarkan aksi yang sama.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{ContextMenu, ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::*;

use crate::assets;
use crate::workspace::Workspace;

type Action = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// Satu baris menu: aksi biasa atau aksi merah (hapus).
#[derive(Clone)]
pub struct MenuItem {
    label: SharedString,
    danger: bool,
    run: Action,
}

impl MenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        MenuItem { label: label.into(), danger: false, run: Rc::new(run) }
    }

    pub fn danger(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        MenuItem { label: label.into(), danger: true, run: Rc::new(run) }
    }
}

/// Builder `PopupMenu` dari daftar item. Aksi berjalan di `Workspace` lewat `WeakEntity`, jadi
/// menu yang masih terbuka setelah window ditutup tidak menahan workspace.
pub fn builder(
    workspace: WeakEntity<Workspace>,
    items: Vec<MenuItem>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    let items = Rc::new(items);
    move |mut menu, _, _| {
        for MenuItem { label, danger, run } in items.iter() {
            let workspace = workspace.clone();
            let run = run.clone();
            let mut entry = PopupMenuItem::new(label.clone()).on_click(move |_, window, cx| {
                workspace.update(cx, |workspace, cx| run(workspace, window, cx)).ok();
            });
            if *danger {
                entry = entry.danger();
            }
            menu = menu.item(entry);
        }
        menu
    }
}

/// Tombol `dots` kecil tanpa latar yang membuka menu ke bawah.
pub fn dots(id: impl Into<ElementId>, workspace: WeakEntity<Workspace>, items: Vec<MenuItem>) -> impl IntoElement {
    dots_button(id).dropdown_menu_with_anchor(Anchor::TopRight, builder(workspace, items))
}

/// `dots` dengan tooltip.
pub fn dots_tip(
    id: impl Into<ElementId>,
    tip: &'static str,
    workspace: WeakEntity<Workspace>,
    items: Vec<MenuItem>,
) -> impl IntoElement {
    dots_button(id).tooltip(tip).dropdown_menu_with_anchor(Anchor::TopRight, builder(workspace, items))
}

fn dots_button(id: impl Into<ElementId>) -> Button {
    Button::new(id).icon(Icon::empty().path(assets::ui_path("dots"))).ghost().xsmall().compact()
}

/// Pasang menu klik kanan (dan Shift+F10) dengan daftar yang sama ke elemen ber-id.
#[track_caller]
pub fn context<E>(element: E, workspace: WeakEntity<Workspace>, items: Vec<MenuItem>) -> ContextMenu<E>
where
    E: InteractiveElement + ParentElement + Styled + 'static,
{
    element.context_menu(builder(workspace, items))
}
