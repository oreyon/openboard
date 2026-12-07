//! UI test headless: store `:memory:` berisi `samples/sample-data.json`, window lebar supaya
//! semua lane muat tanpa scroll.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, ElementId, Entity, Point, ScrollDelta, TestAppContext, Window, WindowBounds,
    WindowOptions, point, px, size,
};
use openboard_core::{ImportMode, ProjectStore};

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
