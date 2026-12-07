//! UI test headless: store `:memory:` berisi `samples/sample-data.json`, window lebar supaya
//! semua lane muat tanpa scroll.

use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, ElementId, ElementInputHandler, Entity, Point, ScrollDelta, TestAppContext,
    Window, WindowBounds, WindowOptions, point, px, size,
};
use openboard_core::{ImportMode, ProjectStore, TaskItem};

use crate::env::Appearance;
use crate::workspace::Workspace;

const SAMPLE: &str = include_str!("../../samples/sample-data.json");

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    open_sized(cx, 3000.0, 1000.0)
}

fn open_sized(cx: &mut TestAppContext, width: f32, height: f32) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(gpui_kit::init);
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    cx.update(|cx| {
        let bounds = Bounds { origin: Point::default(), size: size(px(width), px(height)) };
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        let (window, workspace) = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(store, Appearance::Light, "Segoe UI".into(), window, cx))
        })
        .expect("buka window test");
        (window, workspace)
    })
}

fn name(prefix: &str, id: &str) -> ElementId {
    ElementId::Name(format!("{prefix}-{id}").into())
}

/// Semua lane project yang tampil terlihat, dan tiap card yang terlihat ada di lane-nya.
fn assert_board(window: &mut Window, workspace: &Workspace) {
    assert!(!workspace.lanes.is_empty(), "project {} tanpa lane", workspace.pid);
    for lane in &workspace.lanes {
        assert!(window.find(name("lane", &lane.id)).visible(), "lane {} tidak terlihat", lane.name);
    }
    let mut seen = 0;
    for task in &workspace.tasks {
        let Some(card) = window.try_find(name("card", &task.id)) else { continue };
        if !card.visible() {
            continue;
        }
        seen += 1;
        assert!(
            card.path().contains(&name("lane", &task.lane_id)),
            "card {} bukan di lane-nya: {:?}",
            task.title,
            card.path()
        );
    }
    assert!(seen > 0, "tidak ada card yang terlihat");
}

#[gpui_kit::test]
fn board_shows_every_lane(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let workspace = workspace.read(cx);
        assert_eq!(workspace.pid, workspace.projects[0].id);
        assert_board(window, workspace);
    })
    .unwrap();
}

#[gpui_kit::test]
fn sidebar_switches_project(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let second = cx.update(|cx| {
        let projects = &workspace.read(cx).projects;
        assert!(projects.len() >= 2, "sample butuh minimal dua project");
        projects[1].id.clone()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let before: Vec<String> = workspace.read(cx).lanes.iter().map(|l| l.id.clone()).collect();
        window.click(name("project", &second), cx);
        window.render_frame(cx);
        let workspace = workspace.read(cx);
        assert_eq!(workspace.pid, second);
        assert_board(window, workspace);
        // Lane project pertama sudah tidak ada di board.
        for id in before {
            assert!(window.try_find(name("lane", &id)).is_none_or(|lane| !lane.visible()));
        }
    })
    .unwrap();
}

/// Window sempit: lane terakhir di luar layar, scroll horizontal board menggesernya ke kiri.
#[gpui_kit::test]
fn board_scrolls_horizontally(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 1280.0, 800.0);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let last = workspace.read(cx).lanes.last().expect("ada lane").id.clone();
        let before = window.find(name("lane", &last)).bounds().left();
        window.scroll("board", ScrollDelta::Pixels(point(px(-1500.0), px(0.0))), cx);
        window.render_frame(cx);
        let after = window.find(name("lane", &last)).bounds().left();
        assert!(after < before, "board tidak scroll: {before:?} -> {after:?}");
    })
    .unwrap();
}

/// Id task di lane `lane_id`, urut seperti di store.
fn lane_order(workspace: &Workspace, lane_id: &str) -> Vec<String> {
    let tasks: Vec<TaskItem> = workspace.store.tasks(workspace.pid.clone()).expect("tasks");
    tasks.into_iter().filter(|t| t.lane_id == lane_id).map(|t| t.id).collect()
}

/// Lane pertama yang punya minimal `min` card.
fn lane_with_cards(workspace: &Workspace, min: usize) -> String {
    workspace
        .lanes
        .iter()
        .find(|lane| workspace.tasks.iter().filter(|t| t.lane_id == lane.id).count() >= min)
        .unwrap_or_else(|| panic!("tidak ada lane dengan {min} card"))
        .id
        .clone()
}

