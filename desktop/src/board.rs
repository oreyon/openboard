//! Board Kanban: satu kolom 304 px per lane (Backlog bisa disembunyikan lewat Settings), board
//! scroll horizontal, tiap lane scroll vertikal. Juga bagian bersama dengan List: chip task, menu
//! klik kanan task (`task_items`), dan menu lane (`lane_items`).

use gpui_kit::component::input::{Escape, Input};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::{Lane, PinKind, TaskItem, TaskStatus};

use crate::dates;
use crate::menu::{self, MenuItem};
use crate::parts;
use crate::theme::{Palette, Rgb};
use crate::workspace::{DraggedCard, Workspace};

const LANE_WIDTH: f32 = 304.0;

pub fn board(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> impl IntoElement {
    let key = workspace.project().map(|p| p.key.clone()).unwrap_or_default();
    let lanes = workspace.lanes.iter().filter(|lane| workspace.settings.backlog || lane.status != TaskStatus::Backlog);
    let lanes: Vec<AnyElement> = lanes
        .map(|lane| {
            let tasks: Vec<&TaskItem> = workspace.shown(lane);
            lane_column(workspace, palette, &key, lane, &tasks, cx).into_any_element()
        })
        .collect();
    // Lane jadi child langsung board supaya lebar konten masuk hitungan scroll horizontal.
    let board = div().id("board").size_full().overflow_x_scroll().flex().gap(px(14.0)).p(px(14.0)).children(lanes);
    parts::reveal_in(board, workspace.scroll("board")).test_support()
}

/// `WEB-12`.
pub fn task_id(key: &str, task: &TaskItem) -> String {
    format!("{key}-{}", task.number)
}

fn overdue(workspace: &Workspace, task: &TaskItem, due: &str) -> bool {
    task.status != TaskStatus::Done && due < dates::day_from(workspace.clock.today(), 0).as_str()
}

/// Chip properti task sesuai `settings.show` (1 priority, 2 due, 3 labels, 4 module). Label dan
/// module hanya untuk task project yang terbuka (Home menampilkan task semua project). `glass`
/// memakai chip terang di atas card transparan (`.ob-glass .ob-chip`).
pub fn chips(workspace: &Workspace, palette: &Palette, task: &TaskItem, glass: bool) -> Vec<AnyElement> {
    let show = workspace.settings.show;
    let dark = palette.dark;
    let chip = |text: Option<Rgba>| {
        let chip = parts::chip(palette, text);
        if glass {
            let ink = Rgb::hex("#1D1D1F").unwrap_or(Rgb::gray(0.1)).rgba();
            chip.bg(Rgb::gray(1.0).alpha(0.8)).border_color(Rgb::gray(1.0).alpha(0.9)).text_color(text.unwrap_or(ink))
        } else {
            chip
        }
    };
    let dim = if glass { Rgb::gray(0.3).rgba() } else { palette.page_fg.alpha(0.55) };
    let mut chips: Vec<AnyElement> = Vec::new();
    if show[1]
        // Chip glass selalu terang, jadi bar memakai tinta gelapnya, bukan warna teks halaman.
        && let Some(bars) = parts::priority_bars(task.priority, palette, if glass { Rgb::gray(0.114) } else { palette.page_fg })
    {
        let title = parts::prio_title(task.priority);
        let priority = chip(None)
            .id(SharedString::from(format!("prio-{}", task.id)))
            .tooltip(move |window, cx| Tooltip::new(title).build(window, cx))
            .child(bars);
        chips.push(priority.test_support().into_any_element());
    }
    if task.project_id == workspace.pid {
        if show[3] {
            for label in workspace.labels.iter().filter(|l| task.label_ids.contains(&l.id)) {
                let dot = div().size(px(7.0)).rounded_full().bg(parts::color(&label.color, dark).rgba());
                chips.push(chip(None).child(dot).child(label.name.clone()).into_any_element());
            }
        }
        let module = task.module_id.as_ref().and_then(|id| workspace.modules.iter().find(|m| &m.id == id));
        if let Some(module) = module.filter(|_| show[4]) {
            let icon = parts::icon("cube", 11.0, dim);
            chips.push(chip(None).child(icon).child(module.name.clone()).into_any_element());
        }
    }
    if let Some(due) = task.due_date.as_deref().filter(|_| show[2]) {
        let late = overdue(workspace, task, due);
        let color = late.then(|| parts::OVERDUE.rgba());
        let icon = parts::icon("calendar", 11.0, color.unwrap_or(dim));
        let text = dates::due_text(due, workspace.clock.today());
        chips.push(chip(color).child(icon).child(text).into_any_element());
    }
    chips
}

/// Menu klik kanan work item: pindah lane, pin, archive, hapus. Dipakai card dan baris List.
pub fn task_items(workspace: &Workspace, task: &TaskItem) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for lane in workspace.lanes.iter().filter(|l| l.id != task.lane_id) {
        let (id, lane_id) = (task.id.clone(), lane.id.clone());
        let end = workspace.tasks.iter().filter(|t| t.lane_id == lane.id).count() as u32;
        items.push(MenuItem::new(format!("Move to {}", lane.name), move |ws: &mut Workspace, _, cx| {
            ws.act(ws.store.move_task(id.clone(), lane_id.clone(), end), cx);
        }));
    }
    let pinned = workspace.pins.iter().any(|p| p.kind == PinKind::Task && p.item_id == task.id);
    let id = task.id.clone();
    items.push(MenuItem::new(if pinned { "Unpin" } else { "Pin to sidebar" }, move |ws: &mut Workspace, _, cx| {
        ws.toggle_pin(PinKind::Task, &id, pinned, cx)
    }));
    let id = task.id.clone();
    items.push(MenuItem::new("Archive", move |ws: &mut Workspace, _, cx| {
        ws.act(ws.store.archive_task(id.clone()), cx);
    }));
    let (id, title) = (task.id.clone(), task.title.clone());
    items.push(MenuItem::danger("Delete…", move |_: &mut Workspace, window, cx| {
        let (id, title) = (id.clone(), title.clone());
        // Dialog dibuka setelah menu menutup, supaya fokusnya tidak diambil balik oleh menu.
        cx.defer_in(window, move |ws, window, cx| {
            let message = format!("Delete “{title}”?");
            let id = id.clone();
            ws.confirm(
                message,
                "This can't be undone. Archive keeps it instead.",
                "Delete",
                move |ws, _, cx| {
                    ws.act(ws.store.delete_task(id.clone()), cx);
                },
                window,
                cx,
            );
        });
    }));
    items
}

