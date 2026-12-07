//! Shortcut window yang tidak butuh dialog, sama dengan `linux/src/main.rs` (key controller
//! capture phase). Binding di context root `Workspace`, plus salinan di dalam `Input` supaya
//! shortcut app menang atas binding field (gpui-base memakai `ctrl-[` dan `ctrl-]`).

use gpui_kit::*;

use crate::env::Open;
use crate::panel::CONTEXT;
use crate::pickers::IconTarget;
use crate::state::View;
use crate::theme_editor::ThemeTarget;
use crate::workspace::Workspace;

actions!(
    shortcuts,
    [
        GoHome,
        ToggleSidebar,
        MoveNext,
        MovePrev,
        DoneSelected,
        NewItem,
        NewProjectForm,
        ExportAll,
        ImportFile,
        OpenSettings,
        OpenPalette,
        Project1,
        Project2,
        Project3,
        Project4,
        Project5,
        Project6,
        Project7,
        Project8,
        Project9
    ]
);

/// Context tempat binding dipasang: root, lalu field di bawahnya. Binding konteks terdalam
/// menang, dan untuk kedalaman sama yang didaftarkan belakangan; jadi `init` harus dipanggil
/// setelah `gpui_kit::init`.
const CONTEXTS: [&str; 2] = [CONTEXT, "OpenBoardWorkspace > Input"];

pub fn init(cx: &mut App) {
    for context in CONTEXTS {
        let c = Some(context);
        cx.bind_keys([
            KeyBinding::new("ctrl-0", GoHome, c),
            KeyBinding::new("ctrl-s", ToggleSidebar, c),
            KeyBinding::new("ctrl-]", MoveNext, c),
            KeyBinding::new("ctrl-[", MovePrev, c),
            KeyBinding::new("ctrl-enter", DoneSelected, c),
            KeyBinding::new("ctrl-n", NewItem, c),
            KeyBinding::new("ctrl-shift-n", NewProjectForm, c),
            KeyBinding::new("ctrl-shift-e", ExportAll, c),
            KeyBinding::new("ctrl-shift-i", ImportFile, c),
            KeyBinding::new("ctrl-,", OpenSettings, c),
            KeyBinding::new("ctrl-k", OpenPalette, c),
            KeyBinding::new("alt-1", Project1, c),
            KeyBinding::new("alt-2", Project2, c),
            KeyBinding::new("alt-3", Project3, c),
            KeyBinding::new("alt-4", Project4, c),
            KeyBinding::new("alt-5", Project5, c),
            KeyBinding::new("alt-6", Project6, c),
            KeyBinding::new("alt-7", Project7, c),
            KeyBinding::new("alt-8", Project8, c),
            KeyBinding::new("alt-9", Project9, c),
        ]);
    }
}

/// Pasang handler semua shortcut di div root `Workspace`. Tiap handler diam selama ada
/// dialog atau error di atas window (`Workspace::blocked`).
pub fn handlers(root: Div, cx: &mut Context<Workspace>) -> Div {
    fn on<A: Action>(
        root: Div,
        cx: &mut Context<Workspace>,
        run: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static,
    ) -> Div {
        root.on_action(cx.listener(move |this, _: &A, _, cx| {
            if !this.blocked() {
                run(this, cx);
            }
        }))
    }
    let root = on::<GoHome>(root, cx, |w, cx| w.go(View::Home, cx));
    let root = on::<ToggleSidebar>(root, cx, |w, cx| w.toggle_sidebar(cx));
    let root = on::<MoveNext>(root, cx, |w, cx| w.move_selected(1, cx));
    let root = on::<MovePrev>(root, cx, |w, cx| w.move_selected(-1, cx));
    let root = on::<DoneSelected>(root, cx, |w, cx| w.done_selected(cx));
    // Form butuh window untuk field-nya, jadi tidak lewat `on`.
    let root = root.on_action(cx.listener(|this, _: &NewItem, window, cx| {
        if !this.blocked() {
            this.new_item(None, window, cx);
        }
    }));
    let root = root.on_action(cx.listener(|this, _: &NewProjectForm, window, cx| {
        if !this.blocked() {
            this.open_project_form(None, window, cx);
        }
    }));
    let root = root.on_action(cx.listener(|this, _: &ExportAll, window, cx| {
        if !this.blocked() {
            this.export(None, window, cx);
        }
    }));
    let root = root.on_action(cx.listener(|this, _: &ImportFile, window, cx| {
        if !this.blocked() {
            this.import(window, cx);
        }
    }));
    let root = root.on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
        if !this.blocked() {
            this.open_settings(window, cx);
        }
    }));
    let root = root.on_action(cx.listener(|this, _: &OpenPalette, window, cx| {
        if !this.blocked() {
            this.open_palette(window, cx);
        }
    }));
    let root = on::<Project1>(root, cx, |w, cx| w.open_nth_project(0, cx));
    let root = on::<Project2>(root, cx, |w, cx| w.open_nth_project(1, cx));
    let root = on::<Project3>(root, cx, |w, cx| w.open_nth_project(2, cx));
    let root = on::<Project4>(root, cx, |w, cx| w.open_nth_project(3, cx));
    let root = on::<Project5>(root, cx, |w, cx| w.open_nth_project(4, cx));
    let root = on::<Project6>(root, cx, |w, cx| w.open_nth_project(5, cx));
    let root = on::<Project7>(root, cx, |w, cx| w.open_nth_project(6, cx));
    let root = on::<Project8>(root, cx, |w, cx| w.open_nth_project(7, cx));
    on::<Project9>(root, cx, |w, cx| w.open_nth_project(8, cx))
}

