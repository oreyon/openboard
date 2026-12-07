//! Panel task di kanan halaman, sama dengan `linux/src/panel.rs`: tab Details dan History,
//! crumb, title, dan notes yang tersimpan sendiri.
//!
//! Entity field dibuat di awal render (`sync_panel`) karena `select` dan `reload` tidak punya
//! `Window`. Panel hanya menulis field yang diubah user: tiap field ingat nilai store terakhir
//! (`seen`) dan isi field tepat setelah diisi (`loaded`), jadi edit agent ke field yang belum
//! disentuh ikut tampil dan tidak tertimpa saat blur.

use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use openboard_core::TaskItem;

use crate::dates;
use crate::parts;
use crate::theme::Palette;
use crate::workspace::Workspace;

actions!(panel, [ClosePanel]);

/// Key context div root `Workspace`; Escape di sini menutup panel.
pub const CONTEXT: &str = "OpenBoardWorkspace";

/// Jeda autosave notes setelah ketikan terakhir.
const AUTOSAVE: Duration = Duration::from_secs(2);

/// Escape menutup panel. Yang terbuka di atasnya (field New task, dialog, menu) menangani
/// Escape lebih dulu dan menghentikan propagation, jadi binding ini hanya jalan bila tidak ada.
pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", ClosePanel, Some(CONTEXT))]);
}

pub struct TaskPanel {
    pub task_id: String,
    pub title: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    /// Title dan notes di store saat terakhir dimuat atau disimpan.
    title_seen: String,
    notes_seen: String,
    /// `value()` field tepat setelah diisi; beda berarti user mengubahnya.
    title_loaded: SharedString,
    notes_loaded: SharedString,
    _subscriptions: Vec<Subscription>,
    /// Timer autosave notes; diganti tiap ketikan.
    _autosave: Option<Task<()>>,
}

impl TaskPanel {
    pub fn title_changed(&self, cx: &App) -> bool {
        self.title.read(cx).value() != self.title_loaded
    }

    pub fn notes_changed(&self, cx: &App) -> bool {
        self.notes.read(cx).value() != self.notes_loaded
    }
}

/// `OPENBOARD_TASK`: `OB-7`, `OB-7/history`, atau `OB-7/notes`.
pub struct TaskSpec {
    pub key: String,
    pub number: i64,
    pub history: bool,
    pub focus_notes: bool,
}

impl TaskSpec {
    pub fn parse(text: &str) -> Option<TaskSpec> {
        let (id, mode) = match text.trim().split_once('/') {
            Some((id, mode)) => (id, mode.trim()),
            None => (text.trim(), ""),
        };
        let (key, number) = id.rsplit_once('-')?;
        let number = number.parse().ok()?;
        let (history, focus_notes) = match mode {
            "" => (false, false),
            "history" => (true, false),
            "notes" => (false, true),
            _ => return None,
        };
        Some(TaskSpec { key: key.to_string(), number, history, focus_notes })
    }
}

impl Workspace {
    /// Pilih task dari `OPENBOARD_TASK` beserta project-nya.
    pub fn open_spec(&mut self, spec: &TaskSpec) {
        let Some(project) = self.projects.iter().find(|p| p.key.eq_ignore_ascii_case(&spec.key)) else { return };
        let pid = project.id.clone();
        if pid != self.pid {
            self.pid = pid;
            self.reload();
        }
        if let Some(task) = self.tasks.iter().find(|t| t.number == spec.number) {
            self.selected = Some(task.id.clone());
            self.history_tab = spec.history;
            self.focus_notes = spec.focus_notes;
        }
    }