/// Menu lane: rename, ganti tipe, geser, lane baru, hapus. Backlog tidak bisa diganti tipe,
/// digeser, atau dihapus.
pub fn lane_items(workspace: &Workspace, lane: &Lane) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let id = lane.id.clone();
    items.push(MenuItem::new("Rename…", move |_: &mut Workspace, window, cx| {
        let id = id.clone();
        cx.defer_in(window, move |ws, window, cx| {
            let id = id.clone();
            // Nama terbaru, bukan salinan saat menu dibuat.
            ws.reload();
            let Some(name) = ws.lanes.iter().find(|l| l.id == id).map(|l| l.name.clone()) else { return };
            ws.prompt(
                "Rename lane",
                name,
                move |ws, name, _, cx| {
                    ws.act(ws.store.rename_lane(id.clone(), name), cx);
                },
                window,
                cx,
            );
        });
    }));
    if lane.status != TaskStatus::Backlog {
        for (status, title) in
            [(TaskStatus::Todo, "To Do"), (TaskStatus::Doing, "In Progress"), (TaskStatus::Done, "Done")]
        {
            if status != lane.status {
                let id = lane.id.clone();
                items.push(MenuItem::new(format!("Type: {title}"), move |ws: &mut Workspace, _, cx| {
                    ws.act(ws.store.set_lane_status(id.clone(), status), cx);
                }));
            }
        }
        let at = workspace.lanes.iter().position(|l| l.id == lane.id).unwrap_or(0);
        for (title, to) in [("Move left", at.wrapping_sub(1)), ("Move right", at + 1)] {
            if (1..workspace.lanes.len()).contains(&to) {
                let id = lane.id.clone();
                items.push(MenuItem::new(title, move |ws: &mut Workspace, _, cx| {
                    ws.act(ws.store.move_lane(id.clone(), to as u32), cx);
                }));
            }
        }
    }
    let pid = workspace.pid.clone();
    items.push(MenuItem::new("New lane…", move |_: &mut Workspace, window, cx| {
        let pid = pid.clone();
        cx.defer_in(window, move |ws, window, cx| {
            let pid = pid.clone();
            ws.prompt(
                "New lane",
                "",
                move |ws, name, _, cx| {
                    ws.act(ws.store.create_lane(pid.clone(), name, TaskStatus::Todo), cx);
                },
                window,
                cx,
            );
        });
    }));
    let backlog = workspace.lanes.iter().find(|l| l.status == TaskStatus::Backlog).map(|l| l.id.clone());
    if let Some(backlog) = backlog.filter(|_| lane.status != TaskStatus::Backlog) {
        let (id, name) = (lane.id.clone(), lane.name.clone());
        items.push(MenuItem::danger("Delete…", move |_: &mut Workspace, window, cx| {
            let (id, name, backlog) = (id.clone(), name.clone(), backlog.clone());
            cx.defer_in(window, move |ws, window, cx| {
                let (id, backlog) = (id.clone(), backlog.clone());
                ws.confirm(
                    format!("Delete the lane “{name}”?"),
                    "Its work items move to the backlog.",
                    "Delete",
                    move |ws, _, cx| {
                        ws.act(ws.store.delete_lane(id.clone(), backlog.clone()), cx);
                    },
                    window,
                    cx,
                );
            });
        }));
    }
    items
}

