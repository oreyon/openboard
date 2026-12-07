//! State window satu `Entity` dan layout-nya: sidebar 240 px di kiri, kartu halaman berisi board di kanan.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use std::path::PathBuf;

use openboard_core::{CoreError, Lane, Module, Pin, PinKind, Project, ProjectStore, TaskItem, TaskLabel, TaskStatus};

use crate::assets;
use crate::board;
use crate::dates::Clock;
use crate::dialogs::{self, Dialog};
use crate::env::{self, Appearance, Options};
use crate::parts;
use crate::settings::Settings;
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
    /// Prompt atau konfirmasi yang sedang terbuka.
    pub dialog: Option<Dialog>,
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
    /// Mode gelap dan accent yang terakhir diterapkan ke `Theme` gpui-component.
    applied_theme: Option<(bool, String)>,
    _appearance_observer: Subscription,
    _poll: Option<Task<()>>,
}

pub type CardBounds = Rc<RefCell<HashMap<String, Vec<(String, Bounds<Pixels>)>>>>;

pub struct NewTask {
    pub lane_id: String,
    pub state: Entity<InputState>,
    _subscription: Subscription,
}

/// Nilai yang dibawa saat card di-drag.
#[derive(Clone)]
pub struct DraggedCard {
    pub id: String,
    pub title: String,
}

