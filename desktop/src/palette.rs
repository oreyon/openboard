//! Ctrl K: cari di semua project dan jalankan command. Port dari `palette` di
//! `linux/src/dialogs.rs`. Hasil dihitung saat teks berubah, render hanya membaca state.

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::*;
use openboard_core::TaskItem;

use crate::dialogs::Dialog;
use crate::parts;
use crate::state::{Filter, View};
use crate::theme::Palette;
use crate::workspace::Workspace;

actions!(palette, [SelectUp, SelectDown]);

const CONTEXT: &str = "OpenBoardPalette";
const MAX_LIST_HEIGHT: f32 = 420.0;

/// Up dan Down dipasang di dalam `Input` supaya menang atas binding kursor field; kedalamannya
/// sama, jadi `init` harus dipanggil setelah `gpui_kit::init`.
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", SelectUp, Some("OpenBoardPalette > Input")),
        KeyBinding::new("down", SelectDown, Some("OpenBoardPalette > Input")),
    ]);
}

#[derive(Clone, Copy)]
pub enum Command {
    NewItem,
    NewProject,
    Home,
    Kanban,
    List,
    Sidebar,
    Settings,
    Export,
    Import,
}

const COMMANDS: [(Command, &str, &str); 9] = [
    (Command::NewItem, "New work item", "Ctrl N"),
    (Command::NewProject, "New project", "Ctrl Shift N"),
    (Command::Home, "Go to Home", "Ctrl 0"),
    (Command::Kanban, "Show as Kanban", ""),
    (Command::List, "Show as List", ""),
    (Command::Sidebar, "Hide or show the sidebar", "Ctrl S"),
    (Command::Settings, "Settings", "Ctrl ,"),
    (Command::Export, "Export everything…", "Ctrl Shift E"),
    (Command::Import, "Import…", "Ctrl Shift I"),
];

#[derive(Clone)]
pub enum Target {
    Project(String),
    Task(Box<TaskItem>),
    Module { project_id: String, id: String },
    Command(Command),
}

pub struct PaletteRow {
    pub target: Target,
    pub title: SharedString,
    pub trailing: SharedString,
}

pub struct PaletteState {
    pub input: Entity<InputState>,
    pub rows: Vec<PaletteRow>,
    pub selected: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl Workspace {
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search work items, projects, and commands"));
        input.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let query = input.read(cx).value();
                let rows = this.palette_rows(&query);
                if let Some(Dialog::Palette(state)) = &mut this.dialog {
                    state.rows = rows;
                    state.selected = 0;
                    state.scroll.scroll_to_item(0);
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } if !input.read(cx).is_composing() => this.run_palette(window, cx),
            _ => {}
        });
        let rows = self.palette_rows("");
        self.set_dialog(Some(Dialog::Palette(Box::new(PaletteState {
            input,
            rows,
            selected: 0,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }))));
        cx.notify();
    }

    /// Baris hasil untuk `query`: project, work item, module, lalu command yang cocok.
    fn palette_rows(&self, query: &str) -> Vec<PaletteRow> {
        let query = query.trim();
        let mut rows = Vec::new();
        let mut push = |target, title: String, trailing: String| {
            rows.push(PaletteRow { target, title: title.into(), trailing: trailing.into() })
        };
        if !query.is_empty() {
            // Seperti app GTK: pencarian gagal tampil sebagai tanpa hasil.
            if let Ok(found) = self.store.search(query.to_string(), 12) {
                for project in found.projects {
                    push(Target::Project(project.id), project.name, "Project".into());
                }
                for task in found.tasks {
                    let key = self.projects.iter().find(|p| p.id == task.project_id).map_or("", |p| p.key.as_str());
                    let trailing = format!("{key}-{}", task.number);
                    push(Target::Task(Box::new(task.clone())), task.title, trailing);
                }
                for module in found.modules {
                    let target = Target::Module { project_id: module.project_id, id: module.id };
                    push(target, module.name, "Module".into());
                }
            }
        }
        let wanted = query.to_lowercase();
        for (command, title, shortcut) in COMMANDS {
            if title.to_lowercase().contains(&wanted) {
                push(Target::Command(command), title.into(), shortcut.into());
            }
        }
        rows
    }

    fn move_palette(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(Dialog::Palette(state)) = &mut self.dialog {
            let last = state.rows.len().saturating_sub(1);
            state.selected = state.selected.saturating_add_signed(step).min(last);
            state.scroll.scroll_to_item(state.selected);
            cx.notify();
        }
    }

    /// Jalankan baris terpilih. Palette ditutup dulu, karena aksinya bisa membuka dialog lain.
    pub fn run_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Palette(state)) = &self.dialog else { return };
        let target = state.rows.get(state.selected).map(|row| row.target.clone());
        self.close_dialog(cx);
        match target {
            Some(Target::Project(id)) => self.open_project(id, cx),
            Some(Target::Task(task)) => self.open_task(&task, cx),
            Some(Target::Module { project_id, id }) => {
                self.open_project(project_id, cx);
                self.show_items(Filter::module(&id), cx);
            }
            Some(Target::Command(command)) => match command {
                Command::NewItem => self.new_item(None, window, cx),
                Command::NewProject => self.open_project_form(None, window, cx),
                Command::Home => self.go(View::Home, cx),
                Command::Kanban => self.set_list(false, cx),
                Command::List => self.set_list(true, cx),
                Command::Sidebar => self.toggle_sidebar(cx),
                Command::Settings => self.open_settings(window, cx),
                Command::Export => self.export(None, window, cx),
                Command::Import => self.import(window, cx),
            },
            None => {}
        }
    }
}

