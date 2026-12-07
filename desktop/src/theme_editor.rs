//! Editor tema gaya Arc di lapis picker: tombol mode, field titik dengan handle warna, minus dan
//! plus, preset per halaman, wave (intensity), dan dial (grain). Port tampilan `theme_editor` di
//! `linux/src/pickers.rs`; logikanya di `theme_edit.rs`. Window langsung menampilkan draft lewat
//! `Workspace::preview`, dan menutup editor menyimpan.
//!
//! Editor adalah Entity sendiri yang dirender `cached`: field menggambar sekitar 600 titik, jadi
//! hover atau render lain di window tidak boleh menggambarnya ulang. Ia hanya dirender ulang saat
//! draft-nya berubah (atau palette window berganti).

use std::cell::Cell;
use std::f64::consts::PI;
use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use openboard_core::{Project, ThemeMode};

use crate::assets;
use crate::dialogs::Dialog;
use crate::parts;
use crate::pickers::Picker;
use crate::theme::{Palette, Rgb};
use crate::theme_edit::{
    Draft, Hsb, PAGE_NAMES, PRESETS, dial_value, field_frame, handle_point, hue_and_saturation, wave_value,
};
use crate::workspace::Workspace;

/// Lebar isi editor, sama dengan GTK.
const BODY: f32 = 312.0;
pub const PADDING: f32 = 6.0;
pub const WIDTH: f32 = BODY + 2.0 * PADDING;
/// Tinggi tetap kotak editor: view `cached` butuh ukuran pasti, tidak diukur dari isinya.
pub const HEIGHT: f32 = 476.0;
const GAP: f32 = 14.0;
const BUTTON: f32 = 30.0;
/// Lebar tombol panah preset.
const ARROW: f32 = 24.0;
const FIELD_HEIGHT: f32 = 230.0;
const WAVE_HEIGHT: f32 = 56.0;
const DIAL: f32 = 76.0;

/// Yang temanya diedit: project tersimpan (disimpan saat editor ditutup) atau draft form project.
#[derive(Clone, PartialEq)]
pub enum ThemeTarget {
    Project(String),
    /// Dipakai form New Project (F4.7): perubahan ditulis ke form, tidak ke store.
    Draft,
}

/// Area yang sedang di-drag. Field menyimpan indeks handle yang dipegang.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Area {
    Field(usize),
    Wave,
    Dial,
}

/// Bounds tiap area dari prepaint terakhir, untuk menghitung posisi lokal saat drag.
#[derive(Default)]
struct Areas {
    field: Cell<Bounds<Pixels>>,
    wave: Cell<Bounds<Pixels>>,
    dial: Cell<Bounds<Pixels>>,
}

pub struct ThemeEditor {
    pub target: ThemeTarget,
    pub draft: Draft,
    /// Titik kiri atas yang diminta; digeser saat render supaya kotak tetap di dalam window.
    pub anchor: Point<Pixels>,
    pub focus: FocusHandle,
    palette: Palette,
    workspace: WeakEntity<Workspace>,
    drag: Option<Area>,
    areas: Rc<Areas>,
}

impl ThemeEditor {
    /// Mulai drag di `area` pada titik window `position`, lalu terapkan titik itu.
    fn press(&mut self, area: Area, position: Point<Pixels>, cx: &mut Context<Self>) {
        let area = match area {
            Area::Field(_) => {
                let (x, y, frame) = self.field_point(position);
                Area::Field(self.draft.press(x, y, frame))
            }
            other => other,
        };
        self.drag = Some(area);
        self.apply(area, position);
        self.publish(cx);
    }

    fn field_point(&self, position: Point<Pixels>) -> (f64, f64, (f64, f64, f64)) {
        let bounds = self.areas.field.get();
        let (x, y) = local(bounds, position);
        (x, y, field_frame(f32::from(bounds.size.width) as f64, f32::from(bounds.size.height) as f64))
    }

    fn apply(&mut self, area: Area, position: Point<Pixels>) {
        match area {
            Area::Field(index) => {
                let (x, y, frame) = self.field_point(position);
                self.draft.drag(index, x, y, frame);
            }
            Area::Wave => {
                let bounds = self.areas.wave.get();
                let (x, _) = local(bounds, position);
                self.draft.project.theme_intensity = wave_value(x, f32::from(bounds.size.width) as f64);
            }
            Area::Dial => {
                let (x, y) = local(self.areas.dial.get(), position);
                self.draft.project.theme_grain = dial_value(x, y);
            }
        }
    }

