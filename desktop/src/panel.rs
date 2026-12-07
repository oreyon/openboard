//! Panel task di kanan halaman, sama dengan `linux/src/panel.rs`: tab Details dan History,
//! crumb, title, dan notes yang tersimpan sendiri.
//!
//! Entity field dibuat di awal render (`sync_panel`) karena `select` dan `reload` tidak punya
//! `Window`. Panel hanya menulis field yang diubah user: tiap field ingat nilai store terakhir
//! (`seen`) dan isi field tepat setelah diisi (`loaded`), jadi edit agent ke field yang belum
//! disentuh ikut tampil dan tidak tertimpa saat blur.

use std::time::Duration;

use gpui_kit::component::Icon;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use openboard_core::{TaskChange, TaskItem};

use crate::assets;
use crate::dates;
use crate::menu::{self, MenuItem};
use crate::notes::{NotesEditor, NotesEvent};
use crate::parts;
use crate::theme::{Palette, Rgb};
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
    pub notes: Entity<NotesEditor>,
    /// Due date sebagai teks `YYYY-MM-DD`; kosong berarti tanpa due date.
    pub due: Entity<InputState>,
    /// Title, notes, dan due date di store saat terakhir dimuat atau disimpan.
    title_seen: String,
    notes_seen: String,
    due_seen: String,
    /// `value()` field tepat setelah diisi; beda berarti user mengubahnya.
    title_loaded: SharedString,
    notes_loaded: String,
    due_loaded: SharedString,
    /// Label yang dicentang selama popover Labels terbuka; disimpan sekali saat popover tertutup.
    labels_draft: Option<Vec<String>>,
    _subscriptions: Vec<Subscription>,
    /// Timer autosave notes; diganti tiap ketikan.
    _autosave: Option<Task<()>>,
}

impl TaskPanel {
    pub fn title_changed(&self, cx: &App) -> bool {
        self.title.read(cx).value() != self.title_loaded
    }

    pub fn notes_changed(&self, cx: &App) -> bool {
        self.notes.read(cx).text() != self.notes_loaded
    }

