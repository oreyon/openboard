//! Lapis picker: popover yang menempel di satu titik window, di atas dialog dan di bawah error.
//! Sekarang icon picker project (Emoji atau Icon, plus trash), seperti `icon_picker` di
//! `linux/src/pickers.rs`; editor tema memakai lapis yang sama.

use std::rc::Rc;

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{FocusTrapElement as _, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use openboard_core::Project;

use crate::assets;
use crate::dialogs::Dialog;
use crate::emoji::{self, CATEGORIES};
use crate::parts;
use crate::phosphor;
use crate::theme::Palette;
use crate::theme_editor::{self, ThemeEditor};
use crate::workspace::Workspace;

actions!(picker, [ClosePicker]);

const CONTEXT: &str = "OpenBoardPicker";
const WIDTH: f32 = 280.0;
const HEIGHT: f32 = 330.0;
const PADDING: f32 = 6.0;
const GAP: f32 = 8.0;
const COLUMNS: usize = 8;
const CELL: f32 = 32.0;
const BAR: f32 = 28.0;
/// Jarak minimal kotak picker dari tepi window.
const MARGIN: f32 = 8.0;

/// Escape menutup picker saja, tidak ikut menutup panel task atau dialog di bawahnya.
pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", ClosePicker, Some(CONTEXT))]);
}

pub enum Picker {
    Icon(IconPicker),
    Theme(Entity<ThemeEditor>),
}

impl Picker {
    /// Handle yang memegang fokus selama picker terbuka.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Picker::Icon(picker) if picker.emoji_tab => picker.search.read(cx).focus_handle(cx),
            Picker::Icon(picker) => picker.focus.clone(),
            Picker::Theme(editor) => editor.read(cx).focus.clone(),
        }
    }
}

/// Yang diberi icon: project tersimpan (tiap pilihan langsung disimpan) atau draft form project.
#[derive(Clone, PartialEq)]
pub enum IconTarget {
    Project(String),
    Draft,
}

pub struct IconPicker {
    pub target: IconTarget,
    /// Emoji, nama SF Symbol, atau kosong.
    pub current: String,
    pub emoji_tab: bool,
    pub search: Entity<InputState>,
    /// Emoji yang cocok dengan search; semua bila search kosong.
    pub found: Rc<Vec<&'static str>>,
    pub scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
    /// Titik kiri atas yang diminta; digeser saat render supaya kotak tetap di dalam window.
    pub anchor: Point<Pixels>,
    _subscription: Subscription,
}

fn all_emoji() -> Rc<Vec<&'static str>> {
    Rc::new(emoji::catalog().iter().map(|e| e.text).collect())
}

impl Workspace {
    /// Buka icon picker di `anchor`, mengganti picker yang terbuka. Tab awal Emoji bila icon
    /// sekarang emoji, selain itu Icon.
    pub fn open_icon_picker(
        &mut self,
        target: IconTarget,
        current: String,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription = cx.subscribe_in(&search, window, |this, state, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event
                && let Some(Picker::Icon(picker)) = &mut this.picker
            {
                let query = state.read(cx).value();
                picker.found = Rc::new(emoji::search(&query).into_iter().map(|e| e.text).collect());
                if !query.trim().is_empty() {
                    picker.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
                cx.notify();
            }
        });
        let picker = IconPicker {
            target,
            emoji_tab: assets::is_emoji(&current),
            current,
            search,
            found: all_emoji(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            anchor,
            _subscription: subscription,
        };
        self.picker = Some(Picker::Icon(picker));
        self.focus_picker(window, cx);
        cx.notify();
    }

    fn focus_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picker) = &self.picker {
            let handle = picker.focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    pub fn close_picker(&mut self, cx: &mut Context<Self>) {
        if let Some(picker) = self.picker.take() {
            if let Picker::Theme(editor) = &picker {
                self.close_theme_editor(editor, cx);
            }
            self.refocus = true;
            cx.notify();
        }
    }

    fn set_picker_tab(&mut self, emoji_tab: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Picker::Icon(picker)) = &mut self.picker {
            picker.emoji_tab = emoji_tab;
        }
        self.focus_picker(window, cx);
        cx.notify();
    }