    /// Pointer bergerak di lapisan picker: drag yang berjalan diteruskan. Mengembalikan project
    /// draft untuk preview bila ada yang berubah.
    pub fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> Option<Project> {
        let area = self.drag?;
        self.apply(area, position);
        cx.notify();
        Some(self.draft.project.clone())
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    /// Ubah draft lewat tombol, lalu tampilkan di window.
    fn change(&mut self, change: impl FnOnce(&mut Draft), cx: &mut Context<Self>) {
        change(&mut self.draft);
        self.draft.sync();
        self.publish(cx);
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let project = self.draft.project.clone();
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.preview = Some(project);
                cx.notify();
            })
            .ok();
        cx.notify();
    }

    /// Palette window terbaru; editor dirender ulang hanya bila berubah.
    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        if self.palette != palette {
            self.palette = palette;
            cx.notify();
        }
    }
}

fn local(bounds: Bounds<Pixels>, position: Point<Pixels>) -> (f64, f64) {
    let at = position - bounds.origin;
    (f32::from(at.x) as f64, f32::from(at.y) as f64)
}

fn copy_theme(from: Project, to: &mut Project) {
    to.theme_colors = from.theme_colors;
    to.theme_mode = from.theme_mode;
    to.theme_intensity = from.theme_intensity;
    to.theme_grain = from.theme_grain;
}

impl Workspace {
    /// Buka editor tema untuk `project` di `anchor`, mengganti picker yang terbuka.
    pub fn open_theme_editor(
        &mut self,
        target: ThemeTarget,
        project: Project,
        anchor: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let draft = Draft::new(project, self.is_dark(window));
        let workspace = cx.weak_entity();
        let palette = Palette::new(Some(&draft.project), self.is_dark(window));
        let editor = cx.new(|cx| ThemeEditor {
            target,
            draft,
            anchor,
            focus: cx.focus_handle(),
            palette,
            workspace,
            drag: None,
            areas: Rc::default(),
        });
        let focus = editor.read(cx).focus.clone();
        // Draft form project: preview dari sesi editor sebelumnya tetap tampil.
        if matches!(editor.read(cx).target, ThemeTarget::Project(_)) {
            self.preview = None;
        }
        self.picker = Some(Picker::Theme(editor));
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Editor ditutup. Project tersimpan: preview hilang dan perubahan ditulis, empat field tema
    /// saja, ke project yang tersimpan saat ini. Draft form: perubahan masuk ke form dan preview
    /// tetap sampai form ditutup.
    pub fn close_theme_editor(&mut self, editor: &Entity<ThemeEditor>, cx: &mut Context<Self>) {
        self.preview = None;
        let editor = editor.read(cx);
        let (target, changed) = (editor.target.clone(), editor.draft.changed().cloned());
        match target {
            ThemeTarget::Project(id) => {
                let Some(changed) = changed else { return };
                self.edit_project_now(&id, |project| copy_theme(changed, project), cx);
            }
            ThemeTarget::Draft => {
                let Some(Dialog::Project(form)) = &mut self.dialog else { return };
                if let Some(changed) = changed {
                    copy_theme(changed, &mut form.draft);
                    form.previewing = true;
                }
                if form.previewing {
                    self.preview = Some(form.draft.clone());
                }
            }
        }
    }
}

impl Render for ThemeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette;
        let fg = palette.page_fg;
        let project = &self.draft.project;
        let card = div()
            .flex()
            .flex_col()
            .rounded(px(10.0))
            .bg(fg.alpha(0.05))
            .child(modes(project.theme_mode, fg, cx))
            .child(self.field(cx))
            .child(counts(self.draft.handles.len(), fg, cx));
        div()
            .size_full()
            .p(px(PADDING))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .rounded(px(12.0))
            .bg(palette.card.rgba())
            .border_1()
            .border_color(palette.border)
            .shadow_lg()
            .text_color(fg.rgba())
            .child(card)
            .child(presets(&self.draft, fg, cx))
            .child(div().flex().items_center().gap(px(18.0)).child(self.wave(fg, cx)).child(self.dial(fg, cx)))
    }
}

