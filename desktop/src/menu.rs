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

/// Satu baris menu: aksi biasa, aksi merah (hapus), atau garis pemisah.
#[derive(Clone)]
#[allow(dead_code)]
pub enum MenuItem {
    Action { label: SharedString, danger: bool, run: Action },
    Separator,
}

#[allow(dead_code)]
impl MenuItem {
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        MenuItem::Action { label: label.into(), danger: false, run: Rc::new(run) }
    }

    pub fn danger(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        MenuItem::Action { label: label.into(), danger: true, run: Rc::new(run) }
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
        for item in items.iter() {
            menu = match item {
                MenuItem::Separator => menu.item(PopupMenuItem::separator()),
                MenuItem::Action { label, danger, run } => {
                    let workspace = workspace.clone();
                    let run = run.clone();
                    let mut entry = PopupMenuItem::new(label.clone()).on_click(move |_, window, cx| {
                        workspace.update(cx, |workspace, cx| run(workspace, window, cx)).ok();
                    });
                    if *danger {
                        entry = entry.danger();
                    }
                    menu.item(entry)
                }
            };
        }
        menu
    }
}

/// Tombol `dots` kecil tanpa latar yang membuka menu ke bawah.
#[allow(dead_code)]
pub fn dots(id: impl Into<ElementId>, workspace: WeakEntity<Workspace>, items: Vec<MenuItem>) -> impl IntoElement {
    Button::new(id)
        .icon(Icon::empty().path(assets::ui_path("dots")))
        .ghost()
        .xsmall()
        .compact()
        .dropdown_menu_with_anchor(Anchor::TopRight, builder(workspace, items))
}

/// Pasang menu klik kanan (dan Shift+F10) dengan daftar yang sama ke elemen ber-id.
#[track_caller]
#[allow(dead_code)]
pub fn context<E>(element: E, workspace: WeakEntity<Workspace>, items: Vec<MenuItem>) -> ContextMenu<E>
where
    E: InteractiveElement + ParentElement + Styled + 'static,
{
    element.context_menu(builder(workspace, items))
}