fn lane_column(
    workspace: &Workspace,
    palette: &Palette,
    key: &str,
    lane: &Lane,
    tasks: &[&TaskItem],
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let fg = palette.page_fg;
    let add_lane = lane.id.clone();
    let add = parts::icon_button(SharedString::from(format!("lane-add-{}", lane.id)), "plus", fg, !workspace.blocked())
        .tooltip(|window, cx| Tooltip::new("New work item here").build(window, cx))
        .on_click(cx.listener(move |this, _, window, cx| this.open_new_task(add_lane.clone(), true, window, cx)))
        .test_support();
    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_1()
        .pb_2()
        .child(parts::status_icon(lane.status, palette.dark))
        .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(lane.name.clone()))
        .child(parts::badge(tasks.len(), fg))
        .child(div().flex_1())
        .child(add)
        .child(menu::dots_tip(
            SharedString::from(format!("lane-menu-{}", lane.id)),
            "Lane",
            !workspace.blocked(),
            cx.weak_entity(),
            lane_items(workspace, lane),
        ));
    let cards = tasks.iter().map(|task| card(workspace, palette, key, task, cx));
    // Bounds card dicatat tiap prepaint dalam koordinat layar untuk menghitung posisi drop.
    let ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    let store = workspace.card_bounds.clone();
    let lane_key = lane.id.clone();
    let scroll = workspace.scroll(format!("lane-list-{}", lane.id));
    let measured = scroll.clone();
    let list = div()
        .on_children_prepainted(move |_, _, _| {
            // Container ber-`track_scroll` menyerahkan vec kosong; bounds child ada di handle,
            // tapi belum termasuk offset scroll, jadi ditambahkan di sini.
            let offset = measured.offset();
            let cards = ids.iter().enumerate().filter_map(|(i, id)| {
                let mut bounds = measured.bounds_for_item(i)?;
                bounds.origin += offset;
                Some((id.clone(), bounds))
            });
            store.borrow_mut().insert(lane_key.clone(), cards.collect());
        })
        .id(SharedString::from(format!("lane-list-{}", lane.id)))
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .children(cards);
    let list = parts::reveal_in(list, scroll);
    let at_top = workspace.new_task.as_ref().is_some_and(|n| n.lane_id == lane.id && n.at_top);
    let lane_id = lane.id.clone();
    let drop_target = fg.alpha(0.06);
    div()
        .id(SharedString::from(format!("lane-{}", lane.id)))
        .drag_over::<DraggedCard>(move |style, _, _, _| style.bg(drop_target))
        .on_drop(cx.listener(move |this, card: &DraggedCard, window, cx| {
            this.drop_card(card, &lane_id, window.mouse_position().y, cx);
        }))
        .flex()
        .flex_col()
        .flex_none()
        .w(px(LANE_WIDTH))
        .h_full()
        .p_2()
        .rounded(px(12.0))
        .bg(palette.lane.rgba())
        .child(header)
        // Field "New task at the top" di luar lane-list, karena bounds card di-zip dengan child list.
        .children(at_top.then(|| new_task_input(workspace, lane, cx)))
        .child(list)
        .child(if at_top { div().into_any_element() } else { new_task_row(workspace, palette, lane, cx) })
        .test_support()
}

/// Field input task baru di lane ini (dari tombol bawah atau plus di header).
fn new_task_input(workspace: &Workspace, lane: &Lane, cx: &mut Context<Workspace>) -> AnyElement {
    let Some(new_task) = workspace.new_task.as_ref() else { return div().into_any_element() };
    div()
        .id(SharedString::from(format!("new-task-input-{}", lane.id)))
        .flex_none()
        .py_1()
        .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_new_task(cx)))
        .child(Input::new(&new_task.state))
        .test_support()
        .into_any_element()
}