/// Tombol kecil tanpa latar dengan icon UI atau symbol, tooltip, dan aksi.
fn bare(
    id: impl Into<ElementId>,
    path: SharedString,
    size: f32,
    tip: &'static str,
    enabled: bool,
    fg: Rgb,
    on: bool,
) -> Stateful<Div> {
    let button = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(BUTTON))
        .rounded_full()
        .border_1()
        .border_color(transparent_black())
        .when(on, |d| d.bg(fg.alpha(0.14)))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(fg.alpha(0.08))))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(svg().path(path).size(px(size)).text_color(fg.alpha(if enabled { 0.85 } else { 0.3 })));
    parts::focus_stop(button, enabled, fg.alpha(0.6))
}

fn modes(current: ThemeMode, fg: Rgb, cx: &mut Context<ThemeEditor>) -> Div {
    let choices = [
        (ThemeMode::Auto, "auto", "sparkles", "Follow the system"),
        (ThemeMode::Light, "light", "sun.max.fill", "Light sidebar"),
        (ThemeMode::Dark, "dark", "moon.stars", "Dark sidebar"),
    ];
    let buttons = choices.into_iter().map(|(mode, name, symbol, tip)| {
        let id = SharedString::from(format!("theme-mode-{name}"));
        bare(id, assets::project_icon_path(symbol), 18.0, tip, true, fg, mode == current)
            .on_click(cx.listener(move |this, _, _, cx| this.change(|d| d.project.theme_mode = mode, cx)))
            .test_support()
    });
    div().flex().justify_center().gap(px(14.0)).mt(px(12.0)).children(buttons)
}

fn counts(count: usize, fg: Rgb, cx: &mut Context<ThemeEditor>) -> Div {
    let less = bare("theme-less", assets::ui_path("minus"), 14.0, "Remove the selected color", count > 1, fg, false)
        .when(count > 1, |d| d.on_click(cx.listener(|this, _, _, cx| this.change(Draft::remove, cx))))
        .test_support();
    let more = bare("theme-more", assets::ui_path("plus"), 14.0, "Add a color (up to three)", count < 3, fg, false)
        .when(count < 3, |d| d.on_click(cx.listener(|this, _, _, cx| this.change(Draft::add, cx))))
        .test_support();
    div().flex().justify_center().gap(px(36.0)).mb(px(10.0)).child(less).child(more)
}

/// Swatch preset 24 px, bercincin bila warna itu yang dipakai; `None` adalah lingkaran putus-putus
/// yang mematikan tint.
fn swatch(color: Option<Rgb>, current: bool, fg: Rgb) -> Div {
    let inner = div().size(px(23.0)).rounded_full();
    let inner = match color {
        Some(color) => inner.bg(color.rgba()).border_1().border_color(fg.alpha(0.15)),
        None => inner.border(px(1.5)).border_dashed().border_color(fg.alpha(0.6)),
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded_full()
        .when(current, |d| d.border_2().border_color(fg.alpha(0.8)))
        .child(inner)
}

fn presets(draft: &Draft, fg: Rgb, cx: &mut Context<ThemeEditor>) -> Div {
    let (page, off) = (draft.page, draft.project.theme_intensity == 0);
    let turn = |id: &'static str, icon: &str, tip: &'static str, to: Option<usize>, cx: &mut Context<ThemeEditor>| {
        bare(id, assets::ui_path(icon), 14.0, tip, to.is_some(), fg, false)
            .w(px(ARROW))
            .when_some(to, |d, to| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    this.draft.page = to;
                    cx.notify();
                }))
            })
            .test_support()
    };
    // Tanpa gap: dua panah dan sembilan swatch harus muat di lebar isi tanpa gepeng.
    let mut row = div().flex().justify_center().items_center();
    row = row.child(turn("theme-prev", "back", "Previous colors", page.checked_sub(1), cx));
    if page == PRESETS.len() - 1 {
        let button = div()
            .id("theme-no-color")
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            // Border tidak boleh melebarkan baris swatch.
            .m(px(-1.0))
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new("No color").build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.change(Draft::no_color, cx)))
            .child(swatch(None, off, fg));
        row = row.child(parts::focus_stop(button, true, fg.alpha(0.6)).test_support());
    }
    let first = draft.project.theme_colors.first().cloned().unwrap_or_default();
    for hex in PRESETS[page] {
        let Some(color) = Rgb::hex(hex) else { continue };
        let button = div()
            .id(SharedString::from(format!("theme-swatch-{hex}")))
            .rounded_full()
            .border_1()
            .border_color(transparent_black())
            .m(px(-1.0))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(*hex).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.change(|d| d.swatch(color), cx)))
            .child(swatch(Some(color), !off && first == *hex, fg));
        row = row.child(parts::focus_stop(button, true, fg.alpha(0.6)).test_support());
    }
    let next = Some(page + 1).filter(|to| *to < PRESETS.len());
    row = row.child(turn("theme-next", "chevron", "More colors", next, cx));
    let dots = PAGE_NAMES.iter().enumerate().map(|(index, name)| {
        div()
            .id(SharedString::from(format!("theme-page-{index}")))
            .size(px(6.0))
            .rounded_full()
            .bg(fg.alpha(if index == page { 0.8 } else { 0.25 }))
            .tooltip(move |window, cx| Tooltip::new(*name).build(window, cx))
    });
    div().flex().flex_col().gap(px(6.0)).child(row).child(div().flex().justify_center().gap(px(5.0)).children(dots))
}

