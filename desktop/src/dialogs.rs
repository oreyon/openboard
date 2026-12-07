//! Dialog di atas window: prompt satu field, konfirmasi, pilihan, dan pesan error. Overlay sendiri,
//! bukan dialog bawaan gpui-component, supaya id tombol stabil untuk test dan error store
//! (`Workspace::error`) cukup dirender dari state.

use std::rc::Rc;

use gpui_kit::component::FocusTrapElement as _;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use openboard_core::Project;

use crate::forms::{self, TaskForm};
use crate::palette::{self, PaletteState};
use crate::parts;
use crate::project_form::{self, ProjectForm};
use crate::settings_dialog;
use crate::theme::{Palette, Rgb};
use crate::workspace::Workspace;

actions!(dialog, [CloseDialog, CloseError, ChooseDefault]);

const CONTEXT: &str = "OpenBoardDialog";
const ERROR_CONTEXT: &str = "OpenBoardError";
const CHOICE_CONTEXT: &str = "OpenBoardChoice";

/// Escape menutup dialog konfirmasi (prompt memakai `Escape` milik Input); Escape dan Enter
/// menutup error. Pada pilihan, Enter memilih tombol utama.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseDialog, Some(CONTEXT)),
        KeyBinding::new("escape", CloseError, Some(ERROR_CONTEXT)),
        KeyBinding::new("enter", CloseError, Some(ERROR_CONTEXT)),
        KeyBinding::new("escape", CloseDialog, Some(CHOICE_CONTEXT)),
        KeyBinding::new("enter", ChooseDefault, Some(CHOICE_CONTEXT)),
    ]);
}

type OnText = Rc<dyn Fn(&mut Workspace, String, &mut Window, &mut Context<Workspace>)>;
type OnOk = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;
type OnChoice = Rc<dyn Fn(&mut Workspace, usize, &mut Window, &mut Context<Workspace>)>;

pub enum Dialog {
    Prompt {
        title: SharedString,
        input: Entity<InputState>,
        on_ok: OnText,
        _subscription: Subscription,
    },
    Confirm {
        message: SharedString,
        detail: SharedString,
        action: SharedString,
        on_ok: OnOk,
        focus: FocusHandle,
    },
    /// Cancel dan dua aksi; yang pertama tombol utama.
    Choice {
        message: SharedString,
        detail: SharedString,
        actions: [SharedString; 2],
        on_choose: OnChoice,
        focus: FocusHandle,
    },
    NewTask(Box<TaskForm>),
    Project(Box<ProjectForm>),
    /// Daftar project archived dibaca saat dibuka dan setelah Restore.
    Settings {
        archived: Vec<Project>,
        focus: FocusHandle,
    },
    /// Ctrl K.
    Palette(Box<PaletteState>),
}

impl Dialog {
    /// Handle yang memegang fokus selama dialog terbuka.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Dialog::Prompt { input, .. } => input.read(cx).focus_handle(cx),
            Dialog::Confirm { focus, .. } | Dialog::Choice { focus, .. } | Dialog::Settings { focus, .. } => {
                focus.clone()
            }
            Dialog::NewTask(form) => form.title.read(cx).focus_handle(cx),
            Dialog::Project(form) => form.name.read(cx).focus_handle(cx),
            Dialog::Palette(state) => state.input.read(cx).focus_handle(cx),
        }
    }
}