    /// Kategori: search dikosongkan lalu grid digulir ke baris emoji pertamanya.
    fn jump_to_category(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Picker::Icon(picker)) = &mut self.picker else { return };
        picker.search.update(cx, |state, cx| state.set_value("", window, cx));
        picker.found = all_emoji();
        let first = emoji::catalog().iter().position(|e| e.category == index).unwrap_or(0);
        picker.scroll.scroll_to_item_strict(first / COLUMNS, ScrollStrategy::Top);
        cx.notify();
    }

    /// Pilihan di picker: disimpan langsung, picker tetap terbuka. Kosong berarti tanpa icon.
    pub fn pick_icon(&mut self, icon: &str, cx: &mut Context<Self>) {
        let Some(Picker::Icon(picker)) = &mut self.picker else { return };
        if picker.current == icon {
            return;
        }
        picker.current = icon.to_string();
        let target = picker.target.clone();
        match target {
            IconTarget::Project(id) => {
                self.edit_project_now(&id, |project| project.icon = icon.to_string(), cx);
            }
            IconTarget::Draft => {
                if let Some(Dialog::Project(form)) = &mut self.dialog {
                    form.draft.icon = icon.to_string();
                }
            }
        }
        cx.notify();
    }

    /// Ubah project yang tersimpan saat ini, bukan salinan saat picker dibuka: tulisan agent
    /// yang belum terbaca polling dibaca dulu supaya tidak tertimpa. Menulis hanya bila beda.
    pub fn edit_project_now(&mut self, id: &str, change: impl FnOnce(&mut Project), cx: &mut Context<Self>) -> bool {
        if self.store_changed() {
            self.reload();
            cx.notify();
        }
        let Some(mut project) = self.projects.iter().find(|p| p.id == id).cloned() else { return false };
        let before = project.clone();
        change(&mut project);
        project == before || self.act(self.store.update_project(project), cx).is_some()
    }
}

/// Picker yang terbuka: lapisan transparan selebar window yang menelan klik (klik di luar
/// kotak menutup picker), dan kotaknya di anchor yang digeser masuk ke window.
pub fn overlay(
    workspace: &Workspace,
    palette: &Palette,
    viewport: Size<Pixels>,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    let clamp = |value: Pixels, size: f32, limit: Pixels| {
        let max = (f32::from(limit) - size - MARGIN).max(MARGIN);
        px(f32::from(value).clamp(MARGIN, max))
    };
    let picker = match workspace.picker.as_ref()? {
        Picker::Icon(picker) => picker,
        Picker::Theme(editor) => {
            let anchor = editor.read(cx).anchor;
            let (left, top) = (
                clamp(anchor.x, theme_editor::WIDTH, viewport.width),
                clamp(anchor.y, theme_editor::HEIGHT, viewport.height),
            );
            return Some(theme_layer(editor, *palette, left, top, &workspace.picker_trap, cx));
        }
    };
    let left = clamp(picker.anchor.x, WIDTH, viewport.width);
    let top = clamp(picker.anchor.y, HEIGHT, viewport.height);
    let body = div()
        .id("icon-picker")
        .key_context(CONTEXT)
        .track_focus(&picker.focus)
        .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_picker(cx)))
        .on_action(cx.listener(|this, _: &ClosePicker, _, cx| this.close_picker(cx)))
        // Klik di dalam kotak tidak sampai ke lapisan yang menutup picker.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .p(px(PADDING))
        .flex()
        .flex_col()
        .gap(px(GAP))
        .rounded(px(12.0))
        .bg(palette.card.rgba())
        .border_1()
        .border_color(palette.border)
        .shadow_lg()
        .text_color(palette.page_fg.rgba())
        .child(head(picker, palette, cx));
    let inner = HEIGHT - 2.0 * PADDING - BAR - GAP;
    let body = if picker.emoji_tab {
        let grid_height = inner - 2.0 * BAR - 2.0 * GAP;
        body.child(div().id("picker-search").child(Input::new(&picker.search).small()).test_support())
            .child(grid("picker-emoji", picker.found.clone(), true, picker, palette, grid_height, cx))
            .child(categories(palette, cx))
    } else {
        let symbols: Vec<&'static str> = phosphor::SYMBOLS[..phosphor::PICKER].iter().map(|(name, _)| *name).collect();
        body.child(grid("picker-symbols", Rc::new(symbols), false, picker, palette, inner, cx))
    };
    let layer = div()
        .id("picker-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_picker(cx)))
        .child(trapped(body.test_support(), left, top, &workspace.picker_trap))
        .test_support();
    Some(layer.into_any_element())
}

/// Kotak lapis di posisi `left`, `top`; Tab berputar di dalamnya.
fn trapped(body: impl IntoElement, left: Pixels, top: Pixels, trap: &FocusHandle) -> impl IntoElement {
    div().absolute().left(left).top(top).child(body).focus_trap("picker-trap", trap)
}

/// Tab Emoji dan Icon di satu kapsul (yang aktif berlatar accent), lalu trash.
fn head(picker: &IconPicker, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.page_fg;
    let tab = |id: &'static str, label: &'static str, on: bool, emoji_tab: bool, cx: &mut Context<Workspace>| {
        let button = div()
            .id(id)
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .h(px(BAR - 4.0))
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .font_weight(FontWeight::MEDIUM)
            .when(on, |d| d.bg(palette.accent.rgba()).text_color(gpui_kit::white()))
            .when(!on, |d| d.hover(|s| s.bg(fg.alpha(0.08))))
            .on_click(cx.listener(move |this, _, window, cx| this.set_picker_tab(emoji_tab, window, cx)))
            .child(label);
        parts::focus_stop(button, true, fg.alpha(0.6)).test_support()
    };
    let tabs = div()
        .flex()
        .w(px(150.0))
        .h(px(BAR))
        .p(px(2.0))
        .rounded_full()
        .bg(fg.alpha(0.08))
        .child(tab("picker-tab-emoji", "Emoji", picker.emoji_tab, true, cx))
        .child(tab("picker-tab-icon", "Icon", !picker.emoji_tab, false, cx));
    let clear = div()
        .id("picker-clear")
        .flex()
        .items_center()
        .justify_center()
        .size(px(BAR))
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .hover(|s| s.bg(fg.alpha(0.08)))
        .tooltip(|window, cx| Tooltip::new("Remove the icon").build(window, cx))
        .on_click(cx.listener(|this, _, _, cx| this.pick_icon("", cx)))
        .child(svg().path(assets::project_icon_path("trash")).size(px(14.0)).text_color(fg.rgba()));
    let clear = parts::focus_stop(clear, true, palette.accent).test_support();
    div().flex().flex_none().justify_center().items_center().gap(px(GAP)).child(tabs).child(clear)
}

