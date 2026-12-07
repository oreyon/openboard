//! Form "New project" dan "Project settings". Form memegang draft sendiri; store baru ditulis saat
//! Create atau Save lewat `Workspace::act`. Port dari `edit_project` di `linux/src/dialogs.rs`.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::{NewProject, Project, ThemeMode};

use crate::dialogs::Dialog;
use crate::forms;
use crate::parts;
use crate::pickers::IconTarget;
use crate::theme::Palette;
use crate::theme_editor::ThemeTarget;
use crate::workspace::Workspace;

/// Panjang key paling banyak.
const KEY_LIMIT: usize = 5;

/// Draft form project. `draft.id` kosong berarti project baru.
pub struct ProjectForm {
    pub name: Entity<InputState>,
    pub key: Entity<InputState>,
    /// Icon dan tema pilihan user; name dan key dibaca dari field.
    pub draft: Project,
    /// Keadaan saat form dibuka: hanya field yang beda dari ini yang disimpan.
    opened: Project,
    /// Tema sudah diubah lewat editor, jadi halaman memakai tema draft sampai form ditutup.
    pub previewing: bool,
    _subscription: Subscription,
}

impl ProjectForm {
    fn is_new(&self) -> bool {
        self.draft.id.is_empty()
    }

    pub fn title(&self) -> &'static str {
        if self.is_new() { "New project" } else { "Project settings" }
    }

    pub fn action(&self) -> &'static str {
        if self.is_new() { "Create" } else { "Save" }
    }
}

impl Workspace {
    /// Buka form project; `None` membuat project baru dengan icon folder, warna berikutnya
    /// dalam rotasi, dan tema setengah kuat.
    pub fn open_project_form(&mut self, project: Option<Project>, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        let draft = project.unwrap_or_else(|| Project {
            id: String::new(),
            name: String::new(),
            notes: String::new(),
            archived: false,
            sort_order: 0,
            created_at: 0,
            key: String::new(),
            icon: "folder".into(),
            color: parts::TOKENS[self.projects.len() % parts::TOKENS.len()].into(),
            theme_colors: Vec::new(),
            theme_mode: ThemeMode::Auto,
            theme_intensity: 50,
            theme_grain: 0,
        });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(draft.name.clone()));
        let key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("From the name, like WEB")
                .default_value(draft.key.clone())
                .validate(|text, _| text.chars().count() <= KEY_LIMIT)
        });
        name.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&name, window, |this, state, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event
                && !state.read(cx).is_composing()
            {
                this.submit_dialog(window, cx);
            }
        });
        let form =
            ProjectForm { name, key, opened: draft.clone(), draft, previewing: false, _subscription: subscription };
        self.set_dialog(Some(Dialog::Project(Box::new(form))));
        cx.notify();
    }

    /// Create atau Save. Gagal: error tampil dan form tetap terbuka dengan isinya.
    pub fn submit_project_form(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Project(form)) = &self.dialog else { return };
        let name = form.name.read(cx).value().to_string();
        let key = form.key.read(cx).value().to_string();
        let (draft, opened) = (form.draft.clone(), form.opened.clone());
        let saved = if draft.id.is_empty() {
            let new = NewProject {
                name,
                key,
                icon: draft.icon,
                color: draft.color,
                theme_colors: draft.theme_colors,
                theme_mode: draft.theme_mode,
                theme_intensity: draft.theme_intensity,
                theme_grain: draft.theme_grain,
            };
            self.act(self.store.create_project_from(new), cx).map(|project| project.id)
        } else {
            // Tulisan agent yang belum terbaca polling dibaca dulu supaya tidak tertimpa.
            if self.store_changed() {
                self.reload();
            }
            let id = draft.id.clone();
            // Project sudah hilang: biarkan core yang melaporkannya.
            let mut project = self.projects.iter().find(|p| p.id == id).cloned().unwrap_or_else(|| draft.clone());
            if name != opened.name {
                project.name = name;
            }
            if key != opened.key {
                project.key = key;
            }
            if draft.icon != opened.icon {
                project.icon = draft.icon;
            }
            if draft.theme_colors != opened.theme_colors {
                project.theme_colors = draft.theme_colors;
            }
            if draft.theme_mode != opened.theme_mode {
                project.theme_mode = draft.theme_mode;
            }
            if draft.theme_intensity != opened.theme_intensity {
                project.theme_intensity = draft.theme_intensity;
            }
            if draft.theme_grain != opened.theme_grain {
                project.theme_grain = draft.theme_grain;
            }
            self.act(self.store.update_project(project), cx).map(|_| id)
        };
        if let Some(id) = saved {
            self.set_dialog(None);
            self.open_project(id, cx);
            self.refocus = true;
        }
        cx.notify();
    }
}

/// Isi form project, tanpa pembungkus dialog dan tombol.
pub fn project_form(form: &ProjectForm, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.page_fg;
    let input =
        |id: &'static str, state: &Entity<InputState>| div().id(id).flex_1().child(Input::new(state)).test_support();
    let icon = parts::focus_stop(
        div()
            .id("form-icon")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .bg(fg.alpha(0.1))
            .hover(move |style| style.bg(fg.alpha(0.16)))
            .tooltip(|window, cx| Tooltip::new("Change Icon…").build(window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                let Some(Dialog::Project(form)) = &this.dialog else { return };
                let current = form.draft.icon.clone();
                let anchor = window.mouse_position() + point(px(0.0), px(16.0));
                this.open_icon_picker(IconTarget::Draft, current, anchor, window, cx);
            }))
            .child(parts::project_tile(&form.draft, 24.0, fg.rgba())),
        true,
        palette.accent,
    )
    .test_support();
    let theme = parts::pill("form-theme", "Edit Theme…", fg, false, true)
        .on_click(cx.listener(|this, _, window, cx| {
            let Some(Dialog::Project(form)) = &this.dialog else { return };
            let project = form.draft.clone();
            let anchor = window.mouse_position() + point(px(16.0), px(0.0));
            this.open_theme_editor(ThemeTarget::Draft, project, anchor, window, cx);
        }))
        .test_support();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).mb_1().child(form.title()))
        .child(forms::field("Name", input("form-name", &form.name), fg))
        .child(forms::field("Key", input("form-key", &form.key), fg))
        .child(forms::field("Look", div().flex().items_center().gap_2().child(icon).child(theme), fg))
}