impl Workspace {
    /// Prompt satu field: teks awal terpilih dan field langsung fokus. Enter atau OK menyimpan
    /// teks yang sudah di-trim; kosong menutup tanpa menyimpan, Enter saat komposisi IME diabaikan.
    pub fn prompt(
        &mut self,
        title: impl Into<SharedString>,
        initial: impl Into<SharedString>,
        on_ok: impl Fn(&mut Workspace, String, &mut Window, &mut Context<Workspace>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.submit_dialog(window, cx);
            }
        });
        self.set_dialog(Some(Dialog::Prompt {
            title: title.into(),
            input,
            on_ok: Rc::new(on_ok),
            _subscription: subscription,
        }));
        cx.notify();
    }

    /// Konfirmasi dengan tombol Cancel dan `action`; `on_ok` hanya jalan lewat tombol `action`.
    pub fn confirm(
        &mut self,
        message: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        action: impl Into<SharedString>,
        on_ok: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.set_dialog(Some(Dialog::Confirm {
            message: message.into(),
            detail: detail.into(),
            action: action.into(),
            on_ok: Rc::new(on_ok),
            focus,
        }));
        cx.notify();
    }

    /// Pilihan di antara dua aksi; `on_choose` menerima index tombolnya, Cancel tidak memanggilnya.
    pub fn choose(
        &mut self,
        message: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        actions: [&'static str; 2],
        on_choose: impl Fn(&mut Workspace, usize, &mut Window, &mut Context<Workspace>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.set_dialog(Some(Dialog::Choice {
            message: message.into(),
            detail: detail.into(),
            actions: actions.map(SharedString::from),
            on_choose: Rc::new(on_choose),
            focus,
        }));
        cx.notify();
    }

    pub fn submit_choice(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Choice { on_choose, .. }) = &self.dialog else { return };
        let on_choose = on_choose.clone();
        self.dialog = None;
        self.refocus = true;
        on_choose(self, index, window, cx);
        cx.notify();
    }

    /// Pesan hasil, di dialog yang sama dengan error.
    pub fn show_notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        let message = message.into();
        self.notice = Some(message.clone());
        self.show_error(message, cx);
    }

    /// Tampilkan pesan error; sama dengan store yang gagal lewat `act`.
    pub fn show_error(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some(message.into());
        cx.notify();
    }

    /// Ganti dialog yang terbuka. Preview tema milik form project ikut hilang bersamanya.
    pub fn set_dialog(&mut self, dialog: Option<Dialog>) {
        if matches!(self.dialog, Some(Dialog::Project(_))) {
            self.preview = None;
        }
        self.dialog = dialog;
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.set_dialog(None);
            self.refocus = true;
            cx.notify();
        }
    }

    pub fn close_error(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        if self.error.take().is_some() {
            self.refocus = true;
            cx.notify();
        }
    }

    /// OK pada prompt atau tombol aksi pada konfirmasi.
    pub fn submit_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Fokus kembali ke bawah hanya bila `on_ok` tidak memfokuskan sesuatu sendiri
        // (prompt kedua sudah mengurus fokusnya).
        let before = window.focused(cx);
        match &self.dialog {
            Some(Dialog::Prompt { input, on_ok, .. }) => {
                let state = input.read(cx);
                if state.is_composing() {
                    return;
                }
                // Seperti app GTK: dialog tertutup, teks kosong dibuang.
                let text = state.value().trim().to_string();
                let on_ok = on_ok.clone();
                self.dialog = None;
                if !text.is_empty() {
                    on_ok(self, text, window, cx);
                }
            }
            Some(Dialog::Confirm { on_ok, .. }) => {
                let on_ok = on_ok.clone();
                self.dialog = None;
                on_ok(self, window, cx);
            }
            Some(Dialog::Choice { .. }) => {
                self.submit_choice(0, window, cx);
                return;
            }
            Some(Dialog::NewTask(_)) => {
                self.submit_task_form(window, cx);
                return;
            }
            Some(Dialog::Project(_)) => {
                self.submit_project_form(cx);
                return;
            }
            Some(Dialog::Palette(_)) => {
                self.run_palette(window, cx);
                return;
            }
            // Semua pilihan langsung berlaku; tidak ada yang disubmit.
            Some(Dialog::Settings { .. }) | None => return,
        }
        if window.focused(cx) == before {
            self.refocus = true;
        }
        cx.notify();
    }
}

