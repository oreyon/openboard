//! State window satu `Entity` dan layout-nya: sidebar 240 px di kiri (`sidebar.rs`), kartu halaman di kanan (`pages`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;

use openboard_core::{
    CoreError, Lane, Module, Pin, PinKind, Project, ProjectStore, TaskChange, TaskItem, TaskLabel, TaskStatus,
};

use crate::dates::Clock;
use crate::dialogs::{self, Dialog};
use crate::env::{self, Appearance, Options};
use crate::pages;
use crate::settings::Settings;
use crate::sidebar;
use crate::state::{Filter, View};
use crate::theme::{self, Palette, Rgb};

pub struct Workspace {
    pub store: Arc<ProjectStore>,
    pub projects: Vec<Project>,
    /// Id project yang tampil.
    pub pid: String,
    pub view: View,
    /// Work items sebagai List, bukan Kanban.
    pub list: bool,
    pub filter: Filter,
    /// Id task yang terbuka di panel.
    pub selected: Option<String>,
    pub lanes: Vec<Lane>,
    /// Task project yang tampil.
    pub tasks: Vec<TaskItem>,
    /// Task semua project (untuk Home): `project_id -> tasks`.
    pub all_tasks: HashMap<String, Vec<TaskItem>>,
    /// Task archived project yang tampil.
    pub archived: Vec<TaskItem>,
    pub labels: Vec<TaskLabel>,
    pub modules: Vec<Module>,
    pub pins: Vec<Pin>,
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    /// Pesan error store terakhir; tampil sebagai dialog sampai ditutup.
    pub error: Option<String>,
    /// Isi `error` yang bukan kegagalan (hasil import): tampil tanpa icon alert.
    pub notice: Option<String>,
    /// Dari `Options::store`.
    pub store_path: Option<PathBuf>,
    /// Prompt atau konfirmasi yang sedang terbuka.
    pub dialog: Option<Dialog>,
    /// Icon picker atau editor tema; di atas dialog, di bawah error.
    pub picker: Option<crate::pickers::Picker>,
    /// Draft editor tema yang sedang tampil di window; `None` saat editor tertutup.
    pub preview: Option<Project>,
    pub clock: Clock,
    /// `PRAGMA data_version` saat terakhir reload; berubah hanya bila koneksi lain menulis.
    version: i64,
    appearance: Appearance,
    /// `OPENBOARD_APPEARANCE` bila diisi; mengalahkan settings dan tidak ikut disimpan.
    appearance_override: Option<Appearance>,
    reload_log: Option<PathBuf>,
    /// Polling baru saja reload; frame berikutnya dicatat di `reload_log`.
    polled: bool,
    font_family: SharedString,
    /// Bounds card per lane dari prepaint terakhir, urut seperti di layar: `lane_id -> [(task_id, bounds)]`.
    pub card_bounds: CardBounds,
    /// Field "New task" yang sedang terbuka; paling banyak satu.
    pub new_task: Option<NewTask>,
    /// Panel task terbuka; dibuat di awal render (`panel::sync_panel`).
    pub panel: Option<crate::panel::TaskPanel>,
    /// Tab History di panel task.
    pub history_tab: bool,
    /// Riwayat task terpilih, terbaru dulu; dibaca di `reload` dan saat task dipilih.
    pub history: Vec<TaskChange>,
    /// Fokuskan notes saat panel berikutnya dibuat (`OPENBOARD_TASK=OB-7/notes`).
    pub focus_notes: bool,
    /// Focus handle root: Escape sampai ke sini saat tidak ada field yang fokus.
    pub focus: FocusHandle,
    /// Focus handle dialog error; error yang tampil selalu memegang fokus.
    pub error_focus: FocusHandle,
    /// Penahan Tab per lapis (`focus_trap`), supaya fokus tidak keluar ke belakang lapis.
    pub dialog_trap: FocusHandle,
    pub picker_trap: FocusHandle,
    pub error_trap: FocusHandle,
    /// Scroll handle per container, untuk menggulir elemen fokus ke layar (`parts::reveal_in`).
    pub(crate) scrolls: RefCell<HashMap<SharedString, ScrollHandle>>,
    /// Lapis di atas halaman baru tertutup: render berikutnya mengembalikan fokus ke lapis
    /// teratas yang tersisa, atau ke `focus`.
    pub refocus: bool,
    /// `Workspace::compact` pada render terakhir, untuk halaman yang tidak menerima `Window`.
    pub compact: bool,
    /// Jarak swipe horizontal di sidebar yang terkumpul (`shortcuts::swipe_sidebar`).
    pub swipe: f32,
    /// Mode gelap dan accent yang terakhir diterapkan ke `Theme` gpui-component.
    applied_theme: Option<(bool, String)>,
    grain: crate::grain::GrainCache,
    _appearance_observer: Subscription,
    _poll: Option<Task<()>>,
}