/// Grid 8 kolom; `uniform_list` per baris, jadi hanya baris yang terlihat punya elemen.
#[allow(clippy::too_many_arguments)]
fn grid(
    id: &'static str,
    items: Rc<Vec<&'static str>>,
    emoji: bool,
    picker: &IconPicker,
    palette: &Palette,
    height: f32,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let weak = cx.weak_entity();
    let current: SharedString = picker.current.clone().into();
    let (fg, accent) = (palette.page_fg, palette.accent);
    let rows = items.len().div_ceil(COLUMNS);
    let list = uniform_list(id, rows, move |range, _, _| {
        range
            .map(|row| {
                let end = ((row + 1) * COLUMNS).min(items.len());
                let cells = items[row * COLUMNS..end].iter().map(|&item| {
                    let weak = weak.clone();
                    let inner: AnyElement = if emoji {
                        div().text_size(px(20.0)).line_height(px(CELL)).child(item).into_any_element()
                    } else {
                        svg()
                            .path(assets::project_icon_path(item))
                            .size(px(20.0))
                            .text_color(fg.rgba())
                            .into_any_element()
                    };
                    let cell = div()
                        .id(SharedString::from(format!("pick-{item}")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(CELL))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .when(current == item, |d| d.bg(accent.alpha(0.3)))
                        .when(current != item, |d| d.hover(|s| s.bg(fg.alpha(0.08))))
                        .on_click(move |_, _, cx| {
                            weak.update(cx, |workspace, cx| workspace.pick_icon(item, cx)).ok();
                        })
                        .child(inner);
                    parts::focus_stop(cell, true, accent).test_support()
                });
                div().flex().justify_center().h(px(CELL)).children(cells)
            })
            .collect()
    });
    let list = if emoji { list.track_scroll(&picker.scroll) } else { list };
    list.flex_none().h(px(height))
}

/// Baris tombol kategori di bawah grid emoji.
fn categories(palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.page_fg;
    let buttons = CATEGORIES.iter().enumerate().map(|(index, (name, symbol))| {
        let name: SharedString = (*name).into();
        let button = div()
            .id(SharedString::from(format!("picker-cat-{index}")))
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .h(px(BAR))
            .rounded(px(6.0))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(|s| s.bg(fg.alpha(0.08)))
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.jump_to_category(index, window, cx)))
            .child(svg().path(assets::project_icon_path(symbol)).size(px(16.0)).text_color(fg.alpha(0.6)));
        parts::focus_stop(button, true, palette.accent).test_support()
    });
    div().flex().flex_none().border_t_1().border_color(palette.border).children(buttons)
}

/// Lapisan editor tema. Move dan up didengar di lapisan selebar window, jadi drag yang keluar dari
/// area atau kotak tetap jalan; Escape dan klik di luar ditangani di sini (konteks Workspace)
/// supaya penyimpanan saat tutup bisa membaca editor.
fn theme_layer(
    editor: &Entity<ThemeEditor>,
    palette: Palette,
    left: Pixels,
    top: Pixels,
    trap: &FocusHandle,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    editor.update(cx, |editor, cx| editor.set_palette(palette, cx));
    let focus = editor.read(cx).focus.clone();
    let body = div()
        .id("theme-editor")
        .key_context(CONTEXT)
        .track_focus(&focus)
        .on_action(cx.listener(|this, _: &ClosePicker, _, cx| this.close_picker(cx)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(editor.clone().cached(StyleRefinement::default().w(px(theme_editor::WIDTH)).h(px(theme_editor::HEIGHT))))
        .test_support();
    div()
        .id("picker-backdrop")
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_picker(cx)))
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
            let Some(Picker::Theme(editor)) = &this.picker else { return };
            if let Some(project) = editor.update(cx, |editor, cx| editor.drag_to(event.position, cx)) {
                this.preview = Some(project);
                cx.notify();
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if let Some(Picker::Theme(editor)) = &this.picker {
                    editor.update(cx, |editor, _| editor.release());
                }
            }),
        )
        .child(trapped(body, left, top, trap))
        .test_support()
        .into_any_element()
}