/// Tombol "New task" di bawah lane, atau field input bila sedang terbuka di lane ini.
fn new_task_row(workspace: &Workspace, palette: &Palette, lane: &Lane, cx: &mut Context<Workspace>) -> AnyElement {
    if workspace.new_task.as_ref().is_some_and(|n| n.lane_id == lane.id) {
        return new_task_input(workspace, lane, cx);
    }
    let fg = palette.page_fg;
    let lane_id = lane.id.clone();
    parts::focus_stop(
        div()
            .id(SharedString::from(format!("new-task-{}", lane.id)))
            .flex()
            .flex_none()
            .items_center()
            .gap_1p5()
            .mt_2()
            .px(px(7.0))
            .py(px(5.0))
            .rounded_lg()
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .text_color(fg.alpha(0.6))
            .hover(move |style| style.bg(fg.alpha(0.06)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_new_task(lane_id.clone(), false, window, cx)))
            .child("+ New task"),
        !workspace.blocked(),
        palette.accent,
    )
    .test_support()
    .into_any_element()
}

/// Gambar card yang mengikuti pointer saat drag.
struct CardPreview {
    title: String,
    background: Rgba,
    border: Rgba,
    foreground: Rgba,
}

impl Render for CardPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(LANE_WIDTH - 16.0))
            .p_2p5()
            .rounded(px(10.0))
            .bg(self.background)
            .border_1()
            .border_color(self.border)
            .shadow_lg()
            .opacity(0.9)
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.foreground)
            .child(self.title.clone())
    }
}

fn card(
    workspace: &Workspace,
    palette: &Palette,
    key: &str,
    task: &TaskItem,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let settings = &workspace.settings;
    let glass = !settings.solid;
    let selected = workspace.selected.as_ref() == Some(&task.id);
    let dim = palette.page_fg.alpha(0.55);
    let mut top = div().flex().items_center().gap_2().text_size(px(11.0)).text_color(dim).child(parts::kind_icon(
        task.kind,
        16.0,
        palette.dark,
    ));
    if settings.show[0] {
        top = top.child(task_id(key, task));
    }
    let title = div().font_weight(FontWeight::SEMIBOLD).text_size(px(14.0)).child(task.title.clone());
    let title = if task.status == TaskStatus::Done { title.opacity(0.55) } else { title };
    let chips = chips(workspace, palette, task, glass);

    // Padding `.ob-card` 10x12 (rapat 6x8); terpilih border 2 px accent dan padding kurang 1 px.
    let (py, px_) = if settings.dense { (6.0, 8.0) } else { (10.0, 12.0) };
    let inset = if selected { 1.0 } else { 0.0 };
    let (background, border) = if glass {
        (Rgb::gray(1.0).alpha(0.03), Rgb::gray(1.0).alpha(0.0))
    } else {
        (palette.card.rgba(), palette.border)
    };
    let task_id_ = task.id.clone();
    let body = div()
        .id(SharedString::from(format!("card-{}", task.id)))
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(if settings.dense { 4.0 } else { 7.0 }))
        .py(px(py - inset))
        .px(px(px_ - inset))
        .rounded(px(8.0))
        .bg(background);
    let body = if selected {
        body.border_2().border_color(palette.accent.rgba())
    } else {
        body.border_1().border_color(border)
    };
    let body = parts::focus_stop(body, !workspace.blocked(), palette.accent)
        .cursor_grab()
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.select(Some(task_id_.clone()), cx);
            // Fokus ke root supaya Escape sampai walau tidak ada field yang fokus. Dari keyboard
            // fokus tetap di card, supaya Tab tidak mulai dari awal.
            if !matches!(event, ClickEvent::Keyboard(_)) {
                window.focus(&this.focus, cx);
            }
        }))
        .on_drag(DraggedCard { id: task.id.clone(), title: task.title.clone() }, {
            let (background, border, foreground) = (palette.card.rgba(), palette.border, palette.page_fg.rgba());
            move |card, _, _, cx| cx.new(|_| CardPreview { title: card.title.clone(), background, border, foreground })
        })
        .child(top)
        .child(title);
    let body = if chips.is_empty() { body } else { body.child(div().flex().flex_wrap().gap_1().children(chips)) };
    let body = body.test_support();
    menu::context(body, cx.weak_entity(), task_items(workspace, task)).into_any_element()
}