#[allow(dead_code)]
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
            dialog: None,
            clock: Clock::new(options.today),
            version: 0,
            appearance,
            appearance_override: options.appearance,
            reload_log: options.reload_log,
            polled: false,
            font_family,
            card_bounds: CardBounds::default(),
            new_task: None,
            applied_theme: None,
            _appearance_observer: observer,
            _poll: None,
        };
        workspace.sync_theme(window, cx);
        workspace.reload();
        if let Some(key) = &options.project_key
            && let Some(project) = workspace.projects.iter().find(|p| p.key.eq_ignore_ascii_case(key))
            && project.id != workspace.pid
        {
            workspace.pid = project.id.clone();
            workspace.reload();
        }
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
        self.version = self.store.data_version().unwrap_or(0);
        if let Some(id) = &self.selected
            && !self.tasks.iter().any(|t| &t.id == id)
        {
            self.selected = None;
        }
        if first_error.is_some() {
            self.error = first_error;
        }
    }

    /// Satu-satunya jalan menulis ke store: sukses berarti reload, gagal berarti pesan error.
    pub fn act<T>(&mut self, result: Result<T, CoreError>, cx: &mut Context<Self>) -> Option<T> {
        let value = match result {
            Ok(value) => {
                self.error = None;
                Some(value)
            }
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        };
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
        self.selected = id;
        cx.notify();
    }

    /// Tampilkan work item dari project mana pun di board-nya.
    pub fn open_task(&mut self, task: &TaskItem, cx: &mut Context<Self>) {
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
    /// supaya CPU idle yang diukur jujur.
    pub fn start_polling(&mut self, cx: &mut Context<Self>) {
        self._poll = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |workspace, cx| workspace.poll(cx)).is_err() {
                    break;
                }
            }
        }));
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
    pub fn open_new_task(&mut self, lane_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| InputState::new(window, cx).placeholder("Task title"));
        state.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => this.submit_new_task(window, cx),
            InputEvent::Blur => this.close_new_task(cx),
            _ => {}
        });
        self.new_task = Some(NewTask { lane_id, state, _subscription: subscription });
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
        let lane_id = new_task.lane_id.clone();
        if self.act(self.store.create_task(lane_id, title, false), cx).is_some() {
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

    fn is_dark(&self, window: &Window) -> bool {
        match self.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        }
    }

    fn sidebar(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let fg = palette.sidebar_fg;
        let dim = fg.alpha(0.6);
        let nav =
            [("home", "Home"), ("grid", "Overview"), ("layers", "Work items"), ("cube", "Modules"), ("tag", "Labels")]
                .into_iter()
                .map(|(icon, name)| {
                    // Hanya Work items yang aktif di prototype; baris lain belum melakukan apa-apa.
                    let selected = name == "Work items";
                    let row = div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2p5()
                        .py_1p5()
                        .rounded_lg()
                        .child(svg().path(assets::ui_path(icon)).size(px(15.0)).flex_none().text_color(fg.rgba()))
                        .child(name);
                    if selected { row.bg(fg.alpha(0.12)).font_weight(FontWeight::MEDIUM) } else { row }
                });
        let heading = |title: &'static str| {
            div()
                .px_2p5()
                .pt_4()
                .pb_1()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(dim)
                .child(title)
        };
        let item_row = |leading: AnyElement, name: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2p5()
                .py_1()
                .rounded_lg()
                .child(leading)
                .child(div().truncate().child(name))
        };
        let modules = self.modules.iter().map(|module| {
            let icon = svg().path(assets::ui_path("cube")).size(px(14.0)).flex_none().text_color(dim);
            item_row(icon.into_any_element(), module.name.clone())
        });
        let labels = self.labels.iter().map(|label| {
            let dot =
                div().size(px(9.0)).flex_none().rounded_full().bg(parts::color(&label.color, palette.side_dark).rgba());
            item_row(dot.into_any_element(), label.name.clone())
        });
        let mut lists = div().id("sidebar-lists").flex_1().min_h(px(0.0)).overflow_y_scroll().flex().flex_col();
        if !self.modules.is_empty() {
            lists = lists.child(heading("Modules")).children(modules);
        }
        if !self.labels.is_empty() {
            lists = lists.child(heading("Labels")).children(labels);
        }
        div()
            .flex()
            .flex_col()
            .w(px(240.0))
            .flex_none()
            .h_full()
            .px_2p5()
            .pt_1()
            .pb_2()
            .text_color(fg.rgba())
            .child(div().px_2p5().py_2().font_weight(FontWeight::BOLD).text_size(px(14.0)).child("OpenBoard"))
            .children(nav)
            .child(lists)
            .child(self.project_dots(palette, cx))
    }

    /// Dot project di bawah sidebar; yang terpilih menampilkan icon-nya.
    fn project_dots(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        let fg = palette.sidebar_fg;
        let dots = self.projects.iter().map(|project| {
            let current = project.id == self.pid;
            let inner: AnyElement = if !current {
                let tint = if project.color.is_empty() { fg } else { Rgb::token(&project.color, palette.side_dark) };
                div().size(px(8.0)).rounded_full().bg(tint.alpha(0.7)).into_any_element()
            } else {
                parts::project_tile(project, 16.0, fg.rgba())
            };
            let id = project.id.clone();
            let dot = div()
                .id(SharedString::from(format!("project-{}", project.id)))
                .flex()
                .items_center()
                .justify_center()
                .size(px(28.0))
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(fg.alpha(0.08)))
                .on_click(cx.listener(move |this, _, _, cx| this.open_project(id.clone(), cx)))
                .child(inner);
            let dot = if current { dot.bg(fg.alpha(0.12)) } else { dot };
            dot.test_support()
        });
        div().flex().flex_none().justify_center().items_center().gap_1().pt_2().children(dots)
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Frame yang menampilkan hasil reload dari polling: dicatat untuk mengukur jeda agent ke layar.
        // Ditulis langsung di render, bukan `on_next_frame`, supaya test headless ikut menguji.
        if std::mem::take(&mut self.polled)
            && let Some(path) = &self.reload_log
        {
            env::append_reload_log(path);
        }
        let dark = self.is_dark(window);
        let mut palette = Palette::new(self.project(), dark);
        palette.accent = theme::accent(&self.settings.accent, dark);
        let sidebar = self.sidebar(&palette, cx);
        // Halaman tidak `h_full`: margin vertikal ditambah `h_full` membuat bawahnya terpotong;
        // tinggi datang dari stretch di flex row.
        let page = div()
            .flex_1()
            .min_w(px(0.0))
            .my_2()
            .mr_2()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.0))
            .bg(palette.page_background())
            .border_1()
            .border_color(palette.border)
            .text_color(palette.page_fg.rgba())
            .child(board::board(self, &palette, cx));
        div()
            .flex()
            .size_full()
            .font_family(self.font_family.clone())
            .text_size(px(13.0))
            .bg(palette.window_background())
            .relative()
            .child(sidebar)
            .child(page)
            .children(dialogs::overlays(self, &palette, cx))
    }
}