pub type CardBounds = Rc<RefCell<HashMap<String, Vec<(String, Bounds<Pixels>)>>>>;

pub struct NewTask {
    pub lane_id: String,
    /// Dibuka dari tombol plus di header lane: task baru masuk paling atas.
    pub at_top: bool,
    pub state: Entity<InputState>,
    _subscription: Subscription,
}

/// Nilai yang dibawa saat card di-drag.
#[derive(Clone)]
pub struct DraggedCard {
    pub id: String,
    pub title: String,
}

impl Workspace {
    pub fn new(
        store: Arc<ProjectStore>,
        options: Options,
        font_family: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Ikut sistem saat sistem berubah; yang dipaksa lewat env tidak terpengaruh.
        let observer = cx.observe_window_appearance(window, |this, window, cx| {
            this.sync_theme(window, cx);
            cx.notify();
        });
        let settings = Settings::load(options.settings_path.as_deref());
        #[cfg(all(target_os = "linux", not(test)))]
        crate::assets::ensure_launcher_icon(&settings.icon);
        let appearance = options.appearance.unwrap_or(Appearance::from_setting(settings.appearance));
        let mut workspace = Workspace {
            store,
            projects: Vec::new(),
            pid: settings.project.clone(),
            view: options.view.unwrap_or_default(),
            list: options.list.unwrap_or(settings.list),
            filter: Filter::default(),
            selected: None,
            lanes: Vec::new(),
            tasks: Vec::new(),
            all_tasks: HashMap::new(),
            archived: Vec::new(),
            labels: Vec::new(),
            modules: Vec::new(),
            pins: Vec::new(),
            settings,
            settings_path: options.settings_path,
            error: None,
            notice: None,
            store_path: options.store,
            dialog: None,
            picker: None,
            preview: None,
            clock: Clock::new(options.today),
            version: 0,
            appearance,
            appearance_override: options.appearance,
            reload_log: options.reload_log,
            polled: false,
            font_family,
            card_bounds: CardBounds::default(),
            new_task: None,
            panel: None,
            history_tab: false,
            history: Vec::new(),
            focus_notes: false,
            focus: cx.focus_handle(),
            error_focus: cx.focus_handle(),
            dialog_trap: cx.focus_handle(),
            picker_trap: cx.focus_handle(),
            error_trap: cx.focus_handle(),
            scrolls: Default::default(),
            refocus: false,
            compact: false,
            swipe: 0.0,
            applied_theme: None,
            grain: Default::default(),
            _appearance_observer: observer,
            _poll: None,
        };
        // Elemen yang fokus tidak dirender lagi (mis. Enter di kartu project Home): tanpa ini
        // shortcut mati sampai ada klik.
        cx.on_focus_lost(window, |this, _, cx| {
            this.refocus = true;
            cx.notify();
        })
        .detach();
        workspace.sync_theme(window, cx);
        workspace.reload();
        if let Some(key) = &options.project_key
            && let Some(project) = workspace.projects.iter().find(|p| p.key.eq_ignore_ascii_case(key))
            && project.id != workspace.pid
        {
            workspace.pid = project.id.clone();
            workspace.reload();
        }
        if let Some(spec) = options.task.as_deref().and_then(crate::panel::TaskSpec::parse) {
            workspace.open_spec(&spec);
        }
        // Ditunda sampai entity jadi; dibuka sekali, polling tidak membukanya lagi.
        if let Some(open) = options.open {
            cx.defer_in(window, move |this, window, cx| this.open_at_start(open, window, cx));
        }
        // Window ditutup: title dan notes yang belum tersimpan ditulis dulu.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |workspace, cx| workspace.flush_panel(cx)).ok();
            true
        });
        workspace
    }

    /// Baca ulang semua dari store, sama dengan `App::reload` di app GTK. Render tidak
    /// pernah query store, jadi semua yang dibutuhkan halaman dibaca di sini.
    pub fn reload(&mut self) {
        fn read<T: Default>(error: &mut Option<String>, what: &str, result: Result<T, CoreError>) -> T {
            result.unwrap_or_else(|e| {
                error.get_or_insert(format!("Couldn't read {what}: {e}"));
                T::default()
            })
        }
        // Versi dibaca sebelum query lain: tulisan yang masuk di tengah reload terlihat
        // sebagai versi baru oleh polling berikutnya, bukan dianggap sudah terbaca.
        self.version = self.store.data_version().unwrap_or(0);
        let mut first_error: Option<String> = None;
        let e = &mut first_error;
        self.projects = read(e, "projects", self.store.projects(false));
        if !self.projects.iter().any(|p| p.id == self.pid) {
            self.pid = self.projects.first().map(|p| p.id.clone()).unwrap_or_default();
        }
        let pid = self.pid.clone();
        let mut all_tasks = HashMap::new();
        for project in &self.projects {
            let tasks: Vec<TaskItem> = read(e, "work items", self.store.tasks(project.id.clone()));
            all_tasks.insert(project.id.clone(), tasks);
        }
        self.all_tasks = all_tasks;
        self.tasks = self.all_tasks.get(&pid).cloned().unwrap_or_default();
        self.lanes = read(e, "lanes", self.store.lanes(pid.clone()));
        self.labels = read(e, "labels", self.store.labels(pid.clone()));
        self.modules = read(e, "modules", self.store.modules(pid.clone()));
        self.pins = read(e, "pins", self.store.pins(pid.clone()));
        self.archived = read(e, "archived work items", self.store.archived_tasks(pid));
        if let Some(id) = &self.selected
            && !self.tasks.iter().any(|t| &t.id == id)
        {
            self.selected = None;
        }
        self.load_history();
        if first_error.is_some() {
            self.error = first_error;
        }
    }

    /// Satu-satunya jalan menulis ke store: sukses berarti reload, gagal berarti pesan error.
    /// Sukses tidak menutup error yang tampil; error hanya hilang lewat `close_error` atau
    /// diganti error baru.
    pub fn act<T>(&mut self, result: Result<T, CoreError>, cx: &mut Context<Self>) -> Option<T> {
        let value = result.map_err(|error| self.error = Some(error.to_string())).ok();
        self.reload();
        cx.notify();
        value
    }

    pub fn save_settings(&mut self) {
        self.settings.project = self.pid.clone();
        self.settings.save(self.settings_path.as_deref());
    }

    /// Appearance di Settings; tidak berlaku selama `OPENBOARD_APPEARANCE` diisi.
    pub fn set_appearance(&mut self, value: u8, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.appearance = value;
        self.appearance = self.appearance_override.unwrap_or(Appearance::from_setting(value));
        self.save_settings();
        self.sync_theme(window, cx);
        cx.notify();
    }

    /// Accent di Settings: token sistem atau `system` (blue).
    pub fn set_accent(&mut self, accent: String, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.accent = accent;
        self.save_settings();
        self.sync_theme(window, cx);
        cx.notify();
    }

    /// Samakan `Theme` gpui-component (input, menu, dialog) dengan light/dark dan accent app.
    /// `Theme::change` me-refresh semua window, jadi hanya dipanggil saat nilainya berubah,
    /// tidak pernah dari render.
    fn sync_theme(&mut self, window: &mut Window, cx: &mut App) {
        let dark = self.is_dark(window);
        let wanted = (dark, self.settings.accent.clone());
        if self.applied_theme.as_ref() == Some(&wanted) {
            return;
        }
        let font = self.font_family.clone();
        let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
        Theme::change(mode, Some(window), cx);
        let accent = theme::accent(&wanted.1, dark);
        Theme::update(cx, |t| {
            t.primary = accent.rgba().into();
            t.primary_hover = accent.mix(Rgb::gray(if dark { 1.0 } else { 0.0 }), 0.1).rgba().into();
            t.primary_active = accent.mix(Rgb::gray(if dark { 1.0 } else { 0.0 }), 0.2).rgba().into();
            t.primary_foreground = Rgb::gray(1.0).rgba().into();
            t.ring = accent.rgba().into();
            t.font_family = font;
        });
        self.applied_theme = Some(wanted);
    }

    pub fn go(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        self.filter = Filter::default();
        cx.notify();
    }

    pub fn open_project(&mut self, pid: String, cx: &mut Context<Self>) {
        if self.pid != pid {
            self.flush_panel(cx);
            self.pid = pid;
            self.selected = None;
            self.filter = Filter::default();
            self.reload();
        }
        if matches!(self.view, View::Archived | View::Home) {
            self.view = View::Items;
        }
        self.save_settings();
        cx.notify();
    }

    pub fn select(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if id != self.selected {
            self.flush_panel(cx);
        }
        self.selected = id;
        self.load_history();
        cx.notify();
    }

    /// Isi `history` untuk task terpilih; kosong bila tidak ada.
    pub fn load_history(&mut self) {
        self.history = match &self.selected {
            Some(id) => self.store.task_history(id.clone()).unwrap_or_default(),
            None => Vec::new(),
        };
    }

    /// Tampilkan work item dari project mana pun di board-nya.
    pub fn open_task(&mut self, task: &TaskItem, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        self.pid = task.project_id.clone();
        self.view = View::Items;
        self.filter = Filter::default();
        self.selected = Some(task.id.clone());
        self.reload();
        self.save_settings();
        cx.notify();
    }

    /// Tampilkan board dengan `filter` aktif.
    pub fn show_items(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.view = View::Items;
        self.filter = filter;
        cx.notify();
    }

    pub fn toggle_pin(&mut self, kind: PinKind, id: &str, pinned: bool, cx: &mut Context<Self>) {
        if pinned {
            self.act(self.store.unpin_item(kind, id.to_string()), cx);
        } else {
            self.act(self.store.pin_item(kind, id.to_string()).map(|_| ()), cx);
        }
    }

    /// Filter dari menu Filters: berlaku langsung, tidak disimpan.
    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        if self.filter != filter {
            self.filter = filter;
            cx.notify();
        }
    }

    /// Ubah settings tampilan (menu Display), simpan, dan gambar ulang.
    pub fn set_display(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings != before {
            self.save_settings();
            cx.notify();
        }
    }

    pub fn set_list(&mut self, list: bool, cx: &mut Context<Self>) {
        self.list = list;
        self.settings.list = list;
        self.save_settings();
        cx.notify();
    }

    /// Card di lane yang tampil: lolos filter, dan untuk lane Done hanya yang selesai dalam
    /// `settings.done` hari terakhir (0 menampilkan semua).
    pub fn shown(&self, lane: &Lane) -> Vec<&TaskItem> {
        let days = self.settings.done;
        let cutoff =
            (lane.status == TaskStatus::Done && days > 0).then(|| self.clock.now_ms() - days * 24 * 60 * 60 * 1000);
        self.tasks
            .iter()
            .filter(|t| t.lane_id == lane.id && self.filter.matches(t))
            .filter(|t| cutoff.is_none_or(|cutoff| t.completed_at.is_none_or(|at| at >= cutoff)))
            .collect()
    }

    /// Cek `data_version` tiap detik. Polling ini sengaja ada (app Mac dan GTK juga begitu),
    /// supaya CPU idle yang diukur jujur. Backup harian dicek saat mulai lalu tiap jam.
    pub fn start_polling(&mut self, cx: &mut Context<Self>) {
        self.back_up(cx);
        self._poll = Some(cx.spawn(async move |this, cx| {
            for round in 1u64.. {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |workspace, cx| {
                    workspace.poll(cx);
                    if round % 3600 == 0 {
                        workspace.back_up(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// Koneksi lain (agent) menulis sejak reload terakhir.
    pub fn store_changed(&self) -> bool {
        self.store.data_version().is_ok_and(|version| version != self.version)
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let version = self.store.data_version().unwrap_or(self.version);
        if version != self.version {
            self.reload();
            self.polled = true;
            cx.notify();
        }
    }

    /// Card dijatuhkan di lane: posisinya sebelum card pertama yang titik tengahnya di bawah
    /// pointer, dihitung tanpa card yang di-drag. Dengan filter aktif card yang tampil hanya
    /// sebagian lane, jadi index dihitung di lane utuh seperti app GTK.
    pub fn drop_card(&mut self, card: &DraggedCard, lane_id: &str, pointer_y: Pixels, cx: &mut Context<Self>) {
        let next = self.card_bounds.borrow().get(lane_id).and_then(|cards| {
            cards
                .iter()
                .filter(|(id, _)| *id != card.id)
                .find(|(_, bounds)| bounds.center().y >= pointer_y)
                .map(|(id, _)| id.clone())
        });
        let whole: Vec<&String> =
            self.tasks.iter().filter(|t| t.lane_id == lane_id && t.id != card.id).map(|t| &t.id).collect();
        let index = match next {
            Some(next) => whole.iter().position(|id| **id == next).unwrap_or(whole.len()),
            None => whole.len(),
        };
        self.act(self.store.move_task(card.id.clone(), lane_id.to_string(), index as u32), cx);
    }

    /// Buka field "New task" di bawah lane dan fokuskan.
    pub fn open_new_task(&mut self, lane_id: String, at_top: bool, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| InputState::new(window, cx).placeholder("Task title"));
        state.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.submit_new_task(window, cx),
            InputEvent::Blur => this.close_new_task(cx),
            _ => {}
        });
        self.new_task = Some(NewTask { lane_id, at_top, state, _subscription: subscription });
        cx.notify();
    }

    /// Enter: simpan judul yang tidak kosong lalu kosongkan field. Enter yang datang saat
    /// masih ada marked text milik IME tidak membuat task.
    pub fn submit_new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(new_task) = &self.new_task else { return };
        let state = new_task.state.clone();
        if state.read(cx).is_composing() {
            return;
        }
        let title = state.read(cx).value().trim().to_string();
        if title.is_empty() {
            return;
        }
        let (lane_id, at_top) = (new_task.lane_id.clone(), new_task.at_top);
        if self.act(self.store.create_task(lane_id, title, at_top), cx).is_some() {
            state.update(cx, |state, cx| state.clean(window, cx));
        }
    }

    /// Escape atau blur. Aman dipanggil berkali-kali.
    pub fn close_new_task(&mut self, cx: &mut Context<Self>) {
        if self.new_task.take().is_some() {
            cx.notify();
        }
    }

    pub fn project(&self) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == self.pid)
    }

    pub fn is_dark(&self, window: &Window) -> bool {
        match self.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        }
    }

    /// Fokus tidak pernah hilang: error yang tampil memegangnya; lapis yang baru tertutup atau
    /// elemen fokus yang hilang mengembalikannya ke dialog yang tersisa, lalu ke root.
    fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.error.is_some() {
            self.refocus = false;
            if !self.error_focus.is_focused(window) {
                window.focus(&self.error_focus, cx);
            }
            return;
        }
        if !std::mem::take(&mut self.refocus) && window.focused(cx).is_some() {
            return;
        }
        let layer = self.picker.as_ref().map(|p| p.focus_handle(cx));
        match layer.or_else(|| self.dialog.as_ref().map(|d| d.focus_handle(cx))) {
            Some(handle) => {
                if !handle.contains_focused(window, cx) {
                    window.focus(&handle, cx);
                }
            }
            None => window.focus(&self.focus, cx),
        }
    }

    /// Window sempit (< 1100 px, setengah layar saat tiled): sidebar memberi tempat ke panel task.
    pub fn compact(window: &Window) -> bool {
        window.viewport_size().width < px(1100.0)
    }

    /// Sidebar tampil kecuali dimatikan di Settings, atau window compact dengan panel task terbuka.
    pub fn sidebar_shown(&self, window: &Window) -> bool {
        self.settings.sidebar && !(Self::compact(window) && self.selected.is_some())
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_panel(window, cx);
        self.settle_focus(window, cx);
        self.compact = Self::compact(window);
        // Frame yang menampilkan hasil reload dari polling: dicatat untuk mengukur jeda agent ke layar.
        // Ditulis langsung di render, bukan `on_next_frame`, supaya test headless ikut menguji.
        if std::mem::take(&mut self.polled)
            && let Some(path) = &self.reload_log
        {
            env::append_reload_log(path);
        }
        let dark = self.is_dark(window);
        // Preview editor tema berlaku untuk project yang tampil, atau project baru (id kosong).
        let preview = self.preview.as_ref().filter(|p| p.id.is_empty() || p.id == self.pid);
        let mut palette = Palette::new(preview.or(self.project()), dark);
        palette.accent = theme::accent(&self.settings.accent, dark);
        let sidebar = self.sidebar_shown(window).then(|| sidebar::sidebar(self, &palette, cx));
        // Halaman tidak `h_full`: margin vertikal ditambah `h_full` membuat bawahnya terpotong;
        // tinggi datang dari stretch di flex row.
        let window_grain = self.grain.tile(palette.side_dark, palette.window_grain).map(crate::grain::layer);
        let page_grain = self.grain.tile(palette.dark, palette.page_grain).map(crate::grain::layer);
        let page = div()
            .relative()
            .flex_1()
            .min_w(px(0.0))
            .my_2()
            .when(self.panel.is_none(), |d| d.mr_2())
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .bg(palette.page_background())
            .border_1()
            .border_color(palette.border)
            .text_color(palette.page_fg.rgba())
            .children(page_grain)
            .child(pages::page(self, &palette, cx));
        // Sidebar disembunyikan: halaman diberi margin kiri 8 px (`.ob-page.ob-full`).
        let page = if sidebar.is_none() { page.ml_2() } else { page };
        let task_panel = crate::panel::panel(self, &palette, window, cx);
        let root = div()
            .key_context(crate::panel::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &crate::panel::ClosePanel, _, cx| this.close_panel(cx)));
        crate::shortcuts::handlers(root, cx)
            .flex()
            .size_full()
            .font_family(self.font_family.clone())
            .text_size(px(13.0))
            .bg(palette.window_background())
            .relative()
            .children(window_grain)
            .children(sidebar)
            .child(page)
            .children(task_panel)
            .children(dialogs::overlays(self, &palette, window.viewport_size(), cx))
    }
}