/// Lingkaran berisi warna.
fn circle(window: &mut Window, center: Point<Pixels>, radius: f32, color: impl Into<Background>) {
    let bounds =
        Bounds::new(point(center.x - px(radius), center.y - px(radius)), size(px(2.0 * radius), px(2.0 * radius)));
    window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
}

/// Knob putih dengan bayangan lembut di bawahnya.
fn knob(window: &mut Window, bounds: Bounds<Pixels>) {
    let radius = bounds.size.width / 2.0;
    let shadow = Bounds::new(
        point(bounds.origin.x - px(1.0), bounds.origin.y),
        size(bounds.size.width + px(2.0), bounds.size.height + px(2.0)),
    );
    window.paint_quad(fill(shadow, rgba(0x00000038)).corner_radii(radius + px(1.0)));
    window.paint_quad(fill(bounds, gpui_kit::white()).corner_radii(radius));
}

fn at(origin: Point<Pixels>, x: f64, y: f64) -> Point<Pixels> {
    point(origin.x + px(x as f32), origin.y + px(y as f32))
}

impl ThemeEditor {
    /// Field titik: tiap titik menampilkan warna di bawahnya, samar; handle di atasnya.
    fn field(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (areas, handles, selected) = (self.areas.clone(), self.draft.handles.clone(), self.draft.selected);
        let canvas = canvas(
            move |bounds, _, _| areas.field.set(bounds),
            move |bounds, _, window, _| {
                let (w, h) = (f32::from(bounds.size.width) as f64, f32::from(bounds.size.height) as f64);
                let (origin, frame) = (bounds.origin, field_frame(w, h));
                let mut y = 5.5;
                while y < h {
                    let mut x = 5.5;
                    while x < w {
                        let (hue, saturation) = hue_and_saturation(x, y, frame);
                        circle(window, at(origin, x, y), 1.0, Hsb(hue, saturation, 0.9).rgb().alpha(0.55));
                        x += 11.0;
                    }
                    y += 11.0;
                }
                for (index, handle) in handles.iter().enumerate() {
                    let (x, y) = handle_point(*handle, frame);
                    let radius = if index == 0 { 21.0 } else { 15.0 };
                    let on = index == selected;
                    circle(window, at(origin, x, y + 1.0), radius + if on { 2.0 } else { 1.0 }, rgba(0x00000040));
                    circle(window, at(origin, x, y), radius, gpui_kit::white());
                    circle(window, at(origin, x, y), radius - if on { 5.0 } else { 3.0 }, handle.rgb().rgba());
                }
            },
        )
        .size_full();
        div()
            .id("theme-field")
            .h(px(FIELD_HEIGHT))
            .w_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| this.press(Area::Field(0), event.position, cx)),
            )
            .child(canvas)
            .test_support()
    }

    /// Wave: seberapa kuat tema. Datar saat nol; makin kuat makin tinggi.
    fn wave(&self, fg: Rgb, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let areas = self.areas.clone();
        let value = self.draft.project.theme_intensity.clamp(0, 100) as f64 / 100.0;
        let canvas = canvas(
            move |bounds, _, _| areas.wave.set(bounds),
            move |bounds, _, window, _| {
                let origin = bounds.origin;
                let (w, h) = (f32::from(bounds.size.width) as f64, f32::from(bounds.size.height) as f64);
                let mid = h / 2.0;
                let x = (w - 22.0) * value + 11.0;
                let track = Bounds::new(at(origin, 0.0, mid - 15.0), size(bounds.size.width, px(30.0)));
                window.paint_quad(fill(track, fg.alpha(0.1)).corner_radii(px(15.0)));
                for (alpha, until) in [(0.3, w - 12.0), (0.65, x.min(w - 12.0))] {
                    let mut path = PathBuilder::stroke(px(3.5));
                    path.move_to(at(origin, 12.0, mid));
                    let mut step = 12.0;
                    while step <= until {
                        path.line_to(at(origin, step, mid + ((step - 12.0) / 26.0 * 2.0 * PI).sin() * 11.0 * value));
                        step += 1.0;
                    }
                    if until > 12.0
                        && let Ok(path) = path.build()
                    {
                        window.paint_path(path, fg.alpha(alpha));
                    }
                }
                knob(window, Bounds::new(at(origin, x - 11.0, mid - 25.0), size(px(22.0), px(50.0))));
            },
        )
        .size_full();
        div()
            .id("theme-wave")
            .flex_1()
            .h(px(WAVE_HEIGHT))
            .tooltip(|window, cx| {
                Tooltip::new("How strong the theme is: faint on the left, solid on the right").build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| this.press(Area::Wave, event.position, cx)),
            )
            .child(canvas)
            .test_support()
    }

    /// Dial grain: titik sampai penunjuk menyala.
    fn dial(&self, fg: Rgb, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let areas = self.areas.clone();
        let angle = (self.draft.project.theme_grain.clamp(0, 100) as f64 / 50.0 - 1.0) * 150.0;
        let canvas = canvas(
            move |bounds, _, _| areas.dial.set(bounds),
            move |bounds, _, window, _| {
                let origin = bounds.origin;
                for dot in 0..24 {
                    let at_deg = dot as f64 / 24.0 * 360.0 - 180.0;
                    let lit = (-150.0..=angle).contains(&at_deg);
                    let (s, c) = at_deg.to_radians().sin_cos();
                    circle(
                        window,
                        at(origin, 38.0 + s * 35.0, 38.0 - c * 35.0),
                        2.0,
                        fg.alpha(if lit { 0.7 } else { 0.25 }),
                    );
                }
                let ring = Bounds::new(at(origin, 17.0, 17.0), size(px(42.0), px(42.0)));
                window.paint_quad(quad(
                    ring,
                    px(21.0),
                    transparent_black(),
                    px(1.0),
                    fg.alpha(0.5),
                    BorderStyle::default(),
                ));
                // Knob 7x16 diputar ke sudut grain, digambar sebagai path karena quad tidak bisa diputar.
                let (s, c) = angle.to_radians().sin_cos();
                let rotate =
                    |x: f64, y: f64, dy: f64| at(origin, 38.0 + x * c - (y + dy) * s, 38.0 + x * s + (y + dy) * c);
                for (dy, grow, color) in [(1.0, 1.0, rgba(0x00000038)), (0.0, 0.0, gpui_kit::white().into())] {
                    let (x0, x1, y0, y1) = (-3.5 - grow, 3.5 + grow, -38.0, -22.0 + grow);
                    let mut path = PathBuilder::fill();
                    path.move_to(rotate(x0, y0, dy));
                    path.line_to(rotate(x1, y0, dy));
                    path.line_to(rotate(x1, y1, dy));
                    path.line_to(rotate(x0, y1, dy));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .size_full();
        div()
            .id("theme-dial")
            .flex_none()
            .size(px(DIAL))
            .tooltip(|window, cx| Tooltip::new("Grain").build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| this.press(Area::Dial, event.position, cx)),
            )
            .child(canvas)
            .test_support()
    }
}
