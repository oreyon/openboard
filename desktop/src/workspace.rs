//! Kerangka window: sidebar 240 px berisi nama project, dan kartu halaman kosong di kanan.

use std::sync::Arc;

use gpui_kit::*;
use openboard_core::{Project, ProjectStore};

use crate::env::Appearance;
use crate::theme::Palette;

pub struct Workspace {
    #[allow(dead_code)] // dipakai halaman board di kartu berikutnya
    store: Arc<ProjectStore>,
    projects: Vec<Project>,
    selected: usize,
    appearance: Appearance,
    font_family: SharedString,
    _appearance_observer: Subscription,
}

impl Workspace {
    pub fn new(
        store: Arc<ProjectStore>,
        appearance: Appearance,
        font_family: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let projects = store.projects(false).unwrap_or_else(|error| {
            eprintln!("openboard-desktop: tidak bisa membaca project: {error}");
            Vec::new()
        });
        // Ikut sistem saat sistem berubah; yang dipaksa lewat env tidak terpengaruh.
        let observer = cx.observe_window_appearance(window, |_, _, cx| cx.notify());
        Workspace { store, projects, selected: 0, appearance, font_family, _appearance_observer: observer }
    }

    fn is_dark(&self, window: &Window) -> bool {
        match self.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::new(self.projects.get(self.selected), self.is_dark(window));
        let sidebar_fg = palette.sidebar_fg.rgba();
        let rows = self.projects.iter().enumerate().map(|(index, project)| {
            let row = div().px_2p5().py_1p5().rounded_lg().child(project.name.clone());
            if index == self.selected { row.bg(palette.sidebar_fg.alpha(0.16)) } else { row }
        });
        let sidebar = div()
            .flex()
            .flex_col()
            .w(px(240.0))
            .flex_none()
            .h_full()
            .px_2p5()
            .pt_1()
            .pb_2()
            .text_color(sidebar_fg)
            .child(div().px_2p5().py_2().font_weight(FontWeight::BOLD).text_size(px(14.0)).child("OpenBoard"))
            .children(rows);
        let page = div()
            .flex_1()
            .h_full()
            .my_2()
            .mr_2()
            .rounded(px(12.0))
            .bg(palette.page_background())
            .border_1()
            .border_color(palette.border)
            .text_color(palette.page_fg.rgba());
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