/// Overlay dialog yang terbuka, picker di atasnya, lalu error paling atas. Kosong bila tidak ada.
pub fn overlays(
    workspace: &Workspace,
    palette: &Palette,
    viewport: Size<Pixels>,
    cx: &mut Context<Workspace>,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    match &workspace.dialog {
        Some(Dialog::Prompt { title, input, .. }) => {
            let body = div()
                .id("dialog")
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_dialog(cx)))
                .child(div().font_weight(FontWeight::SEMIBOLD).mb_3().child(title.clone()))
                .child(div().id("dialog-input").child(Input::new(input)).test_support())
                .child(buttons(palette, "OK", cx));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 360.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::Confirm { message, detail, action, focus, .. }) => {
            let text = question(palette, message, detail);
            let body = div()
                .id("dialog")
                .key_context(CONTEXT)
                .track_focus(focus)
                .on_action(cx.listener(|this, _: &CloseDialog, _, cx| this.close_dialog(cx)))
                .child(text)
                .child(buttons(palette, action.clone(), cx));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 360.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::Choice { message, detail, actions, focus, .. }) => {
            let cancel = parts::pill("choice-cancel", "Cancel", palette.page_fg, false, true)
                .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx)))
                .test_support();
            let first = parts::primary("choice-0", actions[0].clone(), palette.accent, true)
                .on_click(cx.listener(|this, _, window, cx| this.submit_choice(0, window, cx)))
                .test_support();
            let second = parts::pill("choice-1", actions[1].clone(), palette.page_fg, false, true)
                .on_click(cx.listener(|this, _, window, cx| this.submit_choice(1, window, cx)))
                .test_support();
            let body = div()
                .id("dialog")
                .key_context(CHOICE_CONTEXT)
                .track_focus(focus)
                .on_action(cx.listener(|this, _: &CloseDialog, _, cx| this.close_dialog(cx)))
                .on_action(cx.listener(|this, _: &ChooseDefault, window, cx| this.submit_choice(0, window, cx)))
                .child(question(palette, message, detail))
                .child(div().flex().justify_end().gap_2().mt_4().child(cancel).child(first).child(second));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 400.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::NewTask(form)) => {
            // Escape dari title atau due sampai sebagai `Escape` milik Input; dari notes lewat
            // binding `CONTEXT`, supaya tidak menutup panel task di belakang.
            let body = div()
                .id("dialog")
                .key_context(CONTEXT)
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_dialog(cx)))
                .on_action(cx.listener(|this, _: &CloseDialog, _, cx| this.close_dialog(cx)))
                .child(forms::task_form(workspace, form, palette, cx))
                .child(buttons(palette, "Create", cx));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 520.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::Project(form)) => {
            let body = div()
                .id("dialog")
                .key_context(CONTEXT)
                .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_dialog(cx)))
                .on_action(cx.listener(|this, _: &CloseDialog, _, cx| this.close_dialog(cx)))
                .child(project_form::project_form(form, palette, cx))
                .child(buttons(palette, form.action(), cx));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 440.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::Settings { archived, focus }) => {
            let close = parts::pill("dialog-cancel", "Close", palette.page_fg, false, true)
                .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx)))
                .test_support();
            let body = div()
                .id("dialog")
                .key_context(CONTEXT)
                .track_focus(focus)
                .on_action(cx.listener(|this, _: &CloseDialog, _, cx| this.close_dialog(cx)))
                .child(settings_dialog::settings_dialog(workspace, archived, palette, cx))
                .child(div().flex().justify_end().mt_4().child(close));
            out.push(
                backdrop("dialog-backdrop", panel(palette, 440.0, body, &workspace.dialog_trap)).into_any_element(),
            );
        }
        Some(Dialog::Palette(state)) => {
            let body = palette::palette_body(workspace, state, palette, viewport, cx);
            // Menempel di atas, bukan di tengah, supaya field diam saat jumlah hasil berubah.
            let top = shade("dialog-backdrop").items_start().pt(px(80.0)).child(panel(
                palette,
                560.0,
                body,
                &workspace.dialog_trap,
            ));
            out.push(top.test_support().into_any_element());
        }
        None => {}
    }
    out.extend(crate::pickers::overlay(workspace, palette, viewport, cx));
    if let Some(error) = &workspace.error {
        // Sama dengan `AlertDialog` GTK tanpa tombol: pesan sebagai judul dan satu tombol Close.
        let head = div()
            .flex()
            .items_start()
            .gap_2()
            .font_weight(FontWeight::SEMIBOLD)
            .when(workspace.notice.as_ref() != Some(error), |head| {
                head.child(parts::icon("alert", 16.0, Rgb::token("red", palette.dark).rgba()))
            })
            .child(div().flex_1().child(error.clone()));
        let close = parts::primary("error-ok", "Close", palette.accent, true)
            .on_click(cx.listener(|this, _, _, cx| this.close_error(cx)))
            .test_support();
        let body = div()
            .id("error")
            .key_context(ERROR_CONTEXT)
            .track_focus(&workspace.error_focus)
            .on_action(cx.listener(|this, _: &CloseError, _, cx| this.close_error(cx)))
            .child(head)
            .child(div().flex().justify_end().mt_4().child(close));
        out.push(backdrop("error-backdrop", panel(palette, 360.0, body, &workspace.error_trap)).into_any_element());
    }
    out
}

/// Judul dan penjelasan dialog konfirmasi atau pilihan.
fn question(palette: &Palette, message: &SharedString, detail: &SharedString) -> Div {
    let text = div().flex().flex_col().gap_1().child(div().font_weight(FontWeight::SEMIBOLD).child(message.clone()));
    if detail.is_empty() {
        return text;
    }
    text.child(div().text_color(palette.page_fg.alpha(0.65)).child(detail.clone()))
}

fn buttons(palette: &Palette, action: impl Into<SharedString>, cx: &mut Context<Workspace>) -> Div {
    let cancel = parts::pill("dialog-cancel", "Cancel", palette.page_fg, false, true)
        .on_click(cx.listener(|this, _, _, cx| this.close_dialog(cx)))
        .test_support();
    let ok = parts::primary("dialog-ok", action.into(), palette.accent, true)
        .on_click(cx.listener(|this, _, window, cx| this.submit_dialog(window, cx)))
        .test_support();
    div().flex().justify_end().gap_2().mt_4().child(cancel).child(ok)
}

/// Kotak dialog; `trap` menahan Tab di dalamnya, termasuk terhadap input panel dan notes di belakang.
fn panel(palette: &Palette, width: f32, body: Stateful<Div>, trap: &FocusHandle) -> impl IntoElement {
    let id = SharedString::from(format!("trap-{}", width as u32));
    div()
        .w(px(width))
        .p_4()
        .rounded(px(12.0))
        .bg(palette.card.rgba())
        .border_1()
        .border_color(palette.border)
        .shadow_lg()
        .text_color(palette.page_fg.rgba())
        // Klik di padding tidak memindah fokus ke penahan.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .child(body.test_support())
        .focus_trap(id, trap)
}

/// Latar redup selebar window; menelan klik dan scroll supaya halaman di belakang diam.
fn backdrop(id: &'static str, panel: impl IntoElement) -> impl IntoElement {
    shade(id).items_center().child(panel).test_support()
}

fn shade(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .justify_center()
        .bg(Rgb::gray(0.0).alpha(0.3))
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}