    pub fn due_changed(&self, cx: &App) -> bool {
        self.due.read(cx).value() != self.due_loaded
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
            self.load_history();
        }
    }

    /// Samakan panel dengan task terpilih; dipanggil di awal render. Tidak menulis ke store.
    pub fn sync_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.selected.as_ref().and_then(|id| self.tasks.iter().find(|t| &t.id == id)).cloned();
        let Some(task) = task else {
            // Panel tertutup dengan fokus di salah satu field-nya: fokus kembali ke root.
            if let Some(panel) = self.panel.take()
                && (panel.title.read(cx).focus_handle(cx).contains_focused(window, cx)
                    || panel.due.read(cx).focus_handle(cx).contains_focused(window, cx)
                    || panel.notes.read(cx).focus_handle(cx).contains_focused(window, cx))
            {
                self.refocus = true;
            }
            return;
        };
        if self.panel.as_ref().is_none_or(|p| p.task_id != task.id) {
            let panel = self.new_panel(&task, window, cx);
            if std::mem::take(&mut self.focus_notes) {
                panel.notes.update(cx, |notes, cx| notes.focus(window, cx));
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
        if task.notes != panel.notes_seen && panel.notes.read(cx).text() == panel.notes_loaded {
            panel.notes.update(cx, |state, cx| state.set_text(&task.notes, cx));
            panel.notes_loaded = panel.notes.read(cx).text().to_string();
            panel.notes_seen = task.notes.clone();
        }
        let due = task.due_date.clone().unwrap_or_default();
        if due != panel.due_seen && panel.due.read(cx).value() == panel.due_loaded {
            panel.due.update(cx, |state, cx| state.set_value(due.clone(), window, cx));
            panel.due_loaded = panel.due.read(cx).value();
            panel.due_seen = due;
        }
    }

    fn new_panel(&mut self, task: &TaskItem, window: &mut Window, cx: &mut Context<Self>) -> TaskPanel {
        let title = cx.new(|cx| InputState::new(window, cx).default_value(task.title.clone()));
        let notes = cx.new(|cx| NotesEditor::new(&task.notes, window, cx));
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
            move |this, _, event: &NotesEvent, _, cx| match event {
                NotesEvent::Change => this.schedule_notes(&id, cx),
                NotesEvent::Blur => this.save_notes(&id, cx),
            }
        });
        let due_text = task.due_date.clone().unwrap_or_default();
        let due = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(due_text.clone()));
        let due_events = cx.subscribe_in(&due, window, {
            let id = id.clone();
            move |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } if !state.read(cx).is_composing() => this.save_due(&id, Some(window), cx),
                InputEvent::Blur => this.save_due(&id, Some(window), cx),
                _ => {}
            }
        });
        TaskPanel {
            task_id: id,
            title_loaded: title.read(cx).value(),
            notes_loaded: notes.read(cx).text().to_string(),
            due_loaded: due.read(cx).value(),
            title,
            notes,
            due,
            title_seen: task.title.clone(),
            notes_seen: task.notes.clone(),
            due_seen: due_text,
            labels_draft: None,
            _subscriptions: vec![title_events, notes_events, due_events],
            _autosave: None,
        }
    }

    /// Ubah task yang tersimpan, dibaca saat ini, bukan salinan saat panel dibuat, supaya dua
    /// field yang disimpan berurutan tidak saling membatalkan. Menulis hanya bila beda.
    pub fn edit_task(&mut self, id: &str, change: impl FnOnce(&mut TaskItem), cx: &mut Context<Self>) -> bool {
        // Tulisan agent yang belum terbaca polling dibaca dulu; tanpa ini `update_task` menulis
        // field lain dari cache lama dan edit agent tertimpa.
        if self.store_changed() {
            self.reload();
            cx.notify();
        }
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
        let text = panel.notes.read(cx).text().to_string();
        if self.edit_task(id, |task| task.notes = text.clone(), cx)
            && let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id)
        {
            panel.notes_seen = text.clone();
            panel.notes_loaded = text;
        }
    }

    /// Simpan due date bila diubah; kosong berarti tanpa due date. Tanggal yang ditolak core
    /// tampil sebagai error lewat `act`, lalu field (bila ada `window`) kembali ke nilai
    /// tersimpan supaya blur berikutnya tidak mengulang error yang sama.
    fn save_due(&mut self, id: &str, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_ref().filter(|p| p.task_id == id) else { return };
        if !panel.due_changed(cx) {
            return;
        }
        let state = panel.due.clone();
        let value = state.read(cx).value();
        let text = value.trim().to_string();
        let due = (!text.is_empty()).then(|| text.clone());
        if self.edit_task(id, |task| task.due_date = due, cx) {
            if let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id) {
                panel.due_seen = text;
                panel.due_loaded = value;
            }
            return;
        }
        let Some(window) = window else { return };
        let seen = self.panel.as_ref().map(|p| p.due_seen.clone()).unwrap_or_default();
        state.update(cx, |state, cx| state.set_value(seen, window, cx));
        let loaded = state.read(cx).value();
        if let Some(panel) = self.panel.as_mut().filter(|p| p.task_id == id) {
            panel.due_loaded = loaded;
        }
    }

    /// Pindahkan task ke akhir `lane_id`, seperti dropdown Status di GTK. Lane yang sama: diam.
    fn move_to_lane(&mut self, id: &str, lane_id: &str, cx: &mut Context<Self>) {
        let Some(task) = self.tasks.iter().find(|t| t.id == id) else { return };
        if task.lane_id == lane_id {
            return;
        }
        let end = self.tasks.iter().filter(|t| t.lane_id == lane_id).count() as u32;
        self.act(self.store.move_task(id.to_string(), lane_id.to_string(), end), cx);
    }

    /// Centang atau lepas label di draft popover Labels; belum menulis ke store.
    fn toggle_label(&mut self, label_id: &str, on: bool, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_mut() else { return };
        let saved = self.tasks.iter().find(|t| t.id == panel.task_id).map(|t| t.label_ids.clone()).unwrap_or_default();
        let draft = panel.labels_draft.get_or_insert(saved);
        draft.retain(|l| l != label_id);
        if on {
            draft.push(label_id.to_string());
        }
        cx.notify();
    }

    /// Popover Labels tertutup: tulis draft sekali, hanya bila beda dengan yang tersimpan.
    fn commit_labels(&mut self, cx: &mut Context<Self>) {
        let Some(panel) = self.panel.as_mut() else { return };
        let Some(mut ids) = panel.labels_draft.take() else { return };
        let id = panel.task_id.clone();
        let Some(mut saved) = self.tasks.iter().find(|t| t.id == id).map(|t| t.label_ids.clone()) else { return };
        ids.sort();
        saved.sort();
        if ids != saved {
            self.act(self.store.set_task_labels(id, ids), cx);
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
        self.save_due(&id, None, cx);
        self.commit_labels(cx);
    }

    /// Escape atau tombol close. Dialog dan error di atas window menang.
    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.blocked() {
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
        parts::pill(id, label, fg, on, !workspace.blocked())
            .flex_1()
            .justify_center()
            .on_click(cx.listener(move |this, _, _, cx| this.set_history_tab(id == "panel-history", cx)))
            .test_support()
    };
    let close = parts::icon_button("panel-close", "close", fg, !workspace.blocked())
        .tooltip(|window, cx| Tooltip::new("Close (Esc)").build(window, cx))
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
            .text_color(fg.rgba())
            .child(panel.notes.clone())
            .test_support();
        let dim = |text: String| div().text_size(px(12.0)).text_color(fg.alpha(0.6)).child(text);
        body = body
            .child(properties(workspace, panel, task, palette, cx))
            .child(div().mt(px(8.0)).text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child("Notes"))
            .child(notes)
            .child(dim(format!("Created  {}", dates::stamp(task.created_at))));
    }
    if history {
        body = body.child(history_list(&workspace.history, fg));
    }
    Some(div().flex().child(body.test_support()))
}

