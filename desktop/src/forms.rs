//! Form di atas window: New work item. Form memegang draft sendiri; store baru ditulis saat
//! Create lewat `Workspace::act`. Port dari `new_task` di `linux/src/dialogs.rs`.

use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use openboard_core::{Priority, TaskItem, TaskKind, TaskStatus};

use crate::dialogs::Dialog;
use crate::menu::MenuItem;
use crate::notes::NotesEditor;
use crate::panel;
use crate::parts;
use crate::theme::{Palette, Rgb};
use crate::workspace::Workspace;

/// Draft form New work item.
pub struct TaskForm {
    pub title: Entity<InputState>,
    pub notes: Entity<NotesEditor>,
    pub due: Entity<InputState>,
    pub lane: String,
    pub kind: TaskKind,
    pub priority: Priority,
    pub module: Option<String>,
    _subscription: Subscription,
}

impl Workspace {
    /// Buka form New work item. Lane awal: `lane` bila ada di project, lalu lane To Do
    /// pertama, lalu lane pertama. Tanpa lane (belum ada project) yang tampil error.
    pub fn new_item(&mut self, lane: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.lanes.is_empty() {
            self.show_error("Create a project first.", cx);
            return;
        }
        self.flush_panel(cx);
        let lane = lane
            .filter(|id| self.lanes.iter().any(|l| &l.id == id))
            .or_else(|| self.lanes.iter().find(|l| l.status == TaskStatus::Todo).map(|l| l.id.clone()))
            .unwrap_or_else(|| self.lanes[0].id.clone());
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title"));
        let notes = cx.new(|cx| NotesEditor::new("", window, cx));
        let due = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD"));
        title.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&title, window, |this, state, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event
                && !state.read(cx).is_composing()
            {
                this.submit_task_form(window, cx);
            }
        });
        self.set_dialog(Some(Dialog::NewTask(Box::new(TaskForm {
            title,
            notes,
            due,
            lane,
            kind: parts::KINDS[0],
            priority: parts::PRIOS[parts::PRIOS.len() - 1],
            module: None,
            _subscription: subscription,
        }))));
        cx.notify();
    }

    /// Create: buat task di lane terpilih, lalu tulis detail lain bila ada, lalu buka di panel.
    /// Title ditolak: error tampil dan form tetap terbuka. Detail ditolak (tanggal salah): task
    /// tetap ada dan terbuka, error tampil.
    pub fn submit_task_form(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::NewTask(form)) = &self.dialog else { return };
        let title = form.title.read(cx);
        if title.is_composing() {
            return;
        }
        let title = title.value().to_string();
        let notes = form.notes.read(cx).text().to_string();
        let due = form.due.read(cx).value().trim().to_string();
        let (lane, kind, priority, module) = (form.lane.clone(), form.kind, form.priority, form.module.clone());
        let Some(created) = self.act(self.store.create_task(lane, title, false), cx) else { return };
        self.dialog = None;
        let edited = TaskItem {
            notes,
            kind,
            priority,
            module_id: module,
            due_date: (!due.is_empty()).then_some(due),
            ..created.clone()
        };
        if edited != created {
            self.act(self.store.update_task(edited), cx);
        }
        self.open_task(&created, cx);
        self.refocus = true;
        cx.notify();
    }

    /// Ubah draft form yang terbuka; dipakai aksi menu pilihan.
    fn edit_form(&mut self, change: impl FnOnce(&mut TaskForm), cx: &mut Context<Self>) {
        if let Some(Dialog::NewTask(form)) = &mut self.dialog {
            change(form);
            cx.notify();
        }
    }
}

/// Satu baris form: label redup selebar 90 px, lalu isinya.
pub fn field(title: &'static str, value: impl IntoElement, fg: Rgb) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().w(px(90.0)).flex_none().text_color(fg.alpha(0.6)).child(title))
        .child(value)
}

/// Isi form New work item, tanpa pembungkus dialog.
pub fn task_form(workspace: &Workspace, form: &TaskForm, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let fg = palette.page_fg;
    let choice = |id: &'static str, label: String, items: Vec<MenuItem>, cx: &mut Context<Workspace>| {
        panel::choice_with(id, label.into(), items, fg, palette.border, true, cx)
    };

    let lane_name = workspace.lanes.iter().find(|l| l.id == form.lane).map(|l| l.name.clone()).unwrap_or_default();
    let lanes = workspace
        .lanes
        .iter()
        .map(|lane| {
            let id = lane.id.clone();
            MenuItem::new(lane.name.clone(), move |ws: &mut Workspace, _, cx| ws.edit_form(|f| f.lane = id.clone(), cx))
        })
        .collect();
    let kinds = parts::KINDS
        .iter()
        .map(|&kind| {
            MenuItem::new(parts::kind_title(kind), move |ws: &mut Workspace, _, cx| ws.edit_form(|f| f.kind = kind, cx))
        })
        .collect();
    let prios = parts::PRIOS
        .iter()
        .map(|&priority| {
            MenuItem::new(parts::prio_title(priority), move |ws: &mut Workspace, _, cx| {
                ws.edit_form(|f| f.priority = priority, cx)
            })
        })
        .collect();
    let mut modules =
        vec![MenuItem::new("None", move |ws: &mut Workspace, _, cx| ws.edit_form(|f| f.module = None, cx))];
    for module in &workspace.modules {
        let id = module.id.clone();
        modules.push(MenuItem::new(module.name.clone(), move |ws: &mut Workspace, _, cx| {
            ws.edit_form(|f| f.module = Some(id.clone()), cx)
        }));
    }
    let module_name = workspace
        .modules
        .iter()
        .find(|m| Some(&m.id) == form.module.as_ref())
        .map(|m| m.name.clone())
        .unwrap_or_else(|| "None".to_string());

    let notes = div()
        .id("form-notes")
        .h(px(110.0))
        .p_2()
        .rounded(px(6.0))
        .border_1()
        .border_color(palette.border)
        .overflow_y_scroll()
        .child(form.notes.clone())
        .test_support();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).mb_1().child("New work item"))
        .child(div().id("form-title").child(Input::new(&form.title)).test_support())
        .child(notes)
        .child(field("Status", choice("form-status", lane_name, lanes, cx), fg))
        .child(field("Type", choice("form-kind", parts::kind_title(form.kind).to_string(), kinds, cx), fg))
        .child(field("Priority", choice("form-priority", parts::prio_title(form.priority).to_string(), prios, cx), fg))
        .child(field("Module", choice("form-module", module_name, modules, cx), fg))
        .child(field(
            "Due date",
            div().id("form-due").w(px(150.0)).child(Input::new(&form.due).small()).test_support(),
            fg,
        ))
}