impl Workspace {
    /// `OPENBOARD_OPEN`. Picker memakai titik tetap di kanan sidebar: saat start posisi
    /// pointer belum berarti.
    pub fn open_at_start(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        let anchor = point(px(248.0), px(80.0));
        let project = self.project().cloned();
        match open {
            Open::NewTask => self.new_item(None, window, cx),
            Open::NewProject => self.open_project_form(None, window, cx),
            Open::Settings => self.open_settings(window, cx),
            Open::Search => self.open_palette(window, cx),
            Open::Project => {
                if project.is_some() {
                    self.open_project_form(project, window, cx);
                }
            }
            Open::Icon => {
                if let Some(p) = project {
                    self.open_icon_picker(IconTarget::Project(p.id), p.icon, anchor, window, cx);
                }
            }
            Open::Theme => {
                if let Some(p) = project {
                    self.open_theme_editor(ThemeTarget::Project(p.id.clone()), p, anchor, window, cx);
                }
            }
        }
    }

    /// Scroll handle milik container `name`; dibuat saat pertama diminta.
    pub fn scroll(&self, name: impl Into<SharedString>) -> ScrollHandle {
        self.scrolls.borrow_mut().entry(name.into()).or_default().clone()
    }

    /// Ada dialog atau error di atas window: shortcut dan Escape panel menunggu.
    pub fn blocked(&self) -> bool {
        self.dialog.is_some() || self.picker.is_some() || self.error.is_some()
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.settings.sidebar = !self.settings.sidebar;
        self.save_settings();
        cx.notify();
    }

    /// Pindahkan task terpilih `step` lane di board, ke ujung lane itu. Title dan notes yang
    /// belum tersimpan ditulis dulu.
    pub fn move_selected(&mut self, step: i64, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        let target = {
            let Some(task) = self.selected.as_ref().and_then(|id| self.tasks.iter().find(|t| &t.id == id)) else {
                return;
            };
            let Some(at) = self.lanes.iter().position(|l| l.id == task.lane_id) else { return };
            let Some(lane) = usize::try_from(at as i64 + step).ok().and_then(|i| self.lanes.get(i)) else { return };
            let count = self.tasks.iter().filter(|t| t.lane_id == lane.id).count() as u32;
            (task.id.clone(), lane.id.clone(), count)
        };
        self.act(self.store.move_task(target.0, target.1, target.2), cx);
    }

    pub fn done_selected(&mut self, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        if let Some(id) = self.selected.clone() {
            self.act(self.store.set_task_status(id, openboard_core::TaskStatus::Done), cx);
        }
    }

    /// Project `step` langkah dari yang tampil, urut seperti di bar bawah sidebar; untuk swipe.
    pub fn step_project(&mut self, step: i64, cx: &mut Context<Self>) {
        let at = self.projects.iter().position(|p| p.id == self.pid).unwrap_or(0) as i64;
        let pid = usize::try_from(at + step).ok().and_then(|i| self.projects.get(i)).map(|p| p.id.clone());
        if let Some(pid) = pid {
            self.open_project(pid, cx);
        }
    }

    /// Alt+angka: project ke-`index + 1`.
    pub fn open_nth_project(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pid) = self.projects.get(index).map(|p| p.id.clone()) {
            self.open_project(pid, cx);
        }
    }

    /// Swipe dua jari ke samping di sidebar: pindah satu project per swipe. Delta piksel
    /// dijumlah sampai lewat 90 px; NaN menandai swipe yang sudah pindah sampai swipe baru
    /// mulai. Wheel tidak punya awal dan akhir, jadi tiap notch satu project.
    pub fn swipe_sidebar(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if event.touch_phase == TouchPhase::Started {
            self.swipe = 0.0;
        }
        match event.delta {
            ScrollDelta::Pixels(delta) => {
                let dx = f32::from(delta.x);
                if dx == 0.0 {
                    return;
                }
                // Delta GPUI adalah gerak konten: jari ke kiri (project berikutnya) bernilai negatif.
                let total = self.swipe - dx;
                if total.abs() > 90.0 {
                    self.swipe = f32::NAN;
                    self.step_project(total.signum() as i64, cx);
                } else {
                    self.swipe = total;
                }
            }
            ScrollDelta::Lines(delta) => {
                if delta.x != 0.0 {
                    self.step_project(-delta.x.signum() as i64, cx);
                }
            }
        }
    }
}