/// Teks satu entri History, sama dengan GTK: nilai baru, "X removed", atau "lama → baru".
fn change_text(change: &TaskChange) -> String {
    match (change.old_value.is_empty(), change.new_value.is_empty()) {
        (true, _) => change.new_value.clone(),
        (false, true) => format!("{} removed", change.old_value),
        (false, false) => format!("{} → {}", change.old_value, change.new_value),
    }
}

fn history_list(changes: &[TaskChange], fg: Rgb) -> impl IntoElement {
    let mut list =
        div().id("panel-history-list").flex().flex_col().flex_1().min_h(px(0.0)).gap(px(10.0)).overflow_y_scroll();
    for (index, change) in changes.iter().enumerate() {
        let mut field = change.field.clone();
        if let Some(first) = field.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let text = change_text(change);
        let entry = div()
            .id(SharedString::from(format!("panel-change-{index}")))
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(2.0))
            .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(field))
            .when(!text.is_empty(), |d| d.child(div().text_size(px(13.0)).child(text)))
            .child(div().text_size(px(11.0)).text_color(fg.alpha(0.6)).child(dates::stamp(change.at)))
            .test_support();
        list = list.child(entry);
    }
    list.test_support()
}

/// Satu baris properti 40 px: icon, nama, nilai di kanan, garis bawah.
fn prop(icon: &str, title: &'static str, value: impl IntoElement, palette: &Palette) -> Div {
    let fg = palette.sidebar_fg;
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(40.0))
        .flex_none()
        .border_b_1()
        .border_color(palette.border)
        .child(parts::icon(icon, 14.0, fg.alpha(0.7)))
        .child(div().flex_1().text_size(px(13.0)).child(title))
        .child(value)
}

/// Tombol 150 px pembuka menu pilihan (Status, Type, Priority, Module).
fn choice(
    id: &'static str,
    label: impl Into<SharedString>,
    items: Vec<MenuItem>,
    palette: &Palette,
    stop: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    choice_with(id, label.into(), items, palette.sidebar_fg, palette.border, stop, cx)
}

/// Tombol pilihan dengan dropdown menu; dipakai panel dan form.
pub(crate) fn choice_with(
    id: &'static str,
    label: SharedString,
    items: Vec<MenuItem>,
    fg: Rgb,
    border: Rgba,
    stop: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    Button::new(id)
        .tab_stop(stop)
        .label(label)
        .small()
        .w(px(150.0))
        .bg(fg.alpha(0.08))
        .border_1()
        .border_color(border)
        .text_color(fg.rgba())
        .dropdown_menu_with_anchor(Anchor::TopRight, menu::builder(cx.weak_entity(), items))
}

