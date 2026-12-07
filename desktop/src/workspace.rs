//! State window satu `Entity` dan layout-nya: sidebar 240 px di kiri, kartu halaman berisi board di kanan.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use openboard_core::{Lane, Module, Project, ProjectStore, TaskItem, TaskLabel};

use crate::assets;
use crate::board;
use crate::env::Appearance;
use crate::theme::{Palette, Rgb};

pub struct Workspace {
    pub store: Arc<ProjectStore>,
    pub projects: Vec<Project>,
    /// Id project yang tampil.
    pub pid: String,
    pub lanes: Vec<Lane>,
    pub tasks: Vec<TaskItem>,
    pub labels: Vec<TaskLabel>,
    pub modules: Vec<Module>,
    /// `PRAGMA data_version` saat terakhir reload; berubah hanya bila koneksi lain menulis.
    version: i64,
    appearance: Appearance,
    font_family: SharedString,
    _appearance_observer: Subscription,
    _poll: Option<Task<()>>,
}

impl Workspace {
    pub fn new(
        store: Arc<ProjectStore>,
        appearance: Appearance,
        font_family: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Ikut sistem saat sistem berubah; yang dipaksa lewat env tidak terpengaruh.
        let observer = cx.observe_window_appearance(window, |_, _, cx| cx.notify());
        let mut workspace = Workspace {
            store,
            projects: Vec::new(),
            pid: String::new(),
            lanes: Vec::new(),
            tasks: Vec::new(),
            labels: Vec::new(),
            modules: Vec::new(),
            version: 0,
            appearance,
            font_family,
            _appearance_observer: observer,
            _poll: None,
        };
        workspace.reload();
        workspace
    }

    /// Baca ulang semua dari store, sama dengan `App::reload` di app GTK.
    pub fn reload(&mut self) {
        let log = |what: &str, error: openboard_core::CoreError| {
            eprintln!("openboard-desktop: tidak bisa membaca {what}: {error}");
        };
        self.projects = self.store.projects(false).unwrap_or_else(|e| {
            log("project", e);
            Vec::new()
        });
        if !self.projects.iter().any(|p| p.id == self.pid) {
            self.pid = self.projects.first().map(|p| p.id.clone()).unwrap_or_default();
        }
        let pid = self.pid.clone();
        self.lanes = self.store.lanes(pid.clone()).unwrap_or_default();
        self.tasks = self.store.tasks(pid.clone()).unwrap_or_default();
        self.labels = self.store.labels(pid.clone()).unwrap_or_default();
        self.modules = self.store.modules(pid).unwrap_or_default();
        self.version = self.store.data_version().unwrap_or(0);
    }

    pub fn select(&mut self, pid: String, cx: &mut Context<Self>) {
        if pid == self.pid {
            return;
        }
        self.pid = pid;
        self.reload();
        cx.notify();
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
                div().size(px(9.0)).flex_none().rounded_full().bg(board::color(&label.color, palette.side_dark).rgba());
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
            } else if assets::is_emoji(&project.icon) {
                div().text_size(px(15.0)).child(project.icon.clone()).into_any_element()
            } else {
                svg()
                    .path(assets::project_icon_path(&project.icon))
                    .size(px(16.0))
                    .text_color(fg.rgba())
                    .into_any_element()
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
                .on_click(cx.listener(move |this, _, _, cx| this.select(id.clone(), cx)))
                .child(inner);
            let dot = if current { dot.bg(fg.alpha(0.12)) } else { dot };
            dot.test_support()
        });
        div().flex().flex_none().justify_center().items_center().gap_1().pt_2().children(dots)
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::new(self.project(), self.is_dark(window));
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
            .child(board::board(self, &palette));
        div()
            .flex()
            .size_full()
            .font_family(self.font_family.clone())
            .text_size(px(13.0))
            .bg(palette.window_background())
            .child(sidebar)
            .child(page)
    }
}