    /// Samakan panel dengan task terpilih; dipanggil di awal render. Tidak menulis ke store.
    pub fn sync_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.selected.as_ref().and_then(|id| self.tasks.iter().find(|t| &t.id == id)).cloned();
        let Some(task) = task else {
            self.panel = None;
            return;
        };
        if self.panel.as_ref().is_none_or(|p| p.task_id != task.id) {
            let panel = self.new_panel(&task, window, cx);
            if std::mem::take(&mut self.focus_notes) {
                panel.notes.update(cx, |state, cx| state.focus(window, cx));
            }
            self.panel = Some(panel);
            return;
        }
        let Some(panel) = self.panel.as_mut() else { return };
        // Field yang belum diubah user mengikuti store (edit agent); yang diubah dibiarkan.
        if task.title != panel.title_seen && panel.title.read(cx).value() == panel.title_loaded {
            panel.title.update(cx, |state, cx| state.set_value(task.title.clone(), window, cx));
            panel.title_loaded = panel.title.read(cx).value();
            panel.title_seen = task.title.clone();
        }
        if task.notes != panel.notes_seen && panel.notes.read(cx).value() == panel.notes_loaded {
            panel.notes.update(cx, |state, cx| state.set_value(task.notes.clone(), window, cx));
            panel.notes_loaded = panel.notes.read(cx).value();
            panel.notes_seen = task.notes.clone();
        }
        // Panel terbuka tanpa elemen fokus: root yang fokus supaya Escape sampai.
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
    }

    fn new_panel(&mut self, task: &TaskItem, window: &mut Window, cx: &mut Context<Self>) -> TaskPanel {
        let title = cx.new(|cx| InputState::new(window, cx).default_value(task.title.clone()));
        let notes = cx.new(|cx| TextareaState::new(window, cx).default_value(task.notes.clone()));
        let id = task.id.clone();
        let title_events = cx.subscribe_in(&title, window, {
            let id = id.clone();
            move |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } if !state.read(cx).is_composing() => {
                    this.save_title(&id, Some(window), cx)
                }
                InputEvent::Blur => this.save_title(&id, Some(window), cx),
                _ => {}
            }
        });
        let notes_events = cx.subscribe_in(&notes, window, {
            let id = id.clone();
            move |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => this.schedule_notes(&id, cx),
                InputEvent::Blur => this.save_notes(&id, cx),
                _ => {}
            }
        });
        TaskPanel {
            task_id: id,
            title_loaded: title.read(cx).value(),
            notes_loaded: notes.read(cx).value(),
            title,
            notes,
            title_seen: task.title.clone(),
            notes_seen: task.notes.clone(),
            _subscriptions: vec![title_events, notes_events],
            _autosave: None,
        }
    }

    /// Ubah task yang tersimpan, dibaca saat ini, bukan salinan saat panel dibuat, supaya dua
    /// field yang disimpan berurutan tidak saling membatalkan. Menulis hanya bila beda.
    pub fn edit_task(&mut self, id: &str, change: impl FnOnce(&mut TaskItem), cx: &mut Context<Self>) -> bool {
        let Some(mut task) = self.tasks.iter().find(|t| t.id == id).cloned() else { return false };
        let before = task.clone();
        change(&mut task);
        task == before || self.act(self.store.update_task(task), cx).is_some()
    }

    /// Simpan title bila diubah. Kosong tidak ditulis: dengan `window` field kembali ke nilai
    /// tersimpan, tanpa `window` (task lain dibuka) cukup dibuang.
    fn save_title(&mut self, id: &str, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_ref().filter(|p| p.task_id == id) else { return };
        if !panel.title_changed(cx) {
            return;
        }
        let state = panel.title.clone();
        let value = state.read(cx).value();
        let text = value.trim().to_string();
        if text.is_empty() {
            if let Some(window) = window {
                let seen = panel.title_seen.clone();
                state.update(cx, |state, cx| state.set_value(seen, window, cx));
                let loaded = state.read(cx).value();
                if let Some(panel) = self.panel.as_mut() {
                    panel.title_loaded = loaded;
                }
            }
            return;
        }
        if self.edit_task(id, |task| task.title = text.clone(), cx)
            && let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id)
        {
            panel.title_seen = text;
            panel.title_loaded = value;
        }
    }

    fn save_notes(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_ref().filter(|p| p.task_id == id) else { return };
        if !panel.notes_changed(cx) {
            return;
        }
        let value = panel.notes.read(cx).value();
        let text = value.to_string();
        if self.edit_task(id, |task| task.notes = text.clone(), cx)
            && let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id)
        {
            panel.notes_seen = text;
            panel.notes_loaded = value;
        }
    }

    /// Notes tersimpan 2 detik setelah ketikan terakhir; ketikan baru mengganti timer.
    fn schedule_notes(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id) else { return };
        let id = id.to_string();
        panel._autosave = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(AUTOSAVE).await;
            this.update(cx, |workspace, cx| workspace.save_notes(&id, cx)).ok();
        }));
    }

    /// Tulis title dan notes yang diubah. Dipanggil sebelum task terpilih atau project berganti,
    /// dan saat window ditutup.
    pub fn flush_panel(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.panel.as_ref().map(|p| p.task_id.clone()) else { return };
        self.save_title(&id, None, cx);
        self.save_notes(&id, cx);
    }

    /// Escape atau tombol close. Dialog dan error di atas window menang.
    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.error.is_some() {
            return;
        }
        if self.selected.is_some() {
            self.select(None, cx);
        }
    }

    pub fn set_history_tab(&mut self, history: bool, cx: &mut Context<Self>) {
        if self.history_tab != history {
            self.history_tab = history;
            cx.notify();
        }
    }
}