#[gpui_kit::test]
fn drag_moves_card_to_lane(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let (task, target) = {
            let ws = workspace.read(cx);
            let from = lane_with_cards(ws, 1);
            let from_status = ws.lanes.iter().find(|l| l.id == from).unwrap().status;
            let target = ws.lanes.iter().find(|l| l.status != from_status).expect("lane dengan status lain");
            let task = ws.tasks.iter().find(|t| t.lane_id == from).unwrap().id.clone();
            (task, target.clone())
        };
        window.drag_to(name("card", &task), name("lane", &target.id), cx);
        window.render_frame(cx);
        let ws = workspace.read(cx);
        let stored = ws.store.tasks(ws.pid.clone()).unwrap().into_iter().find(|t| t.id == task).expect("task di store");
        assert_eq!(stored.lane_id, target.id);
        assert_eq!(stored.status, target.status);
        assert!(window.find(name("card", &task)).path().contains(&name("lane", &target.id)));
    })
    .unwrap();
}

#[gpui_kit::test]
fn drag_reorders_in_lane(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let lane = lane_with_cards(workspace.read(cx), 3);
        let before = lane_order(workspace.read(cx), &lane);

        // Klik tanpa gerak tidak memindahkan apa pun.
        window.click(name("card", &before[0]), cx);
        window.render_frame(cx);
        assert_eq!(lane_order(workspace.read(cx), &lane), before);

        let first = window.find(name("card", &before[0])).bounds();
        let second = window.find(name("card", &before[1])).bounds();
        let to = point(second.center().x, second.center().y + px(5.0));
        window.drag(first.center(), to, cx);
        window.render_frame(cx);
        let mut expected = before.clone();
        expected.swap(0, 1);
        assert_eq!(lane_order(workspace.read(cx), &lane), expected);
    })
    .unwrap();
}

/// Jalankan `f` di window. Event entity (mis. `InputEvent`) baru dikirim saat update terluar
/// selesai, jadi tiap langkah yang menunggu event harus `step` tersendiri.
fn step<R>(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    f: impl FnOnce(&mut Window, &mut gpui_kit::App) -> R,
) -> R {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let result = f(window, cx);
        window.render_frame(cx);
        result
    })
    .unwrap()
}

fn task_count(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> usize {
    cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.tasks(ws.pid.clone()).unwrap().len()
    })
}

#[gpui_kit::test]
fn new_task_saves_unicode(cx: &mut TestAppContext) {
    const TITLE: &str = "Halo 👩‍🚀 中文 日本語 한국어";
    let (handle, workspace) = open(cx);
    let lane = cx.update(|cx| workspace.read(cx).lanes[0].id.clone());
    step(cx, handle, |window, cx| window.click(name("new-task", &lane), cx));
    step(cx, handle, |window, cx| {
        assert!(window.find(name("new-task-input", &lane)).visible());
        window.input(TITLE, cx);
        window.press("enter", cx);
    });
    cx.update(|cx| {
        let ws = workspace.read(cx);
        let created: Vec<TaskItem> =
            ws.store.tasks(ws.pid.clone()).unwrap().into_iter().filter(|t| t.title == TITLE).collect();
        assert_eq!(created.len(), 1, "task unicode tidak tersimpan persis");
        assert_eq!(created[0].lane_id, lane);
        // Field tetap terbuka dan kosong untuk task berikutnya.
        let state = ws.new_task.as_ref().expect("field tetap terbuka").state.clone();
        assert_eq!(state.read(cx).value().as_ref(), "");
    });
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| {
        assert!(window.find(name("new-task", &lane)).visible());
    });
    cx.update(|cx| assert!(workspace.read(cx).new_task.is_none(), "Escape tidak menutup field"));
}

#[gpui_kit::test]
fn ime_composition_commits(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let lane = cx.update(|cx| workspace.read(cx).lanes[0].id.clone());
    let before = task_count(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("new-task", &lane), cx));
    let state = cx.update(|cx| workspace.read(cx).new_task.as_ref().expect("field terbuka").state.clone());
    let bounds = step(cx, handle, |window, _| window.find(name("new-task-input", &lane)).bounds());
    let handler = || ElementInputHandler::new(bounds, state.clone());
    step(cx, handle, |window, cx| {
        let mut ime = TestInput::new(handler(), window);
        ime.compose_text(None, "に", Some(1..1), cx);
        ime.compose_text(None, "にほん", Some(3..3), cx);
    });
    assert!(cx.update(|cx| state.read(cx).is_composing()));
    // Enter saat masih komposisi tidak membuat task.
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(task_count(&workspace, cx), before, "task dibuat saat IME masih komposisi");

    step(cx, handle, |window, cx| TestInput::new(handler(), window).commit_text("日本", cx));
    cx.update(|cx| {
        assert_eq!(state.read(cx).value().as_ref(), "日本");
        assert!(!state.read(cx).is_composing());
    });
    assert_eq!(task_count(&workspace, cx), before, "commit IME tidak boleh membuat task");

    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(task_count(&workspace, cx), before + 1);
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(ws.store.tasks(ws.pid.clone()).unwrap().iter().any(|t| t.title == "日本" && t.lane_id == lane));
    });
}