/// Status, Type, Priority, Labels, Due date, Module; urutan dan icon seperti GTK.
fn properties(
    workspace: &Workspace,
    panel: &TaskPanel,
    task: &TaskItem,
    palette: &Palette,
    cx: &mut Context<Workspace>,
) -> Div {
    let fg = palette.sidebar_fg;
    let tid = task.id.clone();

    let lane_name = workspace.lanes.iter().find(|l| l.id == task.lane_id).map(|l| l.name.clone()).unwrap_or_default();
    let lanes = workspace
        .lanes
        .iter()
        .map(|lane| {
            let (tid, lid) = (tid.clone(), lane.id.clone());
            MenuItem::new(lane.name.clone(), move |ws: &mut Workspace, _, cx| ws.move_to_lane(&tid, &lid, cx))
        })
        .collect();
    let kinds = parts::KINDS
        .iter()
        .map(|&kind| {
            let tid = tid.clone();
            MenuItem::new(parts::kind_title(kind), move |ws: &mut Workspace, _, cx| {
                ws.edit_task(&tid, |t| t.kind = kind, cx);
            })
        })
        .collect();
    let prios = parts::PRIOS
        .iter()
        .map(|&priority| {
            let tid = tid.clone();
            MenuItem::new(parts::prio_title(priority), move |ws: &mut Workspace, _, cx| {
                ws.edit_task(&tid, |t| t.priority = priority, cx);
            })
        })
        .collect();
    let mut modules = vec![{
        let tid = tid.clone();
        MenuItem::new("None", move |ws: &mut Workspace, _, cx| {
            ws.edit_task(&tid, |t| t.module_id = None, cx);
        })
    }];
    for module in &workspace.modules {
        let (tid, mid) = (tid.clone(), module.id.clone());
        modules.push(MenuItem::new(module.name.clone(), move |ws: &mut Workspace, _, cx| {
            ws.edit_task(&tid, |t| t.module_id = Some(mid.clone()), cx);
        }));
    }
    let module_name = workspace
        .modules
        .iter()
        .find(|m| Some(&m.id) == task.module_id.as_ref())
        .map(|m| m.name.clone())
        .unwrap_or_else(|| "None".to_string());

    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(prop(
            "half",
            "Status",
            choice("panel-status", lane_name, lanes, palette, !workspace.blocked(), cx),
            palette,
        ))
        .child(prop(
            "grid",
            "Type",
            choice("panel-kind", parts::kind_title(task.kind), kinds, palette, !workspace.blocked(), cx),
            palette,
        ))
        .child(prop(
            "alert",
            "Priority",
            choice("panel-priority", parts::prio_title(task.priority), prios, palette, !workspace.blocked(), cx),
            palette,
        ))
        .child(prop("tag", "Labels", labels(workspace, panel, task, palette, cx), palette))
        .child(prop(
            "calendar",
            "Due date",
            div().id("panel-due").w(px(150.0)).child(Input::new(&panel.due).small()).test_support(),
            palette,
        ))
        .child(prop(
            "cube",
            "Module",
            choice("panel-module", module_name, modules, palette, !workspace.blocked(), cx),
            palette,
        ))
        .text_color(fg.rgba())
}

/// Chip label yang terpasang, lalu tombol plus dengan popover checkbox per label.
fn labels(
    workspace: &Workspace,
    panel: &TaskPanel,
    task: &TaskItem,
    palette: &Palette,
    cx: &mut Context<Workspace>,
) -> Div {
    let fg = palette.sidebar_fg;
    let dark = palette.dark;
    let mut chips = div().flex().flex_wrap().justify_end().gap(px(4.0)).max_w(px(200.0));
    for label in workspace.labels.iter().filter(|l| task.label_ids.contains(&l.id)) {
        chips = chips.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(20.0))
                .px(px(6.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(palette.border)
                .text_size(px(11.0))
                .text_color(fg.alpha(0.75))
                .child(div().size(px(7.0)).flex_none().rounded_full().bg(parts::color(&label.color, dark).rgba()))
                .child(label.name.clone()),
        );
    }
    let checked = panel.labels_draft.clone().unwrap_or_else(|| task.label_ids.clone());
    let all = workspace.labels.clone();
    let weak = cx.weak_entity();
    let popover = Popover::new("panel-labels-popover")
        .anchor(Anchor::TopRight)
        .on_open_change(cx.listener(|this, open: &bool, window, cx| {
            if !*open {
                this.commit_labels(cx);
                window.focus(&this.focus, cx);
            }
        }))
        .trigger(
            Button::new("panel-labels")
                .tab_stop(!workspace.blocked())
                .icon(Icon::empty().path(assets::ui_path("plus")).text_color(fg.rgba()))
                .small(),
        )
        .content(move |_, _, _| {
            let mut list = div()
                .id("panel-labels-list")
                .w(px(220.0))
                .max_h(px(420.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(4.0));
            if all.is_empty() {
                list = list.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(fg.alpha(0.6))
                        .child("No labels yet. Add them on the Labels page."),
                );
            }
            for label in all.iter() {
                let lid = label.id.clone();
                let weak = weak.clone();
                list = list.child(
                    Checkbox::new(SharedString::from(format!("panel-label-{}", label.id)))
                        .label(label.name.clone())
                        .checked(checked.contains(&label.id))
                        .on_click(move |on, _, cx| {
                            let on = *on;
                            weak.update(cx, |ws, cx| ws.toggle_label(&lid, on, cx)).ok();
                        }),
                );
            }
            list.test_support()
        });
    div().flex().items_center().gap(px(4.0)).child(chips).child(popover)
}