/// Kolom panel 360 px setelah kartu halaman. Warna dari sidebar, karena sidebar bisa gelap saat
/// app terang.
pub fn panel(workspace: &Workspace, palette: &Palette, window: &Window, cx: &mut Context<Workspace>) -> Option<Div> {
    let panel = workspace.panel.as_ref()?;
    let task = workspace.tasks.iter().find(|t| t.id == panel.task_id)?;
    let fg = palette.sidebar_fg;
    let history = workspace.history_tab;

    let tab = |id: &'static str, label: &'static str, on: bool| {
        parts::pill(id, label, fg, on)
            .flex_1()
            .justify_center()
            .on_click(cx.listener(move |this, _, _, cx| this.set_history_tab(id == "panel-history", cx)))
            .test_support()
    };
    let close = parts::icon_button("panel-close", "close", fg)
        .on_click(cx.listener(|this, _, _, cx| this.close_panel(cx)))
        .test_support();
    let tabs = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(tab("panel-details", "Details", !history))
        .child(tab("panel-history", "History", history))
        .child(close);

    let small = |text: SharedString| div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child(text);
    let project = workspace.project();
    let crumb = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .children(project.map(|p| parts::project_tile(p, 16.0, fg.rgba())))
        .children(project.map(|p| small(p.name.clone().into())))
        .child(parts::icon("chevron", 10.0, fg.alpha(0.6)))
        .child(small(format!("{}-{}", project.map(|p| p.key.as_str()).unwrap_or(""), task.number).into()));

    let title_focused = panel.title.read(cx).focus_handle(cx).is_focused(window);
    let title = div()
        .id("panel-title")
        .rounded(px(6.0))
        .when(title_focused, |d| d.bg(fg.alpha(0.07)))
        .child(
            Input::new(&panel.title)
                .appearance(false)
                .text_size(px(16.0))
                .font_weight(FontWeight::BOLD)
                .text_color(fg.rgba()),
        )
        .test_support();

    let mut body = div()
        .id("task-panel")
        .flex()
        .flex_col()
        .flex_none()
        .w(px(360.0))
        .mt(px(12.0))
        .mb(px(12.0))
        .ml(px(8.0))
        .mr(px(16.0))
        .gap(px(10.0))
        .overflow_hidden()
        .text_color(fg.rgba())
        .child(tabs)
        .child(crumb)
        .child(title);
    if !history {
        let notes = div()
            .id("panel-notes")
            .flex_1()
            .min_h(px(0.0))
            .p(px(6.0))
            .rounded(px(8.0))
            .bg(fg.alpha(0.05))
            .child(Textarea::new(&panel.notes).appearance(false).h(relative(1.0)).text_color(fg.rgba()))
            .test_support();
        let dim = |text: String| div().text_size(px(12.0)).text_color(fg.alpha(0.6)).child(text);
        body = body
            .child(div().mt(px(8.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child("Notes"))
            .child(notes)
            .child(dim(format!("Created  {}", dates::stamp(task.created_at))));
    }
    Some(div().flex().child(body.test_support()))
}