/// Isi panel Ctrl K. `viewport` dipakai supaya daftar tidak keluar dari window yang pendek.
pub fn palette_body(
    workspace: &Workspace,
    state: &PaletteState,
    palette: &Palette,
    viewport: Size<Pixels>,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let fg = palette.page_fg;
    // 180 = jarak dari atas, field, dan padding panel.
    let height = (f32::from(viewport.height) - 180.0).min(MAX_LIST_HEIGHT);
    let mut list = div()
        .id("palette-list")
        .flex()
        .flex_col()
        .mt(px(6.0))
        .max_h(px(height))
        .overflow_y_scroll()
        .track_scroll(&state.scroll);
    for (index, row) in state.rows.iter().enumerate() {
        let icon = match &row.target {
            Target::Project(id) => match workspace.projects.iter().find(|p| &p.id == id) {
                Some(project) => parts::project_tile(project, 16.0, fg.rgba()),
                None => parts::icon("grid", 16.0, fg.rgba()).into_any_element(),
            },
            Target::Task(task) => parts::kind_icon(task.kind, 16.0, palette.dark).into_any_element(),
            Target::Module { .. } => parts::icon("cube", 16.0, fg.rgba()).into_any_element(),
            Target::Command(_) => parts::icon("chevron", 16.0, fg.rgba()).into_any_element(),
        };
        let item = div()
            .id(SharedString::from(format!("palette-row-{index}")))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.0))
            .px(px(6.0))
            .py(px(5.0))
            .rounded(px(8.0))
            .cursor_pointer()
            .child(icon)
            .child(div().flex_1().min_w(px(0.0)).truncate().child(row.title.clone()))
            .child(div().flex_none().text_size(px(11.0)).text_color(fg.alpha(0.6)).child(row.trailing.clone()))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(Dialog::Palette(state)) = &mut this.dialog {
                    state.selected = index;
                }
                this.run_palette(window, cx);
            }));
        let item = if index == state.selected {
            item.bg(fg.alpha(0.16))
        } else {
            item.hover(move |style| style.bg(fg.alpha(0.08)))
        };
        list = list.child(item.test_support());
    }
    div()
        .id("palette")
        .key_context(CONTEXT)
        .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_dialog(cx)))
        .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.move_palette(-1, cx)))
        .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.move_palette(1, cx)))
        .child(div().id("palette-input").child(Input::new(&state.input)).test_support())
        .child(list)
}
