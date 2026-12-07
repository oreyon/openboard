//! UI test headless: store `:memory:` berisi `samples/sample-data.json`, window lebar supaya
//! semua lane muat tanpa scroll.

use gpui_kit::Focusable as _;
use gpui_kit::test::{TestInput, TestWindowExt};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, ElementId, ElementInputHandler, Entity, FocusHandle, Point, ScrollDelta,
    TestAppContext, Window, WindowBounds, WindowOptions, point, px, size,
};
use openboard_core::{ImportMode, ProjectStore, TaskItem, TaskStatus};

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;

use crate::dialogs::Dialog;
use crate::env::{Appearance, Options};
use crate::state::Filter;
use crate::workspace::Workspace;

const SAMPLE: &str = include_str!("../../samples/sample-data.json");

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Workspace>) {
    open_sized(cx, 3000.0, 1000.0)
}

fn open_sized(cx: &mut TestAppContext, width: f32, height: f32) -> (AnyWindowHandle, Entity<Workspace>) {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    open_with(cx, store, options(), width, height)
}

/// Options test: terang, hari tetap 2026-11-18, tanpa file settings.
fn options() -> Options {
    Options { appearance: Some(Appearance::Light), today: Some(date(2026, 11, 18)), ..Options::default() }
}

fn open_with(
    cx: &mut TestAppContext,
    store: Arc<ProjectStore>,
    options: Options,
    width: f32,
    height: f32,
) -> (AnyWindowHandle, Entity<Workspace>) {
    cx.update(gpui_kit::init);
    cx.update(crate::parts::init);
    cx.update(crate::dialogs::init);
    cx.update(crate::panel::init);
    cx.update(crate::pickers::init);
    cx.update(crate::notes::init);
    cx.update(crate::palette::init);
    cx.update(crate::shortcuts::init);
    let (window, workspace) = cx.update(|cx| {
        let bounds = Bounds { origin: Point::default(), size: size(px(width), px(height)) };
        let window_options =
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        let (window, workspace) = gpui_kit::open_window(window_options, cx, |window, cx| {
            cx.new(|cx| Workspace::new(store, options, "Segoe UI".into(), window, cx))
        })
        .expect("buka window test");
        (window, workspace)
    });
    // Window aktif seperti di app: tanpa ini gpui tidak mengirim focus event (blur).
    cx.update_window(window, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    (window, workspace)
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

#[gpui_kit::test]
fn drag_reorders_in_scrolled_lane(cx: &mut TestAppContext) {
    // Window pendek supaya lane bisa di-scroll.
    let (handle, workspace) = open_sized(cx, 3000.0, 500.0);
    let lane = cx.update(|cx| lane_with_cards(workspace.read(cx), 1));
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            for n in 0..8 {
                let result = w.store.create_task(lane.clone(), format!("Tambahan {n}"), false);
                assert!(w.act(result, cx).is_some());
            }
        })
    });
    let list = cx.update(|cx| workspace.read(cx).scroll(format!("lane-list-{lane}")));
    step(cx, handle, |window, _| {
        list.set_offset(point(px(0.0), -list.max_offset().y));
        window.refresh();
    });
    step(cx, handle, |window, cx| {
        let before = lane_order(workspace.read(cx), &lane);
        // Dua card terakhir yang tampil utuh.
        let k = before.len() - 2;
        let first = window.find(name("card", &before[k])).bounds();
        let second = window.find(name("card", &before[k + 1])).bounds();
        assert!(first.top() >= list.bounds().top() && second.bottom() <= list.bounds().bottom());
        assert!(-list.offset().y > first.size.height * 2.0, "scroll terlalu kecil untuk menggeser index");
        window.drag(first.center(), point(second.center().x, second.center().y + px(5.0)), cx);
        window.render_frame(cx);
        let mut expected = before.clone();
        expected.swap(k, k + 1);
        assert_eq!(lane_order(workspace.read(cx), &lane), expected);
    });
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

/// Task Done yang selesai lebih dari 30 hari sebelum "hari ini" hilang dari lane; `done=0` menampilkannya.
#[gpui_kit::test]
fn done_window_hides_old(cx: &mut TestAppContext) {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let project = store.projects(false).unwrap().remove(0);
    let done = store.lanes(project.id.clone()).unwrap().into_iter().find(|l| l.status == TaskStatus::Done).unwrap();
    let task = store.create_task(done.id.clone(), "Finished long ago".into(), false).unwrap();
    let completed = task.completed_at.expect("task di lane Done punya completed_at");
    let finished = Timestamp::from_millisecond(completed).unwrap().to_zoned_datetime(TimeZone::system()).date();
    let shown = |workspace: &Workspace| workspace.shown(&done).iter().any(|t| t.id == task.id);

    // Masih dalam 30 hari: tampil.
    let near = Options { today: Some(finished.checked_add(jiff::ToSpan::days(29)).unwrap()), ..options() };
    let (_, workspace) = open_with(cx, store.clone(), near, 3000.0, 1000.0);
    cx.update(|cx| assert!(shown(workspace.read(cx))));

    let far = Options { today: Some(finished.checked_add(jiff::ToSpan::days(40)).unwrap()), ..options() };
    let (_, workspace) = open_with(cx, store, far, 3000.0, 1000.0);
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.pid, project.id);
        assert!(!shown(ws), "task Done lama masih tampil");
    });
    workspace.update(cx, |ws, _| ws.settings.done = 0);
    cx.update(|cx| assert!(shown(workspace.read(cx)), "done=0 harus menampilkan semua"));
}

/// Koneksi kedua (agent) menulis ke file store; polling 1 detik me-reload workspace.
#[gpui_kit::test]
fn agent_change_reloads(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-test-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("store.sqlite").to_string_lossy().to_string();
    let store = ProjectStore::open(path.clone()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let log = folder.join("reload.log");
    let opts = Options { reload_log: Some(log.clone()), ..options() };
    let (handle, workspace) = open_with(cx, store, opts, 3000.0, 1000.0);
    workspace.update(cx, |ws, cx| ws.start_polling(cx));
    let lane = cx.update(|cx| workspace.read(cx).lanes[0].id.clone());

    let agent = ProjectStore::open(path).expect("koneksi kedua");
    let task = agent.create_task(lane, "From the agent".into(), false).unwrap();
    cx.update(|cx| assert!(!workspace.read(cx).tasks.iter().any(|t| t.id == task.id)));

    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|cx| assert!(workspace.read(cx).tasks.iter().any(|t| t.id == task.id), "task agent belum muncul"));
    step(cx, handle, |_, _| ());
    step(cx, handle, |_, _| ());
    let lines = std::fs::read_to_string(&log).unwrap_or_default();
    drop(agent);
    drop(workspace);
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(lines.lines().count(), 1, "reload log: {lines:?}");
}

fn sample_store() -> Arc<ProjectStore> {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    store
}

fn component_dark(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| gpui_kit::component::Theme::global(cx).is_dark())
}

#[gpui_kit::test]
fn component_theme_follows_appearance(cx: &mut TestAppContext) {
    let dark = Options { appearance: Some(Appearance::Dark), ..options() };
    open_with(cx, sample_store(), dark, 1200.0, 800.0);
    assert!(component_dark(cx));
    open_with(cx, sample_store(), options(), 1200.0, 800.0);
    assert!(!component_dark(cx));

    // Tanpa override: Settings yang menentukan, dan accent ikut ke `primary`.
    let (handle, workspace) = open_with(cx, sample_store(), Options { appearance: None, ..options() }, 1200.0, 800.0);
    step(cx, handle, |window, cx| workspace.update(cx, |w, cx| w.set_appearance(2, window, cx)));
    assert!(component_dark(cx));
    step(cx, handle, |window, cx| workspace.update(cx, |w, cx| w.set_accent("pink".into(), window, cx)));
    let primary = cx.update(|cx| gpui_kit::component::Theme::global(cx).primary);
    let pink: gpui_kit::Hsla = crate::theme::Rgb::token("pink", true).rgba().into();
    assert_eq!(primary, pink);
    step(cx, handle, |window, cx| workspace.update(cx, |w, cx| w.set_appearance(1, window, cx)));
    assert!(!component_dark(cx));
}

#[gpui_kit::test]
fn prompt_returns_text(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let got: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
    let open_prompt = |cx: &mut TestAppContext| {
        let got = got.clone();
        step(cx, handle, |window, cx| {
            workspace.update(cx, |w, cx| {
                w.prompt("Rename", "Old name", move |_, text, _, _| got.borrow_mut().push(text), window, cx)
            })
        });
    };

    // Teks awal terpilih, jadi ketikan menggantinya; hasil di-trim.
    open_prompt(cx);
    step(cx, handle, |window, cx| {
        assert!(window.find("dialog-input").visible());
        window.input("  Nama baru 👋  ", cx);
        window.press("enter", cx);
    });
    assert_eq!(*got.borrow(), ["Nama baru 👋"]);
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_none()));
    step(cx, handle, |window, _| assert!(window.try_find("dialog").is_none()));

    // Kosong menutup tanpa menyimpan.
    open_prompt(cx);
    step(cx, handle, |window, cx| {
        window.input("   ", cx);
        window.press("enter", cx);
    });
    assert_eq!(got.borrow().len(), 1);
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_none()));

    // Escape dan Cancel juga tidak menyimpan; OK menyimpan.
    open_prompt(cx);
    step(cx, handle, |window, cx| window.press("escape", cx));
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_none(), "Escape tidak menutup prompt"));
    open_prompt(cx);
    step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
    open_prompt(cx);
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert_eq!(*got.borrow(), ["Nama baru 👋", "Old name"]);
}

#[gpui_kit::test]
fn confirm_runs_only_on_confirm(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let count = std::rc::Rc::new(std::cell::Cell::new(0));
    let open_confirm = |cx: &mut TestAppContext| {
        let count = count.clone();
        step(cx, handle, |window, cx| {
            workspace.update(cx, |w, cx| {
                w.confirm(
                    "Delete this label?",
                    "It comes off every work item.",
                    "Delete",
                    move |_, _, _| count.set(count.get() + 1),
                    window,
                    cx,
                )
            })
        });
    };
    let closed = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).dialog.is_none());

    open_confirm(cx);
    step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
    assert!(closed(cx));
    open_confirm(cx);
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(closed(cx), "Escape tidak menutup konfirmasi");
    open_confirm(cx);
    // Klik di latar tidak menjalankan apa pun dan tidak menembus ke halaman.
    step(cx, handle, |window, cx| window.click("dialog-backdrop", cx));
    assert_eq!(count.get(), 0);
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert_eq!(count.get(), 1);
    assert!(closed(cx));
}

#[gpui_kit::test]
fn store_error_is_shown(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            let result = w.store.create_task("lane-yang-tidak-ada".into(), "x".into(), false);
            assert!(w.act(result, cx).is_none());
        })
    });
    let message = cx.update(|cx| workspace.read(cx).error.clone()).expect("error tersimpan");
    assert!(!message.is_empty());
    step(cx, handle, |window, cx| {
        assert!(window.find("error").visible());
        window.click("error-ok", cx);
    });
    cx.update(|cx| assert!(workspace.read(cx).error.is_none()));
    step(cx, handle, |window, _| assert!(window.try_find("error").is_none()));
}

/// View kecil yang memasang menu bersama ke div ber-id (klik kanan) dan tombol `dots`.
struct MenuProbe {
    workspace: gpui_kit::WeakEntity<Workspace>,
}

impl gpui_kit::Render for MenuProbe {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl gpui_kit::IntoElement {
        use gpui_kit::*;
        let items = || {
            vec![
                crate::menu::MenuItem::new("Rename", |w: &mut Workspace, _, _| w.error = Some("renamed".into())),
                crate::menu::MenuItem::danger("Delete", |w: &mut Workspace, _, _| w.error = Some("deleted".into())),
            ]
        };
        div()
            .size_full()
            .child(crate::menu::context(
                div().id("menu-target").test_support().size(px(200.0)),
                self.workspace.clone(),
                items(),
            ))
            .child(crate::menu::dots_tip("menu-dots", "Menu", true, self.workspace.clone(), items()))
    }
}

#[gpui_kit::test]
fn menu_runs_item(cx: &mut TestAppContext) {
    let (_, workspace) = open(cx);
    let weak = workspace.downgrade();
    let handle = cx.update(|cx| {
        let bounds = Bounds { origin: Point::default(), size: size(px(600.0), px(600.0)) };
        let window_options =
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        gpui_kit::open_window(window_options, cx, |_, cx| cx.new(|_| MenuProbe { workspace: weak })).expect("probe").0
    });
    let error = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).error.clone());

    // Klik kanan membuka menu; item pertama dijalankan lewat keyboard.
    step(cx, handle, |window, cx| window.right_click("menu-target", cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu klik kanan tidak terbuka"));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(error(cx).as_deref(), Some("renamed"));

    // Tombol dots membuka daftar yang sama.
    step(cx, handle, |window, cx| window.click("menu-dots", cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu dots tidak terbuka"));
}

#[gpui_kit::test]
fn sidebar_opens_every_view(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open(cx);
    for view in [View::Home, View::Overview, View::Items, View::Modules, View::Labels] {
        step(cx, handle, |window, cx| window.click(name("nav", view.slug()), cx));
        cx.update(|cx| assert_eq!(workspace.read(cx).view, view));
        step(cx, handle, |window, _| {
            assert!(window.find(name("page", view.slug())).visible(), "page-{} tidak terlihat", view.slug());
        });
    }
    // Archived dibuka lewat menu project di header: Change Icon…, Edit Theme…, Project Settings…,
    // Move right, Archived work items.
    step(cx, handle, |window, cx| window.click("project-menu", cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible()));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).view, View::Archived));
    step(cx, handle, |window, _| assert!(window.find("page-archived").visible()));
}

#[gpui_kit::test]
fn sidebar_module_filters_board(cx: &mut TestAppContext) {
    use crate::state::{Filter, View};
    let (handle, workspace) = open(cx);
    // Module yang punya task, supaya board tidak kosong.
    let module = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.modules
            .iter()
            .find(|m| ws.tasks.iter().any(|t| t.module_id.as_ref() == Some(&m.id)))
            .expect("sample butuh module dengan task")
            .id
            .clone()
    });
    step(cx, handle, |window, cx| window.click("nav-overview", cx));
    step(cx, handle, |window, cx| window.click(name("side-module", &module), cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.view, View::Items);
        assert_eq!(ws.filter, Filter::module(&module));
    });
    step(cx, handle, |window, cx| {
        let ws = workspace.read(cx);
        let mut seen = 0;
        for task in &ws.tasks {
            let shown = window.try_find(name("card", &task.id)).is_some_and(|c| c.visible());
            if task.module_id.as_ref() == Some(&module) {
                seen += usize::from(shown);
            } else {
                assert!(!shown, "card {} di luar module tetap tampil", task.title);
            }
        }
        assert!(seen > 0, "tidak ada card module yang terlihat");
    });
    // Tab lain menghapus filter.
    step(cx, handle, |window, cx| window.click("nav-items", cx));
    cx.update(|cx| assert!(!workspace.read(cx).filter.active()));
}

#[gpui_kit::test]
fn sidebar_pins(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let pins = cx.update(|cx| workspace.read(cx).pins.clone());
    assert!(pins.len() >= 2, "sample butuh dua pin di project pertama");
    for pin in &pins {
        step(cx, handle, |window, _| {
            assert!(window.find(name("pin", &pin.id)).visible(), "pin {} tidak terlihat", pin.id)
        });
    }
    // Pin pertama: menu berisi Move down lalu Unpin.
    let first = pins[0].clone();
    step(cx, handle, |window, cx| window.right_click(name("pin", &first.id), cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu pin tidak terbuka"));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    let left = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.pins(ws.pid.clone()).unwrap()
    });
    assert_eq!(left.len(), pins.len() - 1);
    assert!(!left.iter().any(|p| p.id == first.id), "pin masih ada di store");
    step(cx, handle, |window, _| assert!(window.try_find(name("pin", &first.id)).is_none()));
}

#[gpui_kit::test]
fn sidebar_hidden_by_setting(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, _| assert!(window.find("nav-home").visible()));
    cx.update(|cx| {
        workspace.update(cx, |ws, cx| {
            ws.settings.sidebar = false;
            cx.notify();
        })
    });
    step(cx, handle, |window, _| {
        assert!(window.try_find("nav-home").is_none_or(|row| !row.visible()));
        assert!(window.find("page-items").visible());
    });
}

/// Lane yang tampil di board dan card pertamanya.
fn shown_card(workspace: &Workspace, lane: usize) -> (String, String) {
    let lane = &workspace.lanes[lane];
    let task = workspace.shown(lane).first().map(|t| t.id.clone()).expect("lane tanpa card");
    (lane.id.clone(), task)
}

fn stored_task(workspace: &Entity<Workspace>, cx: &mut TestAppContext, id: &str) -> Option<TaskItem> {
    cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.tasks(ws.pid.clone()).unwrap().into_iter().find(|t| t.id == id)
    })
}

#[gpui_kit::test]
fn card_menu_moves_and_archives(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (lanes, task) = cx.update(|cx| {
        let ws = workspace.read(cx);
        (ws.lanes.clone(), shown_card(ws, 0).1)
    });
    // Item pertama: Move to lane kedua (lane sendiri tidak ditawarkan).
    step(cx, handle, |window, cx| window.right_click(name("card", &task), cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu card tidak terbuka"));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    let moved = stored_task(&workspace, cx, &task).expect("task hilang");
    assert_eq!(moved.lane_id, lanes[1].id);
    step(cx, handle, |window, _| {
        assert!(window.find(name("card", &task)).path().contains(&name("lane", &lanes[1].id)))
    });

    // Lalu Archive: lewati Move to (lane lain) dan Pin to sidebar.
    step(cx, handle, |window, cx| window.right_click(name("card", &task), cx));
    for _ in 0..lanes.len() + 1 {
        step(cx, handle, |window, cx| window.press("down", cx));
    }
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(stored_task(&workspace, cx, &task).is_none(), "task masih ada di board");
    let archived = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.archived_tasks(ws.pid.clone()).unwrap()
    });
    assert!(archived.iter().any(|t| t.id == task), "task tidak ter-archive");
    step(cx, handle, |window, _| assert!(window.try_find(name("card", &task)).is_none()));
}

#[gpui_kit::test]
fn lane_menu_renames(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let lane = cx.update(|cx| workspace.read(cx).lanes[1].id.clone());
    step(cx, handle, |window, cx| window.click(name("lane-menu", &lane), cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu lane tidak terbuka"));
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    step(cx, handle, |window, cx| {
        assert!(window.find("dialog-input").visible(), "prompt rename tidak terbuka");
        window.input("Ready 🚀", cx);
        window.press("enter", cx);
    });
    let renamed = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.lanes(ws.pid.clone()).unwrap().into_iter().find(|l| l.id == lane).unwrap().name
    });
    assert_eq!(renamed, "Ready 🚀");
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_none()));
}

#[gpui_kit::test]
fn new_task_at_top(cx: &mut TestAppContext) {
    const TITLE: &str = "Paling atas";
    let (handle, workspace) = open(cx);
    let lane = cx.update(|cx| lane_with_cards(workspace.read(cx), 2));
    step(cx, handle, |window, cx| window.click(name("lane-add", &lane), cx));
    step(cx, handle, |window, cx| {
        assert!(window.find(name("new-task-input", &lane)).visible());
        window.input(TITLE, cx);
        window.press("enter", cx);
    });
    let (order, created) = cx.update(|cx| {
        let ws = workspace.read(cx);
        let created = ws.store.tasks(ws.pid.clone()).unwrap().into_iter().find(|t| t.title == TITLE).expect("task");
        (lane_order(ws, &lane), created.id)
    });
    assert_eq!(order[0], created, "task baru tidak di paling atas");
    step(cx, handle, |window, _| {
        assert!(window.find(name("card", &created)).path().contains(&name("lane", &lane)));
    });
}

#[gpui_kit::test]
fn list_shows_lanes_and_tasks(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("mode-list", cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(ws.list && ws.settings.list, "mode List tidak tersimpan");
    });
    let shown: Vec<String> = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.lanes.iter().flat_map(|lane| ws.shown(lane)).map(|t| t.id.clone()).collect()
    });
    assert!(!shown.is_empty());
    step(cx, handle, |window, _| {
        assert!(window.try_find("board").is_none(), "board masih tampil di List");
        for id in &shown {
            let row = window.find(name("row", id));
            assert!(row.path().contains(&ElementId::from("page-items")), "baris {id} di luar page-items");
            assert!(window.try_find(name("card", id)).is_none());
        }
    });
    // Klik baris memilih task.
    step(cx, handle, |window, cx| window.click(name("row", &shown[0]), cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).selected.as_deref(), Some(shown[0].as_str())));

    step(cx, handle, |window, cx| window.click("mode-kanban", cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(!ws.list && !ws.settings.list);
    });
    step(cx, handle, |window, _| {
        assert!(window.find(name("card", &shown[0])).visible());
        assert!(window.try_find(name("row", &shown[0])).is_none());
    });
}

#[gpui_kit::test]
fn drag_with_filter_keeps_order(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    // Lane bukan Done dengan minimal tiga task; hanya task ke-1 dan ke-3 yang berlabel.
    let (lane, before, label) = cx.update(|cx| {
        workspace.update(cx, |ws, cx| {
            let lane = ws
                .lanes
                .iter()
                .find(|l| l.status != TaskStatus::Done && ws.tasks.iter().filter(|t| t.lane_id == l.id).count() >= 3)
                .expect("lane dengan tiga task")
                .id
                .clone();
            let label = ws.labels[0].id.clone();
            let before = lane_order(ws, &lane);
            for (i, id) in before.iter().enumerate() {
                let labels = if i == 0 || i == 2 { vec![label.clone()] } else { vec![] };
                ws.store.set_task_labels(id.clone(), labels).expect("set label");
            }
            ws.reload();
            ws.show_items(crate::state::Filter::label(&label), cx);
            (lane, before, label)
        })
    });
    let (first, third) = (before[0].clone(), before[2].clone());
    step(cx, handle, |window, cx| {
        assert!(window.try_find(name("card", &before[1])).is_none(), "filter label tidak menyaring");
        // Card pertama dijatuhkan tepat di atas card ketiga. Index lane utuh = 1 (setelah task
        // tanpa label); index dari card yang tampil saja = 0 dan urutan tidak berubah.
        let target = window.find(name("card", &third)).bounds();
        let from = window.find(name("card", &first)).bounds().center();
        window.drag(from, point(target.center().x, target.center().y - px(5.0)), cx);
    });
    let mut expected: Vec<String> = before.iter().filter(|id| **id != first).cloned().collect();
    let at = expected.iter().position(|id| *id == third).unwrap();
    expected.insert(at, first.clone());
    assert_ne!(expected, before);
    let after = cx.update(|cx| lane_order(workspace.read(cx), &lane));
    assert_eq!(after, expected, "urutan lane utuh rusak (label {label})");
}

/// Card yang terlihat di board, sebagai id task.
fn visible_cards(window: &Window, workspace: &Workspace) -> Vec<String> {
    workspace
        .tasks
        .iter()
        .filter(|t| window.try_find(name("card", &t.id)).is_some_and(|c| c.visible()))
        .map(|t| t.id.clone())
        .collect()
}

/// Type yang dipakai sebagian (bukan semua) task, supaya filter benar-benar menyaring.
fn partial_kind(workspace: &Workspace) -> openboard_core::TaskKind {
    *crate::parts::KINDS
        .iter()
        .find(|k| {
            let n = workspace.tasks.iter().filter(|t| t.kind == **k).count();
            n > 0 && n < workspace.tasks.len()
        })
        .expect("sample butuh type campuran")
}

fn kind_slug(kind: openboard_core::TaskKind) -> String {
    crate::parts::kind_title(kind).to_lowercase().replace(' ', "-")
}

#[gpui_kit::test]
fn filter_menu_filters_board(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let kind = cx.update(|cx| partial_kind(workspace.read(cx)));
    step(cx, handle, |window, cx| window.click("filter-button", cx));
    step(cx, handle, |window, _| assert!(window.find("filter-list").visible(), "popover Filters tidak terbuka"));
    step(cx, handle, |window, cx| window.click(name("filter-kind", &kind_slug(kind)), cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).filter.kinds, vec![kind]));
    step(cx, handle, |window, cx| {
        let ws = workspace.read(cx);
        let seen = visible_cards(window, ws);
        assert!(!seen.is_empty(), "tidak ada card yang lolos filter");
        for id in &seen {
            let task = ws.tasks.iter().find(|t| &t.id == id).unwrap();
            assert_eq!(task.kind, kind, "card {} di luar filter tetap tampil", task.title);
        }
        // Popover tetap terbuka setelah board digambar ulang.
        assert!(window.find("filter-list").visible(), "popover menutup saat board digambar ulang");
    });

    // Label: hanya card dengan label itu.
    let label = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.labels.iter().find(|l| ws.tasks.iter().any(|t| t.label_ids.contains(&l.id))).unwrap().id.clone()
    });
    step(cx, handle, |window, cx| window.click(name("filter-kind", &kind_slug(kind)), cx));
    step(cx, handle, |window, cx| window.click(name("filter-label", &label), cx));
    step(cx, handle, |window, cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.filter.labels, vec![label.clone()]);
        assert!(ws.filter.kinds.is_empty());
        let seen = visible_cards(window, ws);
        assert!(!seen.is_empty());
        for id in &seen {
            assert!(ws.tasks.iter().find(|t| &t.id == id).unwrap().label_ids.contains(&label));
        }
    });

    // Module: pilihan satu, Any melepasnya.
    let module = cx.update(|cx| workspace.read(cx).modules[0].id.clone());
    step(cx, handle, |window, cx| window.click(name("filter-module", &module), cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).filter.module.as_ref(), Some(&module)));
    step(cx, handle, |window, cx| window.click("filter-module-any", cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).filter.module, None));
}

#[gpui_kit::test]
fn filter_clear_shows_all(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let all = step(cx, handle, |window, cx| visible_cards(window, workspace.read(cx)).len());
    let kind = cx.update(|cx| partial_kind(workspace.read(cx)));
    step(cx, handle, |window, cx| window.click("filter-button", cx));
    step(cx, handle, |window, cx| window.click(name("filter-kind", &kind_slug(kind)), cx));
    step(cx, handle, |window, cx| window.click("filter-priority-high", cx));
    let fewer = step(cx, handle, |window, cx| visible_cards(window, workspace.read(cx)).len());
    assert!(fewer < all, "filter tidak menyaring: {fewer} dari {all}");
    step(cx, handle, |window, cx| window.click("filter-clear", cx));
    cx.update(|cx| assert!(!workspace.read(cx).filter.active()));
    let after = step(cx, handle, |window, cx| {
        assert!(window.find("filter-list").visible(), "popover menutup setelah Clear");
        visible_cards(window, workspace.read(cx)).len()
    });
    assert_eq!(after, all);
}

#[gpui_kit::test]
fn filter_resets_on_tab_change(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let kind = cx.update(|cx| partial_kind(workspace.read(cx)));
    step(cx, handle, |window, cx| window.click("filter-button", cx));
    step(cx, handle, |window, cx| window.click(name("filter-kind", &kind_slug(kind)), cx));
    cx.update(|cx| assert!(workspace.read(cx).filter.active()));
    step(cx, handle, |window, cx| window.click("nav-overview", cx));
    cx.update(|cx| assert!(!workspace.read(cx).filter.active(), "filter tidak direset saat pindah tab"));
    step(cx, handle, |window, cx| window.click("nav-items", cx));
    step(cx, handle, |window, cx| {
        let ws = workspace.read(cx);
        assert!(!ws.filter.active());
        let hidden = ws
            .tasks
            .iter()
            .filter(|t| t.kind != kind)
            .any(|t| window.try_find(name("card", &t.id)).is_some_and(|c| c.visible()));
        assert!(hidden, "card type lain belum tampil lagi");
    });
}

#[gpui_kit::test]
fn display_menu_saves_settings(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-display-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("store.sqlite").to_string_lossy().to_string();
    let store = ProjectStore::open(path.clone()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let opts = Options { settings_path: crate::settings::Settings::path_for(&path), ..options() };
    let (handle, workspace) = open_with(cx, store, opts, 3000.0, 1000.0);
    let backlog =
        cx.update(|cx| workspace.read(cx).lanes.iter().find(|l| l.status == TaskStatus::Backlog).unwrap().id.clone());
    let card = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.tasks.iter().find(|t| t.lane_id != backlog).unwrap().id.clone()
    });
    let height =
        |cx: &mut TestAppContext| step(cx, handle, |window, _| window.find(name("card", &card)).bounds().size.height);
    let tall = height(cx);
    step(cx, handle, |window, _| assert!(window.find(name("lane", &backlog)).visible()));

    step(cx, handle, |window, cx| window.click("display-button", cx));
    step(cx, handle, |window, _| assert!(window.find("display-list").visible(), "popover Display tidak terbuka"));
    step(cx, handle, |window, cx| window.click("display-backlog", cx));
    step(cx, handle, |window, cx| window.click("display-compact", cx));
    step(cx, handle, |window, cx| window.click("display-solid", cx));
    step(cx, handle, |window, cx| window.click("display-id", cx));
    step(cx, handle, |window, cx| window.click("display-done-7", cx));
    step(cx, handle, |window, _| {
        assert!(window.try_find(name("lane", &backlog)).is_none_or(|l| !l.visible()), "kolom Backlog masih tampil");
        assert!(window.find("display-list").visible(), "popover menutup saat board digambar ulang");
    });
    assert!(height(cx) < tall, "card Compact tidak lebih pendek");

    let text = std::fs::read_to_string(folder.join("settings")).expect("file settings ditulis");
    let saved = crate::settings::Settings::parse(&text);
    drop(workspace);
    let _ = std::fs::remove_dir_all(&folder);
    assert!(!saved.backlog && saved.dense && saved.solid);
    assert_eq!(saved.show, [false, true, true, true, true]);
    assert_eq!(saved.done, 7);
}

/// Isi grup Home yang benar, dihitung langsung dari store dengan aturan app GTK
/// (`linux/src/pages.rs`, fungsi `home`): `[overdue, due this week, in progress]`.
fn home_expected(store: &ProjectStore) -> [Vec<String>; 3] {
    let (today, week) = ("2026-11-18", "2026-11-25");
    let mut groups: [Vec<String>; 3] = Default::default();
    for project in store.projects(false).unwrap() {
        for task in store.tasks(project.id.clone()).unwrap() {
            let due = task.due_date.as_deref();
            let open = task.status != TaskStatus::Done;
            if open && due.is_some_and(|d| d < today) {
                groups[0].push(task.id.clone());
            }
            if open && due.is_some_and(|d| d >= today && d <= week) {
                groups[1].push(task.id.clone());
            }
            if task.status == TaskStatus::Doing {
                groups[2].push(task.id.clone());
            }
        }
    }
    groups
}

#[gpui_kit::test]
fn home_groups_by_due_date(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 3000.0, 4000.0);
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    let store = cx.update(|cx| workspace.read(cx).store.clone());
    let expected = home_expected(&store);
    let blocks = ["home-overdue", "home-week", "home-doing"];
    step(cx, handle, |window, _| {
        assert!(window.find("page-home").visible());
        for (block, ids) in blocks.iter().zip(&expected) {
            assert!(!ids.is_empty(), "{block} kosong di sample data, test tidak membuktikan apa pun");
            let scoped = window.within(*block);
            for id in ids {
                assert!(scoped.try_find(name("row", id)).is_some(), "task {id} tidak ada di {block}");
            }
            // Tidak ada baris lebih dari yang diharapkan.
            let shown = ids.len();
            let rows: usize = store
                .projects(false)
                .unwrap()
                .iter()
                .flat_map(|p| store.tasks(p.id.clone()).unwrap())
                .filter(|t| scoped.try_find(name("row", &t.id)).is_some())
                .count();
            assert_eq!(rows, shown, "jumlah baris {block}");
        }
    });
}

#[gpui_kit::test]
fn home_opens_project_and_task(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open_sized(cx, 3000.0, 4000.0);
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    let store = cx.update(|cx| workspace.read(cx).store.clone());
    let projects = store.projects(false).unwrap();
    // Kartu project terakhir (bukan yang sedang terbuka) membuka board project itu.
    let target = projects.last().unwrap().clone();
    assert_ne!(cx.update(|cx| workspace.read(cx).pid.clone()), target.id);
    step(cx, handle, |window, cx| window.click(name("home-project", &target.id), cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.pid, target.id);
        assert_eq!(ws.view, View::Items);
    });

    // Baris In progress membuka task di board project-nya, walau project lain sedang terbuka.
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    let doing = home_expected(&store)[2].clone();
    let task = doing
        .iter()
        .flat_map(|id| projects.iter().flat_map(|p| store.tasks(p.id.clone()).unwrap()).find(|t| &t.id == id))
        .find(|t| t.project_id != target.id)
        .expect("ada task In progress di project lain");
    step(cx, handle, |window, cx| window.within("home-doing").click(name("row", &task.id), cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.pid, task.project_id);
        assert_eq!(ws.view, View::Items);
        assert_eq!(ws.selected.as_deref(), Some(task.id.as_str()));
    });
    step(cx, handle, |window, _| assert!(window.find(name("card", &task.id)).visible()));
}

#[gpui_kit::test]
fn overview_counts(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("nav-overview", cx));
    let (pid, lanes, store) = cx.update(|cx| {
        let ws = workspace.read(cx);
        (ws.pid.clone(), ws.lanes.clone(), ws.store.clone())
    });
    let tasks = store.tasks(pid).unwrap();
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
    let overdue = tasks
        .iter()
        .filter(|t| t.status != TaskStatus::Done && t.due_date.as_deref().is_some_and(|d| d < "2026-11-18"))
        .count();
    assert!(done > 0 && done < tasks.len(), "sample harus punya task done dan open");
    let text = crate::pages::overview::summary(&tasks, "2026-11-18");
    assert_eq!(text, format!("{} open, {} done, {} overdue", tasks.len() - done, done, overdue));
    assert_eq!(crate::pages::overview::percent(1, 3), "33%");
    assert_eq!(crate::pages::overview::percent(0, 0), "0%");
    assert!(!lanes.is_empty());
    step(cx, handle, |window, _| {
        assert!(window.find("overview-progress").visible());
        for lane in &lanes {
            assert!(window.within("page-overview").find(name("overview-lane", &lane.id)).visible());
        }
    });
}

/// Buka menu lewat tombol `id`, tekan down `downs` kali, lalu Enter.
fn pick(cx: &mut TestAppContext, handle: AnyWindowHandle, id: ElementId, downs: usize) {
    step(cx, handle, |window, cx| window.click(id, cx));
    step(cx, handle, |window, _| assert!(window.find("popup-menu").visible(), "menu tidak terbuka"));
    for _ in 0..downs {
        step(cx, handle, |window, cx| window.press("down", cx));
    }
    step(cx, handle, |window, cx| window.press("enter", cx));
}

/// Isi prompt yang sedang terbuka dan tekan Enter.
fn type_in_prompt(cx: &mut TestAppContext, handle: AnyWindowHandle, text: &str) {
    step(cx, handle, |window, cx| {
        assert!(window.find("dialog-input").visible(), "prompt tidak terbuka");
        window.input(text, cx);
        window.press("enter", cx);
    });
}

#[gpui_kit::test]
fn modules_create_rename_delete(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("nav-modules", cx));
    let modules = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let ws = workspace.read(cx);
            ws.store.modules(ws.pid.clone()).unwrap()
        })
    };
    let before = modules(cx).len();

    step(cx, handle, |window, cx| window.click("new-module", cx));
    type_in_prompt(cx, handle, "Peluncuran 🚀");
    let created = modules(cx).into_iter().find(|m| m.name == "Peluncuran 🚀").expect("module baru tidak tersimpan");
    assert_eq!(modules(cx).len(), before + 1);
    step(cx, handle, |window, _| assert!(window.find(name("module", &created.id)).visible()));

    // Menu: Show work items, Pin to sidebar, Rename…, Description…, Delete….
    pick(cx, handle, name("module-menu", &created.id), 3);
    type_in_prompt(cx, handle, "Rilis");
    pick(cx, handle, name("module-menu", &created.id), 4);
    type_in_prompt(cx, handle, "Semua yang ikut rilis");
    let edited = modules(cx).into_iter().find(|m| m.id == created.id).unwrap();
    assert_eq!((edited.name.as_str(), edited.description.as_str()), ("Rilis", "Semua yang ikut rilis"));

    // Pin lalu Show work items.
    pick(cx, handle, name("module-menu", &created.id), 2);
    cx.update(|cx| assert!(workspace.read(cx).pins.iter().any(|p| p.item_id == created.id), "module tidak ter-pin"));

    // Delete lewat konfirmasi: Cancel dulu, lalu Delete.
    pick(cx, handle, name("module-menu", &created.id), 5);
    step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
    assert_eq!(modules(cx).len(), before + 1);
    pick(cx, handle, name("module-menu", &created.id), 5);
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert_eq!(modules(cx).len(), before);
    step(cx, handle, |window, _| assert!(window.try_find(name("module", &created.id)).is_none()));

    let first = modules(cx)[0].id.clone();
    pick(cx, handle, name("module-menu", &first), 1);
    cx.update(|cx| assert_eq!(workspace.read(cx).view, crate::state::View::Items));
}

#[gpui_kit::test]
fn labels_create_recolor_delete(cx: &mut TestAppContext) {
    use crate::parts::TOKENS;
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("nav-labels", cx));
    let labels = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let ws = workspace.read(cx);
            ws.store.labels(ws.pid.clone()).unwrap()
        })
    };
    let before = labels(cx).len();

    step(cx, handle, |window, cx| window.click("new-label", cx));
    type_in_prompt(cx, handle, "Penting");
    let created = labels(cx).into_iter().find(|l| l.name == "Penting").expect("label baru tidak tersimpan");
    assert_eq!(created.color, TOKENS[before % TOKENS.len()], "warna tidak bergiliran");
    step(cx, handle, |window, _| assert!(window.find(name("label", &created.id)).visible()));

    // Menu: Rename…, warna selain warna sekarang, Delete….
    pick(cx, handle, name("label-menu", &created.id), 1);
    type_in_prompt(cx, handle, "Mendesak");
    let first_other = *TOKENS.iter().find(|t| **t != created.color).unwrap();
    pick(cx, handle, name("label-menu", &created.id), 2);
    let edited = labels(cx).into_iter().find(|l| l.id == created.id).unwrap();
    assert_eq!((edited.name.as_str(), edited.color.as_str()), ("Mendesak", first_other));

    pick(cx, handle, name("label-menu", &created.id), TOKENS.len() + 1);
    step(cx, handle, |window, _| assert!(window.find("dialog").visible(), "konfirmasi hapus tidak terbuka"));
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert_eq!(labels(cx).len(), before);
    step(cx, handle, |window, _| assert!(window.try_find(name("label", &created.id)).is_none()));
}

#[gpui_kit::test]
fn archived_restore(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (task, other) = cx.update(|cx| {
        workspace.update(cx, |ws, cx| {
            let (task, other) = (ws.tasks[0].id.clone(), ws.tasks[1].id.clone());
            ws.store.archive_task(task.clone()).unwrap();
            ws.store.archive_task(other.clone()).unwrap();
            ws.reload();
            ws.go(crate::state::View::Archived, cx);
            (task, other)
        })
    });
    step(cx, handle, |window, _| {
        assert!(window.within("page-archived").find(name("archived", &task)).visible());
        assert!(window.find(name("archived", &other)).visible());
    });

    step(cx, handle, |window, cx| window.click(name("restore", &task), cx));
    assert!(stored_task(&workspace, cx, &task).is_some(), "task tidak kembali ke board");
    step(cx, handle, |window, _| assert!(window.try_find(name("archived", &task)).is_none()));

    // Delete hanya lewat konfirmasi.
    step(cx, handle, |window, cx| window.click(name("delete", &other), cx));
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    let archived = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.archived_tasks(ws.pid.clone()).unwrap()
    });
    assert!(!archived.iter().any(|t| t.id == other), "task tidak terhapus");
    assert!(stored_task(&workspace, cx, &other).is_none());
    step(cx, handle, |window, _| assert!(window.find("page-archived").visible()));
}

// ---- Panel task (F3.1) ----

/// Card pertama di lane pertama dan kedua.
fn two_cards(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> (String, String) {
    cx.update(|cx| {
        let ws = workspace.read(cx);
        let first = shown_card(ws, 0).1;
        let second =
            ws.lanes.iter().skip(1).find_map(|l| ws.shown(l).first().map(|t| t.id.clone())).expect("card kedua");
        (first, second)
    })
}

type PanelStates = (Entity<gpui_kit::component::input::InputState>, Entity<crate::notes::NotesEditor>);

fn panel_states(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> PanelStates {
    cx.update(|cx| {
        let panel = workspace.read(cx).panel.as_ref().expect("panel terbuka");
        (panel.title.clone(), panel.notes.clone())
    })
}

fn focus_title(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    let (title, _) = panel_states(workspace, cx);
    step(cx, handle, |window, cx| {
        title.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        })
    });
}

fn focus_notes(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    let (_, notes) = panel_states(workspace, cx);
    step(cx, handle, |window, cx| {
        notes.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(cx);
        })
    });
}

/// Fokus pindah ke root, seperti klik di luar field.
fn blur(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    let root = cx.update(|cx| workspace.read(cx).focus.clone());
    step(cx, handle, |window, cx| window.focus(&root, cx));
}

fn panel_open(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| workspace.read(cx).panel.as_ref().map(|p| p.task_id.clone()))
}

#[gpui_kit::test]
fn panel_opens_and_closes(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, _| {
        for id in ["task-panel", "panel-close", "panel-details", "panel-history", "panel-title", "panel-notes"] {
            assert!(window.find(id).visible(), "{id} tidak terlihat");
        }
    });
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()));

    // Tombol close.
    step(cx, handle, |window, cx| window.click("panel-close", cx));
    step(cx, handle, |window, _| assert!(window.try_find("task-panel").is_none()));
    assert_eq!(panel_open(&workspace, cx), None);

    // Escape tanpa field yang fokus (habis klik card).
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()));
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("task-panel").is_none()));
    assert_eq!(panel_open(&workspace, cx), None);

    // Escape saat title fokus.
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("task-panel").is_none()));
    assert_eq!(panel_open(&workspace, cx), None);

    // Field New task di atas panel: Escape menutup field saja.
    let lane = cx.update(|cx| workspace.read(cx).lanes[0].id.clone());
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, cx| window.click(name("new-task", &lane), cx));
    assert!(cx.update(|cx| workspace.read(cx).new_task.is_some()));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(cx.update(|cx| workspace.read(cx).new_task.is_none()), "Escape tidak menutup field New task");
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()), "Escape field New task ikut menutup panel");

    // Popover Display di atas panel: Escape menutup popover saja.
    step(cx, handle, |window, cx| window.click("display-button", cx));
    step(cx, handle, |window, _| assert!(window.find("display-list").visible(), "popover Display tidak terbuka"));
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("display-list").is_none(), "Escape tidak menutup popover"));
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()), "Escape popover ikut menutup panel");
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(panel_open(&workspace, cx), None);

    // History tab.
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, cx| window.click("panel-history", cx));
    step(cx, handle, |window, _| assert!(window.try_find("panel-notes").is_none(), "notes tampil di History"));
    assert!(cx.update(|cx| workspace.read(cx).history_tab));
}

#[gpui_kit::test]
fn panel_title_saves(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, other) = two_cards(&workspace, cx);
    let original = stored_task(&workspace, cx, &card).unwrap().title;
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));

    // Enter.
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Judul Enter", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().title, "Judul Enter");

    // Blur.
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Judul Blur", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().title, "Judul Enter");
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().title, "Judul Blur");

    // Klik card lain menyimpan sebelum panel berganti.
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Judul Pindah", cx));
    step(cx, handle, |window, cx| window.click(name("card", &other), cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().title, "Judul Pindah");
    assert_eq!(panel_open(&workspace, cx), Some(other.clone()));

    // Title kosong tidak ditulis; field kembali ke nilai tersimpan.
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("backspace", cx));
    let (title, _) = panel_states(&workspace, cx);
    assert_eq!(cx.update(|cx| title.read(cx).value().to_string()), "");
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().title, "Judul Pindah");
    assert_eq!(cx.update(|cx| title.read(cx).value().to_string()), "Judul Pindah");
    assert_ne!(original, "Judul Pindah");
}

#[gpui_kit::test]
fn panel_notes_autosave(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Catatan satu", cx));
    cx.run_until_parked();
    assert_ne!(stored_task(&workspace, cx, &card).unwrap().notes, "Catatan satu", "tersimpan sebelum 2 detik");
    cx.executor().advance_clock(Duration::from_millis(2100));
    cx.run_until_parked();
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "Catatan satu");

    // Ketikan berikutnya tersimpan oleh Escape tanpa menunggu timer.
    step(cx, handle, |window, cx| window.input(" dua", cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(panel_open(&workspace, cx), None);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "Catatan satu dua");
}

#[gpui_kit::test]
fn panel_keeps_agent_edit(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    let (title, notes) = panel_states(&workspace, cx);

    // User mengetik di notes tanpa menyimpan; agent mengubah title dan notes.
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Notes user", cx));
    let agent_edit = |cx: &mut TestAppContext, title: &str, notes: &str| {
        workspace.update(cx, |ws, cx| {
            let mut task = ws.tasks.iter().find(|t| t.id == card).unwrap().clone();
            task.title = title.into();
            task.notes = notes.into();
            ws.store.update_task(task).unwrap();
            ws.reload();
            cx.notify();
        })
    };
    agent_edit(cx, "Title agent", "Notes agent");
    step(cx, handle, |_, _| {});
    // Title belum diubah user: ikut store. Notes sedang diubah: tetap isi user.
    assert_eq!(cx.update(|cx| title.read(cx).value().to_string()), "Title agent");
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "Notes user");

    // Blur notes: notes user menang, title agent tidak tertimpa.
    blur(cx, handle, &workspace);
    let stored = stored_task(&workspace, cx, &card).unwrap();
    assert_eq!(stored.title, "Title agent");
    assert_eq!(stored.notes, "Notes user");

    // Title difokus dan blur tanpa diubah: tidak menimpa edit agent berikutnya.
    focus_title(cx, handle, &workspace);
    agent_edit(cx, "Title agent 2", "Notes agent 2");
    step(cx, handle, |_, _| {});
    blur(cx, handle, &workspace);
    let stored = stored_task(&workspace, cx, &card).unwrap();
    assert_eq!(stored.title, "Title agent 2");
    assert_eq!(stored.notes, "Notes agent 2");
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "Notes agent 2");
}

/// Agent menulis title lewat koneksi lain dan polling belum jalan; user lalu menyimpan notes.
/// `edit_task` harus membaca tulisan agent dulu, bukan menulis title lama dari cache.
#[gpui_kit::test]
fn panel_keeps_unpolled_agent_edit(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-unpolled-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("store.sqlite").to_string_lossy().to_string();
    let store = ProjectStore::open(path.clone()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let (handle, workspace) = open_with(cx, store, options(), 3000.0, 1000.0);
    let (card, _) = two_cards(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));

    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Notes user", cx));
    let agent = ProjectStore::open(path).expect("koneksi kedua");
    let mut task = cx.update(|cx| workspace.read(cx).tasks.iter().find(|t| t.id == card).unwrap().clone());
    task.title = "Title agent".into();
    agent.update_task(task).unwrap();
    cx.update(|cx| {
        let cached = workspace.read(cx).tasks.iter().find(|t| t.id == card).unwrap().title.clone();
        assert_ne!(cached, "Title agent", "cache sudah ter-reload, test tidak menguji apa-apa");
    });

    blur(cx, handle, &workspace);
    let pid = cx.update(|cx| workspace.read(cx).pid.clone());
    let stored = agent.tasks(pid).unwrap().into_iter().find(|t| t.id == card).unwrap();
    assert_eq!(stored.title, "Title agent");
    assert_eq!(stored.notes, "Notes user");
    drop(agent);
    drop(workspace);
    let _ = std::fs::remove_dir_all(&folder);
}

#[gpui_kit::test]
fn panel_compact_escape(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 1000.0, 800.0);
    let card = cx.update(|cx| shown_card(workspace.read(cx), 0).1);
    let sidebar_shown = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, cx| workspace.read(cx).sidebar_shown(window)).unwrap()
    };
    assert!(sidebar_shown(cx));
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, _| assert!(window.find("task-panel").visible()));
    assert!(!sidebar_shown(cx), "sidebar tidak memberi tempat ke panel");
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("task-panel").is_none()));
    assert!(sidebar_shown(cx), "sidebar tidak kembali");
}

// ---- Panel task: properti dan History (F3.2) ----

/// Klik card pertama di lane pertama dan kembalikan id-nya.
fn open_first_card(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) -> String {
    let (card, _) = two_cards(workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    assert_eq!(panel_open(workspace, cx), Some(card.clone()));
    card
}

fn history_len(workspace: &Entity<Workspace>, cx: &mut TestAppContext, id: &str) -> usize {
    cx.update(|cx| workspace.read(cx).store.task_history(id.to_string()).unwrap().len())
}

#[gpui_kit::test]
fn panel_sets_lane_kind_priority(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = open_first_card(cx, handle, &workspace);
    step(cx, handle, |window, _| {
        for id in ["panel-status", "panel-kind", "panel-priority", "panel-labels", "panel-module"] {
            assert!(window.find(id).visible(), "{id} tidak terlihat");
        }
    });

    // Status: lane kedua, masuk di akhir lane itu.
    let lane = cx.update(|cx| workspace.read(cx).lanes[1].id.clone());
    pick(cx, handle, "panel-status".into(), 2);
    let task = stored_task(&workspace, cx, &card).unwrap();
    assert_eq!(task.lane_id, lane);
    assert_eq!(
        cx.update(|cx| workspace.read(cx).tasks.iter().rfind(|t| t.lane_id == lane).map(|t| t.id.clone())),
        Some(card.clone())
    );

    // Type yang beda dari sekarang.
    let at = crate::parts::KINDS.iter().position(|k| *k != task.kind).unwrap();
    pick(cx, handle, "panel-kind".into(), at + 1);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().kind, crate::parts::KINDS[at]);

    // Priority yang beda dari sekarang.
    let at = crate::parts::PRIOS.iter().position(|p| *p != task.priority).unwrap();
    pick(cx, handle, "panel-priority".into(), at + 1);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().priority, crate::parts::PRIOS[at]);

    // Nilai yang sama tidak menulis apa pun.
    let before = history_len(&workspace, cx, &card);
    pick(cx, handle, "panel-priority".into(), at + 1);
    pick(cx, handle, "panel-status".into(), 2);
    assert_eq!(history_len(&workspace, cx, &card), before);
    assert_eq!(panel_open(&workspace, cx), Some(card));
}

#[gpui_kit::test]
fn panel_sets_labels(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = open_first_card(cx, handle, &workspace);
    let before = stored_task(&workspace, cx, &card).unwrap().label_ids;
    let labels: Vec<String> = cx.update(|cx| workspace.read(cx).labels.iter().map(|l| l.id.clone()).collect());
    let add: Vec<String> = labels.iter().filter(|l| !before.contains(l)).take(2).cloned().collect();
    assert_eq!(add.len(), 2, "sample butuh dua label yang belum terpasang");

    step(cx, handle, |window, cx| window.click("panel-labels", cx));
    step(cx, handle, |window, _| assert!(window.find("panel-labels-list").visible(), "popover Labels tidak terbuka"));
    for label in &add {
        step(cx, handle, |window, cx| window.click(name("panel-label", label), cx));
    }
    // Belum tersimpan selama popover terbuka.
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().label_ids, before);
    let changes = history_len(&workspace, cx, &card);

    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("panel-labels-list").is_none(), "popover tidak tertutup"));
    let mut saved = stored_task(&workspace, cx, &card).unwrap().label_ids;
    let mut expected = before.clone();
    expected.extend(add.iter().cloned());
    saved.sort();
    expected.sort();
    assert_eq!(saved, expected);
    assert_eq!(history_len(&workspace, cx, &card), changes + 1, "label tersimpan lebih dari sekali");
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()), "Escape popover ikut menutup panel");

    // Centang lalu lepas lagi: tidak ada tulisan.
    step(cx, handle, |window, cx| window.click("panel-labels", cx));
    step(cx, handle, |window, cx| window.click(name("panel-label", &add[0]), cx));
    step(cx, handle, |window, cx| window.click(name("panel-label", &add[0]), cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(history_len(&workspace, cx, &card), changes + 1);

    // Escape berikutnya menutup panel: fokus kembali ke root.
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(panel_open(&workspace, cx), None);
}

fn due_state(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Entity<gpui_kit::component::input::InputState> {
    cx.update(|cx| workspace.read(cx).panel.as_ref().expect("panel terbuka").due.clone())
}

fn type_due(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>, text: &str) {
    let due = due_state(workspace, cx);
    step(cx, handle, |window, cx| {
        due.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        })
    });
    if text.is_empty() {
        step(cx, handle, |window, cx| window.press("backspace", cx));
    } else {
        step(cx, handle, |window, cx| window.input(text, cx));
    }
}

#[gpui_kit::test]
fn panel_sets_due_date(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = open_first_card(cx, handle, &workspace);
    step(cx, handle, |window, _| assert!(window.find("panel-due").visible()));
    let due = due_state(&workspace, cx);
    let error = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).error.clone());

    // Enter menyimpan.
    type_due(cx, handle, &workspace, "2026-12-24");
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().due_date.as_deref(), Some("2026-12-24"));

    // Blur menyimpan.
    type_due(cx, handle, &workspace, "2026-12-25");
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().due_date.as_deref(), Some("2026-12-25"));

    // Tanggal salah: error dari core, field kembali ke nilai tersimpan.
    type_due(cx, handle, &workspace, "2026-02-30");
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(error(cx).is_some(), "tanggal salah tidak menampilkan error");
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().due_date.as_deref(), Some("2026-12-25"));
    assert_eq!(cx.update(|cx| due.read(cx).value().to_string()), "2026-12-25");
    step(cx, handle, |window, cx| window.click("error-ok", cx));
    assert!(error(cx).is_none());
    // Fokus lalu blur tanpa mengetik: error tidak muncul lagi.
    step(cx, handle, |window, cx| due.update(cx, |state, cx| state.focus(window, cx)));
    blur(cx, handle, &workspace);
    assert!(error(cx).is_none(), "blur mengulang error");

    // Kosong berarti tanpa due date.
    type_due(cx, handle, &workspace, "");
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().due_date, None);

    // Task lain dibuka: due date yang diketik ikut tersimpan.
    type_due(cx, handle, &workspace, "2027-01-02");
    let (_, other) = two_cards(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &other), cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().due_date.as_deref(), Some("2027-01-02"));
}

#[gpui_kit::test]
fn panel_sets_module(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = open_first_card(cx, handle, &workspace);
    let modules: Vec<String> = cx.update(|cx| workspace.read(cx).modules.iter().map(|m| m.id.clone()).collect());
    assert!(modules.len() >= 2, "sample butuh dua module");
    let current = stored_task(&workspace, cx, &card).unwrap().module_id;
    let at = modules.iter().position(|m| Some(m) != current.as_ref()).unwrap();

    pick(cx, handle, "panel-module".into(), at + 2);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().module_id.as_ref(), Some(&modules[at]));

    pick(cx, handle, "panel-module".into(), 1);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().module_id, None);

    // "None" lagi tidak menulis apa pun.
    let before = history_len(&workspace, cx, &card);
    pick(cx, handle, "panel-module".into(), 1);
    assert_eq!(history_len(&workspace, cx, &card), before);
}

#[gpui_kit::test]
fn panel_shows_history(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = open_first_card(cx, handle, &workspace);
    let task = stored_task(&workspace, cx, &card).unwrap();
    let at = crate::parts::PRIOS.iter().position(|p| *p != task.priority).unwrap();
    pick(cx, handle, "panel-priority".into(), at + 1);

    step(cx, handle, |window, cx| window.click("panel-history", cx));
    step(cx, handle, |window, _| {
        assert!(window.find("panel-history-list").visible());
        assert!(window.find("panel-change-0").visible());
    });
    let stored = cx.update(|cx| workspace.read(cx).store.task_history(card.clone()).unwrap());
    assert_eq!(stored[0].field, "priority");
    assert_eq!(stored[0].new_value, crate::parts::prio_title(crate::parts::PRIOS[at]));
    let shown = cx.update(|cx| workspace.read(cx).history.clone());
    assert_eq!(shown.first().map(|c| c.field.as_str()), Some("priority"));
    assert_eq!(shown.len(), stored.len());
}

// ---- Editor notes (F3.5) ----

const NOTES_SAMPLE: &str = "# Judul\nParagraf **tebal** dan *miring*\n- [ ] tugas\n`kode`";

/// Tulis notes langsung ke store (seperti agent), lalu buka panel card itu.
fn open_notes(cx: &mut TestAppContext, notes: &str) -> (AnyWindowHandle, Entity<Workspace>, String) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    workspace.update(cx, |ws, cx| {
        let mut task = ws.tasks.iter().find(|t| t.id == card).unwrap().clone();
        task.notes = notes.into();
        ws.store.update_task(task).unwrap();
        ws.reload();
        cx.notify();
    });
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    (handle, workspace, card)
}

/// Baris yang tampil sesuai fokus window saat ini.
fn shown_now(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    notes: &Entity<crate::notes::NotesEditor>,
) -> Vec<String> {
    step(cx, handle, |window, cx| {
        let editor = notes.read(cx);
        let focused = editor.focus_handle(cx).is_focused(window);
        editor.shown(focused).into_iter().map(|l| l.text).collect()
    })
}

fn has_mark(line: &crate::markdown::DisplayLine, range: std::ops::Range<usize>, mark: crate::markdown::Mark) -> bool {
    line.spans.iter().any(|s| s.mark == mark && s.range.start <= range.start && s.range.end >= range.end)
}

#[gpui_kit::test]
fn notes_show_formatted(cx: &mut TestAppContext) {
    use crate::markdown::Mark;
    let (handle, workspace, _) = open_notes(cx, NOTES_SAMPLE);
    let (_, notes) = panel_states(&workspace, cx);
    let lines = cx.update(|cx| notes.read(cx).shown(false));
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0].text, "Judul");
    assert!(has_mark(&lines[0], 0..5, Mark::H1));
    assert_eq!(lines[1].text, "Paragraf tebal dan miring");
    assert!(has_mark(&lines[1], 9..14, Mark::Bold));
    assert!(has_mark(&lines[1], 19..25, Mark::Italic));
    assert!(!lines[1].text.contains('*'));
    assert!(lines[2].text.ends_with("tugas"));
    assert!(lines[2].spans.iter().any(|s| s.mark == Mark::Dim), "checklist tanpa Dim: {:?}", lines[2]);
    assert_eq!(lines[3].text, "kode");
    assert!(has_mark(&lines[3], 0..4, Mark::Code));

    // Layout nyata: heading lebih tinggi dari paragraf.
    step(cx, handle, |_, _| {});
    let heights = cx.update(|cx| notes.read(cx).row_heights());
    assert_eq!(heights.len(), 4, "layout belum ada");
    assert!(heights[0] > heights[1], "H1 {:?} tidak lebih tinggi dari paragraf {:?}", heights[0], heights[1]);
}

#[gpui_kit::test]
fn notes_caret_line_shows_marks(cx: &mut TestAppContext) {
    let (handle, workspace, _) = open_notes(cx, NOTES_SAMPLE);
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-home", cx));
    let lines = shown_now(cx, handle, &notes);
    assert_eq!(lines, ["# Judul", "Paragraf tebal dan miring", lines[2].as_str(), "kode"]);

    // Pindah baris: baris caret baru tampil utuh, yang lama terformat lagi.
    step(cx, handle, |window, cx| window.press("ctrl-end", cx));
    let lines = shown_now(cx, handle, &notes);
    assert_eq!(lines[0], "Judul");
    assert_eq!(lines[3], "`kode`");

    // Blur: semua terformat.
    blur(cx, handle, &workspace);
    let lines = shown_now(cx, handle, &notes);
    assert_eq!(lines[0], "Judul");
    assert_eq!(lines[1], "Paragraf tebal dan miring");
    assert_eq!(lines[3], "kode");
}

#[gpui_kit::test]
fn notes_typing_saves(cx: &mut TestAppContext) {
    let (handle, workspace, card) = open_notes(cx, "lama");
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Halo 👋 dunia", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    step(cx, handle, |window, cx| window.input("baris ✓ dua", cx));
    step(cx, handle, |window, cx| window.press("tab", cx));
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "Halo 👋 dunia\nbaris ✓ dua");
}

#[gpui_kit::test]
fn notes_ime_commits(cx: &mut TestAppContext) {
    let (handle, workspace, card) = open_notes(cx, "");
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    let bounds = step(cx, handle, |window, _| window.find("panel-notes").bounds());
    let handler = || ElementInputHandler::new(bounds, notes.clone());
    step(cx, handle, |window, cx| {
        let mut ime = TestInput::new(handler(), window);
        ime.compose_text(None, "に", Some(1..1), cx);
        ime.compose_text(None, "にほん", Some(3..3), cx);
    });
    assert!(cx.update(|cx| notes.read(cx).is_composing()));
    // Enter saat komposisi bukan baris baru.
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "にほん");

    step(cx, handle, |window, cx| TestInput::new(handler(), window).commit_text("日本", cx));
    cx.update(|cx| {
        assert_eq!(notes.read(cx).text(), "日本");
        assert!(!notes.read(cx).is_composing());
    });
    step(cx, handle, |window, cx| window.input("語", cx));
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "日本語");
}

#[gpui_kit::test]
fn notes_ctrl_b_wraps(cx: &mut TestAppContext) {
    let (handle, workspace, card) = open_notes(cx, "kata");
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-b", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "**kata**");
    // Sama dengan GTK: `*` pada `**kata**` melepas satu bintang.
    step(cx, handle, |window, cx| window.press("ctrl-i", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "*kata*");
    step(cx, handle, |window, cx| window.press("ctrl-z", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).text().to_string()), "**kata**");
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "**kata**");
}

// ---- Editor notes: mouse, naik turun, clipboard (F3.6) ----

/// Titik window untuk offset sumber di layout notes saat ini, di tengah tinggi barisnya.
fn notes_point(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    notes: &Entity<crate::notes::NotesEditor>,
    offset: usize,
) -> Point<gpui_kit::Pixels> {
    step(cx, handle, |_, cx| {
        let (at, height) = notes.read(cx).point_for(offset).expect("layout notes");
        point(at.x + px(1.0), at.y + height / 2.0)
    })
}

/// Klik kiri mentah di titik window.
fn click_point(
    cx: &mut TestAppContext,
    handle: AnyWindowHandle,
    at: Point<gpui_kit::Pixels>,
    count: usize,
    shift: bool,
) {
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
    let modifiers = Modifiers { shift, ..Default::default() };
    step(cx, handle, |window, cx| {
        window.dispatch_event(MouseMoveEvent { position: at, pressed_button: None, modifiers }.to_platform_input(), cx);
        window.render_frame(cx);
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers,
                click_count: count,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
        window.dispatch_event(
            MouseUpEvent { button: MouseButton::Left, position: at, modifiers, click_count: count }.to_platform_input(),
            cx,
        );
    });
}

fn notes_text(cx: &mut TestAppContext, notes: &Entity<crate::notes::NotesEditor>) -> String {
    cx.update(|cx| notes.read(cx).text().to_string())
}

#[gpui_kit::test]
fn notes_click_places_caret(cx: &mut TestAppContext) {
    let (handle, workspace, _) = open_notes(cx, NOTES_SAMPLE);
    let (_, notes) = panel_states(&workspace, cx);
    step(cx, handle, |_, _| {});
    // Belum fokus: baris 2 tampil tanpa mark. Klik di antara "te" dan "bal".
    let target = NOTES_SAMPLE.find("tebal").unwrap() + 2;
    let at = notes_point(cx, handle, &notes, target);
    click_point(cx, handle, at, 1, false);
    let focused = step(cx, handle, |window, cx| notes.read(cx).focus_handle(cx).is_focused(window));
    assert!(focused, "klik tidak memfokuskan notes");
    let selection = cx.update(|cx| notes.read(cx).selection());
    assert_eq!(selection, target..target, "klik biasa tidak boleh menyeleksi");
    // Baris caret kini tampil dengan mark-nya.
    let lines = shown_now(cx, handle, &notes);
    assert_eq!(lines[1], "Paragraf **tebal** dan *miring*");

    // Shift klik memperluas seleksi dari caret.
    let end = NOTES_SAMPLE.find("dan").unwrap();
    let at = notes_point(cx, handle, &notes, end);
    click_point(cx, handle, at, 1, true);
    assert_eq!(cx.update(|cx| notes.read(cx).selection()), target..end);

    // Klik dua kali memilih kata, tiga kali memilih baris.
    let word = NOTES_SAMPLE.find("Paragraf").unwrap();
    let at = notes_point(cx, handle, &notes, word + 3);
    click_point(cx, handle, at, 2, false);
    assert_eq!(cx.update(|cx| notes.read(cx).selection()), word..word + "Paragraf".len());
    click_point(cx, handle, at, 3, false);
    let line = cx.update(|cx| notes.read(cx).selection());
    assert_eq!(line.start, word);
    // Seluruh baris kedua ikut terpilih.
    let line_end = word + "Paragraf **tebal** dan *miring*".len();
    assert!(line.end >= line_end, "baris {line:?} kurang dari {line_end}");
}

#[gpui_kit::test]
fn notes_drag_selects(cx: &mut TestAppContext) {
    let (handle, workspace, _) = open_notes(cx, NOTES_SAMPLE);
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    // Caret di baris terakhir supaya baris 2 dan 3 tidak bergeser saat drag mulai.
    step(cx, handle, |window, cx| window.press("ctrl-end", cx));
    let start = NOTES_SAMPLE.find("tebal").unwrap();
    let from = notes_point(cx, handle, &notes, start);
    // Selesai di kiri editor (di luar `panel-notes`), sejajar baris checklist.
    let panel = step(cx, handle, |window, _| window.find("panel-notes").bounds());
    let row = notes_point(cx, handle, &notes, NOTES_SAMPLE.find("- [ ]").unwrap());
    let to = point(panel.left() - px(30.0), row.y);
    step(cx, handle, |window, cx| window.drag(from, to, cx));
    let selection = cx.update(|cx| notes.read(cx).selection());
    assert_eq!(selection, start..NOTES_SAMPLE.find("- [ ]").unwrap());
    let head = cx.update(|cx| notes.read(cx).head());
    assert_eq!(head, selection.end);
}

#[gpui_kit::test]
fn notes_up_down_follow_wrapping(cx: &mut TestAppContext) {
    let paragraph = "kata panjang ".repeat(60).trim_end().to_string();
    let text = format!("{paragraph}\nakhir");
    let (handle, workspace, _) = open_notes(cx, &text);
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-home", cx));
    let (heights, line) = step(cx, handle, |_, cx| {
        let editor = notes.read(cx);
        (editor.row_heights(), editor.caret_point().unwrap().1)
    });
    let visual = (heights[0] / line).round() as usize;
    assert!(visual >= 3, "paragraf tidak wrap: {heights:?}, baris {line:?}");

    // Turun satu baris visual per tekan: offset naik, caret turun satu tinggi baris, masih di
    // paragraf yang sama sampai baris visual terakhirnya.
    let mut heads = vec![0];
    let mut ys = vec![step(cx, handle, |_, cx| notes.read(cx).caret_point().unwrap().0.y)];
    for _ in 1..visual {
        step(cx, handle, |window, cx| window.press("down", cx));
        let (head, at) = step(cx, handle, |_, cx| {
            let editor = notes.read(cx);
            (editor.head(), editor.caret_point().unwrap().0)
        });
        assert!(head > *heads.last().unwrap() && head <= paragraph.len(), "turun macet di {head}");
        assert_eq!(at.y - *ys.last().unwrap(), line, "turun bukan satu baris visual");
        heads.push(head);
        ys.push(at.y);
    }
    // Berikutnya ke baris "akhir", lalu lewat baris terakhir ke akhir teks.
    step(cx, handle, |window, cx| window.press("down", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).head()), paragraph.len() + 1);
    step(cx, handle, |window, cx| window.press("down", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).head()), text.len());

    // Naik kembali melewati baris visual yang sama, lalu lewat baris pertama ke awal teks.
    step(cx, handle, |window, cx| window.press("ctrl-home", cx));
    step(cx, handle, |window, cx| window.press("right", cx));
    step(cx, handle, |window, cx| window.press("right", cx));
    for _ in 1..visual {
        step(cx, handle, |window, cx| window.press("down", cx));
    }
    let bottom = step(cx, handle, |_, cx| notes.read(cx).caret_point().unwrap().0);
    for _ in 1..visual {
        step(cx, handle, |window, cx| window.press("up", cx));
    }
    let top = step(cx, handle, |_, cx| notes.read(cx).caret_point().unwrap().0);
    assert_eq!(cx.update(|cx| notes.read(cx).head()), 2, "x tidak diingat selama naik turun");
    assert_eq!(top.x, bottom.x.max(top.x));
    step(cx, handle, |window, cx| window.press("up", cx));
    assert_eq!(cx.update(|cx| notes.read(cx).head()), 0);

    // Shift turun menyeleksi.
    step(cx, handle, |window, cx| window.press("shift-down", cx));
    let selection = cx.update(|cx| notes.read(cx).selection());
    assert_eq!(selection.start, 0);
    assert!(selection.end > 0);
}

#[gpui_kit::test]
fn notes_copy_paste(cx: &mut TestAppContext) {
    let (handle, workspace, card) = open_notes(cx, "a **b**");
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    // Yang disalin sumber Markdown.
    step(cx, handle, |window, cx| window.press("ctrl-c", cx));
    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|i| i.text()));
    assert_eq!(copied.as_deref(), Some("a **b**"));
    step(cx, handle, |window, cx| window.press("ctrl-x", cx));
    assert_eq!(notes_text(cx, &notes), "");
    step(cx, handle, |window, cx| window.press("ctrl-v", cx));
    step(cx, handle, |window, cx| window.press("ctrl-v", cx));
    assert_eq!(notes_text(cx, &notes), "a **b**a **b**");
    // CRLF dari clipboard jadi LF.
    cx.update(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x\r\ny\rz".into())));
    step(cx, handle, |window, cx| window.press("ctrl-v", cx));
    assert_eq!(notes_text(cx, &notes), "a **b**a **b**x\ny\nz");
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "a **b**a **b**x\ny\nz");
}

#[gpui_kit::test]
fn notes_undo_redo(cx: &mut TestAppContext) {
    let (handle, workspace, card) = open_notes(cx, "");
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("abc", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    step(cx, handle, |window, cx| window.input("def", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndef");
    step(cx, handle, |window, cx| window.press("ctrl-z", cx));
    let undone = notes_text(cx, &notes);
    assert!(undone.len() < "abc\ndef".len() && "abc\ndef".starts_with(&undone), "undo: {undone:?}");
    step(cx, handle, |window, cx| window.press("ctrl-y", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndef");
    step(cx, handle, |window, cx| window.press("ctrl-z", cx));
    step(cx, handle, |window, cx| window.press("ctrl-shift-z", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndef");
    // Paste langsung setelah ketikan tetap satu langkah undo sendiri.
    step(cx, handle, |window, cx| window.input("gh", cx));
    cx.update(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("ij".into())));
    step(cx, handle, |window, cx| window.press("ctrl-v", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndefghij");
    step(cx, handle, |window, cx| window.press("ctrl-z", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndefgh");
    step(cx, handle, |window, cx| window.press("ctrl-z", cx));
    assert_eq!(notes_text(cx, &notes), "abc\ndef");
    blur(cx, handle, &workspace);
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().notes, "abc\ndef");
}

#[gpui_kit::test]
fn notes_scrolls_to_caret(cx: &mut TestAppContext) {
    let text = (1..=200).map(|i| format!("baris {i}")).collect::<Vec<_>>().join("\n");
    let (handle, workspace, _) = open_notes(cx, &text);
    let (_, notes) = panel_states(&workspace, cx);
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-end", cx));
    step(cx, handle, |_, _| {});
    let (panel, caret) = step(cx, handle, |window, cx| {
        (window.find("panel-notes").bounds(), notes.read(cx).caret_point().expect("layout notes"))
    });
    let (at, height) = caret;
    assert!(
        at.y >= panel.top() && at.y + height <= panel.bottom(),
        "caret {at:?} tinggi {height:?} di luar panel-notes {panel:?}"
    );
    // Kembali ke atas juga terlihat.
    step(cx, handle, |window, cx| window.press("ctrl-home", cx));
    step(cx, handle, |_, _| {});
    let (panel, (at, _)) =
        step(cx, handle, |window, cx| (window.find("panel-notes").bounds(), notes.read(cx).caret_point().unwrap()));
    assert!(at.y >= panel.top(), "caret {at:?} di atas panel-notes {panel:?}");
}

fn view(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> crate::state::View {
    cx.update(|cx| workspace.read(cx).view)
}

fn root_focused(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) -> bool {
    let root = cx.update(|cx| workspace.read(cx).focus.clone());
    step(cx, handle, |window, _| root.is_focused(window))
}

fn open_test_prompt(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    step(cx, handle, |window, cx| {
        workspace.update(cx, |w, cx| w.prompt("Rename", "Nama", |_, _, _, _| {}, window, cx))
    });
}

#[gpui_kit::test]
fn shortcuts_navigate(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open(cx);
    assert_eq!(view(&workspace, cx), View::Items);
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Home);

    // Alt+angka membuka project ke-n dan kembali ke board.
    let projects: Vec<String> = cx.update(|cx| workspace.read(cx).projects.iter().map(|p| p.id.clone()).collect());
    assert!(projects.len() >= 3);
    step(cx, handle, |window, cx| window.press("alt-2", cx));
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), projects[1]);
    assert_eq!(view(&workspace, cx), View::Items);
    step(cx, handle, |window, cx| window.press("alt-3", cx));
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), projects[2]);
    // Angka tanpa project tidak berbuat apa-apa.
    step(cx, handle, |window, cx| window.press("alt-9", cx));
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), projects[2]);

    // Ctrl+S menyembunyikan dan memunculkan sidebar.
    step(cx, handle, |window, cx| window.press("ctrl-s", cx));
    assert!(!cx.update(|cx| workspace.read(cx).settings.sidebar));
    step(cx, handle, |window, _| assert!(window.try_find("nav-home").is_none(), "sidebar masih tampil"));
    step(cx, handle, |window, cx| window.press("ctrl-s", cx));
    assert!(cx.update(|cx| workspace.read(cx).settings.sidebar));
    step(cx, handle, |window, _| assert!(window.find("nav-home").visible()));
}

#[gpui_kit::test]
fn shortcuts_move_selected_task(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    let lanes: Vec<String> = cx.update(|cx| workspace.read(cx).lanes.iter().map(|l| l.id.clone()).collect());
    // Tanpa task terpilih: tidak ada yang berubah.
    step(cx, handle, |window, cx| window.press("ctrl-]", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[0]);

    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, cx| window.press("ctrl-]", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[1]);
    // Masuk di ujung lane.
    let last = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.tasks.iter().rfind(|t| t.lane_id == lanes[1]).map(|t| t.id.clone())
    });
    assert_eq!(last.as_deref(), Some(card.as_str()));
    step(cx, handle, |window, cx| window.press("ctrl-[", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[0]);
    // Lane pertama: tidak ada lane sebelumnya.
    step(cx, handle, |window, cx| window.press("ctrl-[", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[0]);

    step(cx, handle, |window, cx| window.press("ctrl-enter", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().status, TaskStatus::Done);
}

#[gpui_kit::test]
fn shortcuts_work_in_fields(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    let lanes: Vec<String> = cx.update(|cx| workspace.read(cx).lanes.iter().map(|l| l.id.clone()).collect());
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.input("Judul pindah", cx));

    // Ctrl+] di title: task pindah (title disimpan dulu), teks field tidak di-indent.
    step(cx, handle, |window, cx| window.press("ctrl-]", cx));
    let stored = stored_task(&workspace, cx, &card).unwrap();
    assert_eq!(stored.lane_id, lanes[1]);
    assert_eq!(stored.title, "Judul pindah");
    let (title, _) = panel_states(&workspace, cx);
    assert_eq!(cx.update(|cx| title.read(cx).value().to_string()), "Judul pindah");
    step(cx, handle, |window, cx| window.press("ctrl-[", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[0]);
    assert_eq!(cx.update(|cx| title.read(cx).value().to_string()), "Judul pindah");

    // Di notes juga.
    focus_notes(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-]", cx));
    assert_eq!(stored_task(&workspace, cx, &card).unwrap().lane_id, lanes[1]);

    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Home);
}

#[gpui_kit::test]
fn shortcuts_wait_for_dialogs(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open(cx);
    let pid = cx.update(|cx| workspace.read(cx).pid.clone());

    // Prompt: fokus di field-nya, shortcut diam.
    open_test_prompt(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    step(cx, handle, |window, cx| window.press("alt-2", cx));
    step(cx, handle, |window, cx| window.press("ctrl-s", cx));
    assert_eq!(view(&workspace, cx), View::Items, "Ctrl+0 jalan di bawah prompt");
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), pid);
    assert!(cx.update(|cx| workspace.read(cx).settings.sidebar));
    assert!(cx.update(|cx| workspace.read(cx).dialog.is_some()));
    step(cx, handle, |window, cx| window.press("escape", cx));

    // Konfirmasi.
    step(cx, handle, |window, cx| {
        workspace.update(cx, |w, cx| w.confirm("Delete?", "", "Delete", |_, _, _| {}, window, cx))
    });
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Items, "Ctrl+0 jalan di bawah konfirmasi");
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(cx.update(|cx| workspace.read(cx).dialog.is_none()));

    // Error.
    step(cx, handle, |_, cx| workspace.update(cx, |w, cx| w.show_error("Gagal", cx)));
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Items, "Ctrl+0 jalan di bawah error");

    // Semua tertutup: shortcut jalan lagi.
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Home);
}

#[gpui_kit::test]
fn focus_returns_after_panel(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    assert!(root_focused(cx, handle, &workspace), "root tidak fokus saat window terbuka");

    // Escape di title menutup panel; fokus kembali ke root.
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_title(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(panel_open(&workspace, cx), None);
    assert!(root_focused(cx, handle, &workspace), "fokus hilang setelah panel tertutup");

    // Prompt ditutup: fokus kembali ke root.
    open_test_prompt(cx, handle, &workspace);
    assert!(!root_focused(cx, handle, &workspace));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(root_focused(cx, handle, &workspace), "fokus hilang setelah prompt tertutup");

    // Prompt yang membuka prompt kedua: fokus tetap di field prompt kedua.
    let ws = workspace.clone();
    step(cx, handle, |window, cx| {
        ws.update(cx, |w, cx| {
            w.prompt("Satu", "a", |w, _, window, cx| w.prompt("Dua", "b", |_, _, _, _| {}, window, cx), window, cx)
        })
    });
    step(cx, handle, |window, cx| window.press("enter", cx));
    let input = cx.update(|cx| match &workspace.read(cx).dialog {
        Some(crate::dialogs::Dialog::Prompt { input, .. }) => input.clone(),
        _ => panic!("prompt kedua tidak terbuka"),
    });
    step(cx, handle, |window, cx| {
        assert!(input.read(cx).focus_handle(cx).is_focused(window), "prompt kedua tidak fokus")
    });
    step(cx, handle, |window, cx| window.press("escape", cx));

    // Shortcut sampai lagi.
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    assert_eq!(view(&workspace, cx), View::Home);
}

#[gpui_kit::test]
fn error_closes_on_escape(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (card, _) = two_cards(&workspace, cx);
    let error = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).error.clone());
    let error_focused = |cx: &mut TestAppContext| {
        let focus = cx.update(|cx| workspace.read(cx).error_focus.clone());
        step(cx, handle, |window, _| focus.is_focused(window))
    };

    // Escape menutup error saja; panel di bawahnya tetap terbuka.
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    focus_title(cx, handle, &workspace);
    step(cx, handle, |_, cx| workspace.update(cx, |w, cx| w.show_error("Gagal satu", cx)));
    assert!(error_focused(cx), "error tidak mengambil fokus");
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(error(cx).is_none(), "Escape tidak menutup error");
    assert_eq!(panel_open(&workspace, cx), Some(card.clone()), "Escape error ikut menutup panel");
    assert!(root_focused(cx, handle, &workspace));

    // Enter juga.
    step(cx, handle, |_, cx| workspace.update(cx, |w, cx| w.show_error("Gagal dua", cx)));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(error(cx).is_none(), "Enter tidak menutup error");

    // Error di atas prompt: Escape menutup error, fokus kembali ke prompt.
    open_test_prompt(cx, handle, &workspace);
    step(cx, handle, |_, cx| workspace.update(cx, |w, cx| w.show_error("Gagal tiga", cx)));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(error(cx).is_none());
    assert!(cx.update(|cx| workspace.read(cx).dialog.is_some()), "Escape error ikut menutup prompt");
    let input = cx.update(|cx| match &workspace.read(cx).dialog {
        Some(crate::dialogs::Dialog::Prompt { input, .. }) => input.clone(),
        _ => panic!("prompt hilang"),
    });
    step(cx, handle, |window, cx| assert!(input.read(cx).focus_handle(cx).is_focused(window), "prompt tidak fokus"));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(cx.update(|cx| workspace.read(cx).dialog.is_none()));
}

#[gpui_kit::test]
fn act_keeps_shown_error(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let lane = cx.update(|cx| workspace.read(cx).lanes[0].id.clone());
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            let result = w.store.create_task("lane-yang-tidak-ada".into(), "x".into(), false);
            assert!(w.act(result, cx).is_none());
        })
    });
    let first = cx.update(|cx| workspace.read(cx).error.clone()).expect("error tersimpan");

    // Tulisan sukses (mis. autosave) tidak menutup error yang tampil.
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            let result = w.store.create_task(lane.clone(), "Sukses".into(), false);
            assert!(w.act(result, cx).is_some());
        })
    });
    assert_eq!(cx.update(|cx| workspace.read(cx).error.clone()).as_deref(), Some(first.as_str()));
    step(cx, handle, |window, _| assert!(window.find("error").visible()));

    // Error baru mengganti yang lama.
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            let result = w.store.move_task("task-yang-tidak-ada".into(), lane.clone(), 0);
            assert!(w.act(result, cx).is_none());
        })
    });
    let second = cx.update(|cx| workspace.read(cx).error.clone()).expect("error baru");
    assert_ne!(second, first);
    step(cx, handle, |window, cx| window.click("error-ok", cx));
    assert!(cx.update(|cx| workspace.read(cx).error.is_none()));
}

/// Form New work item yang terbuka; panic bila tidak ada.
fn form_entities(
    workspace: &Entity<Workspace>,
    cx: &gpui_kit::App,
) -> (
    Entity<gpui_kit::component::input::InputState>,
    Entity<crate::notes::NotesEditor>,
    Entity<gpui_kit::component::input::InputState>,
) {
    match &workspace.read(cx).dialog {
        Some(crate::dialogs::Dialog::NewTask(form)) => (form.title.clone(), form.notes.clone(), form.due.clone()),
        _ => panic!("form New work item tidak terbuka"),
    }
}

fn form_open(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| matches!(workspace.read(cx).dialog, Some(crate::dialogs::Dialog::NewTask(_))))
}

/// Ctrl N membuka form di lane To Do pertama dengan title fokus; Enter membuat task dan membukanya.
#[gpui_kit::test]
fn new_item_form_creates(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = task_count(&workspace, cx);
    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    assert!(form_open(&workspace, cx));
    let todo = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.lanes.iter().find(|l| l.status == TaskStatus::Todo).unwrap().id.clone()
    });
    step(cx, handle, |window, cx| {
        let (title, ..) = form_entities(&workspace, cx);
        assert!(title.read(cx).focus_handle(cx).is_focused(window), "title tidak fokus");
        window.input("Write the release notes", cx);
    });
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(!form_open(&workspace, cx), "form tidak tertutup");
    assert_eq!(task_count(&workspace, cx), before + 1);
    let id = cx.update(|cx| workspace.read(cx).selected.clone()).expect("task baru tidak terbuka");
    let task = stored_task(&workspace, cx, &id).unwrap();
    assert_eq!(task.title, "Write the release notes");
    assert_eq!(task.lane_id, todo);
    assert_eq!(task.priority, openboard_core::Priority::NoPriority);
    assert_eq!(task.kind, openboard_core::TaskKind::Task);
    assert!(task.module_id.is_none() && task.due_date.is_none() && task.notes.is_empty());
    cx.update(|cx| assert!(workspace.read(cx).error.is_none()));
}

/// Tombol Add work item; Status, Type, Priority, Module, notes, dan due tersimpan semua.
#[gpui_kit::test]
fn new_item_form_sets_every_field(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (lane, module) = cx.update(|cx| {
        let ws = workspace.read(cx);
        (ws.lanes[2].id.clone(), ws.modules.first().expect("sample tanpa module").id.clone())
    });
    step(cx, handle, |window, cx| window.click("add-item", cx));
    step(cx, handle, |window, cx| window.input("Ship it", cx));
    pick(cx, handle, "form-status".into(), 3);
    pick(cx, handle, "form-kind".into(), 4);
    pick(cx, handle, "form-priority".into(), 2);
    pick(cx, handle, "form-module".into(), 2);
    step(cx, handle, |window, cx| {
        let (_, notes, _) = form_entities(&workspace, cx);
        notes.update(cx, |n, cx| n.focus(window, cx));
    });
    step(cx, handle, |window, cx| window.input("Some notes", cx));
    step(cx, handle, |window, cx| {
        let (.., due) = form_entities(&workspace, cx);
        due.update(cx, |d, cx| d.focus(window, cx));
    });
    step(cx, handle, |window, cx| window.input("2026-12-24", cx));
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert!(!form_open(&workspace, cx));
    let id = cx.update(|cx| workspace.read(cx).selected.clone()).expect("task baru tidak terbuka");
    let task = stored_task(&workspace, cx, &id).unwrap();
    assert_eq!(task.title, "Ship it");
    assert_eq!(task.lane_id, lane);
    assert_eq!(task.kind, openboard_core::TaskKind::Bug);
    assert_eq!(task.priority, openboard_core::Priority::High);
    assert_eq!(task.module_id.as_deref(), Some(module.as_str()));
    assert_eq!(task.notes, "Some notes");
    assert_eq!(task.due_date.as_deref(), Some("2026-12-24"));
}

/// Title kosong ditolak core: error tampil, form dan isinya tetap. Tanggal salah: task tetap
/// dibuat dan terbuka, error tampil.
#[gpui_kit::test]
fn new_item_form_keeps_title_on_error(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = task_count(&workspace, cx);
    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    step(cx, handle, |window, cx| window.input("   ", cx));
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert!(cx.update(|cx| workspace.read(cx).error.is_some()), "title kosong tidak ditolak");
    assert!(form_open(&workspace, cx), "form tertutup oleh error");
    assert_eq!(task_count(&workspace, cx), before);
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(cx.update(|cx| workspace.read(cx).error.is_none()));
    assert!(form_open(&workspace, cx), "Escape pada error ikut menutup form");
    step(cx, handle, |window, cx| {
        let (title, ..) = form_entities(&workspace, cx);
        assert_eq!(title.read(cx).value().as_ref(), "   ");
        assert!(title.read(cx).focus_handle(cx).is_focused(window), "fokus tidak kembali ke title");
        title.update(cx, |t, cx| t.set_value("Fix the date", window, cx));
        let (.., due) = form_entities(&workspace, cx);
        due.update(cx, |d, cx| d.set_value("next week", window, cx));
    });
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert!(!form_open(&workspace, cx));
    assert_eq!(task_count(&workspace, cx), before + 1);
    cx.update(|cx| assert!(workspace.read(cx).error.is_some(), "tanggal salah tidak ditolak"));
    let id = cx.update(|cx| workspace.read(cx).selected.clone()).expect("task tidak terbuka");
    let task = stored_task(&workspace, cx, &id).unwrap();
    assert_eq!(task.title, "Fix the date");
    assert!(task.due_date.is_none());
}

/// Tombol plus di header lane List membuka form di lane itu.
#[gpui_kit::test]
fn new_item_form_from_list_lane(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("mode-list", cx));
    let lane = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.lanes.iter().find(|l| l.status == TaskStatus::Done).unwrap().id.clone()
    });
    step(cx, handle, |window, cx| window.click(name("list-add", &lane), cx));
    cx.update(|cx| match &workspace.read(cx).dialog {
        Some(crate::dialogs::Dialog::NewTask(form)) => assert_eq!(form.lane, lane),
        _ => panic!("form tidak terbuka"),
    });
    step(cx, handle, |window, cx| window.input("Already shipped", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    let id = cx.update(|cx| workspace.read(cx).selected.clone()).expect("task tidak terbuka");
    assert_eq!(stored_task(&workspace, cx, &id).unwrap().lane_id, lane);
}

/// Cancel, Escape dari title, dan Escape dari notes menutup form tanpa membuat task dan tanpa
/// menutup panel task. Tanpa project: error "Create a project first.".
#[gpui_kit::test]
fn new_item_form_cancels(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = task_count(&workspace, cx);
    let task = cx.update(|cx| shown_card(workspace.read(cx), 0).1);
    step(cx, handle, |window, cx| window.click(name("card", &task), cx));
    let selected = |cx: &mut TestAppContext| cx.update(|cx| workspace.read(cx).selected.clone());
    assert_eq!(selected(cx).as_deref(), Some(task.as_str()));

    step(cx, handle, |window, cx| window.click("side-new-item", cx));
    assert!(form_open(&workspace, cx));
    step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
    assert!(!form_open(&workspace, cx));

    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    step(cx, handle, |window, cx| window.input("Dropped", cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!form_open(&workspace, cx), "Escape dari title tidak menutup form");

    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    step(cx, handle, |window, cx| {
        let (_, notes, _) = form_entities(&workspace, cx);
        notes.update(cx, |n, cx| n.focus(window, cx));
    });
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!form_open(&workspace, cx), "Escape dari notes tidak menutup form");

    // Setelah memilih dari dropdown, Escape tetap menutup form.
    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    pick(cx, handle, "form-kind".into(), 1);
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!form_open(&workspace, cx), "Escape setelah dropdown tidak menutup form");
    assert_eq!(selected(cx).as_deref(), Some(task.as_str()), "panel task ikut tertutup");
    assert_eq!(task_count(&workspace, cx), before);

    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    let (handle, workspace) = open_with(cx, store, options(), 3000.0, 1000.0);
    step(cx, handle, |window, cx| window.press("ctrl-n", cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(ws.dialog.is_none());
        assert_eq!(ws.error.as_deref(), Some("Create a project first."));
    });
}

/// Icon project yang tersimpan, dibaca langsung dari store.
fn stored_project(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> openboard_core::Project {
    cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.store.projects(false).unwrap().into_iter().find(|p| p.id == ws.pid).expect("project aktif")
    })
}

fn picker_open(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| workspace.read(cx).picker.is_some())
}

#[gpui_kit::test]
fn icon_picker_sets_emoji(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    assert!(!crate::assets::is_emoji(&stored_project(&workspace, cx).icon), "sample sudah emoji");
    step(cx, handle, |window, cx| window.click("header-tile", cx));
    step(cx, handle, |window, _| {
        assert!(window.find("icon-picker").visible());
        // Icon sekarang symbol: picker mulai di tab Icon.
        assert!(window.try_find("picker-search").is_none(), "tab awal bukan Icon");
    });
    assert!(cx.update(|cx| workspace.read(cx).blocked()), "shortcut tidak mati selama picker terbuka");
    step(cx, handle, |window, cx| window.click("picker-tab-emoji", cx));
    step(cx, handle, |window, cx| window.click("pick-😀", cx));
    assert_eq!(stored_project(&workspace, cx).icon, "😀");
    // Picker tetap terbuka setelah memilih.
    step(cx, handle, |window, _| assert!(window.find("icon-picker").visible()));
    // Dibuka lagi: icon sekarang emoji, jadi tab awal Emoji.
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!picker_open(&workspace, cx));
    step(cx, handle, |window, cx| window.click("header-tile", cx));
    step(cx, handle, |window, _| assert!(window.find("picker-search").visible(), "tab awal bukan Emoji"));
}

#[gpui_kit::test]
fn icon_picker_searches(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    // Lewat menu project: Change Icon… item pertama.
    pick(cx, handle, "project-menu".into(), 1);
    assert!(picker_open(&workspace, cx), "Change Icon… tidak membuka picker");
    step(cx, handle, |window, cx| window.click("picker-tab-emoji", cx));
    // Tab Emoji memfokuskan search.
    step(cx, handle, |window, cx| window.input("red heart", cx));
    let heart = "pick-❤\u{fe0f}";
    step(cx, handle, |window, _| {
        assert!(window.find(heart).visible(), "hasil search tidak ada");
        assert!(window.try_find("pick-😀").is_none(), "search tidak menyaring");
    });
    step(cx, handle, |window, cx| window.click(heart, cx));
    assert_eq!(stored_project(&workspace, cx).icon, "❤\u{fe0f}");
    // Kategori Flags mengosongkan search dan menggulir ke bendera pertama.
    step(cx, handle, |window, cx| window.click("picker-cat-7", cx));
    step(cx, handle, |_, _| {});
    step(cx, handle, |window, _| {
        assert!(window.find("pick-🏁").visible(), "kategori tidak menggulir");
        assert!(window.try_find("pick-😀").is_none(), "grid masih di atas");
    });
    let query = cx.update(|cx| match &workspace.read(cx).picker {
        Some(crate::pickers::Picker::Icon(picker)) => picker.search.read(cx).value().to_string(),
        _ => panic!("icon picker tertutup"),
    });
    assert_eq!(query, "");
}

#[gpui_kit::test]
fn icon_picker_sets_symbol_and_clears(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("header-tile", cx));
    step(cx, handle, |window, cx| window.click("pick-bolt.fill", cx));
    assert_eq!(stored_project(&workspace, cx).icon, "bolt.fill");
    step(cx, handle, |window, cx| window.click("picker-clear", cx));
    assert_eq!(stored_project(&workspace, cx).icon, "");
    assert!(picker_open(&workspace, cx));
    // Klik di luar kotak menutup picker.
    step(cx, handle, |window, cx| window.click_at("picker-backdrop", point(px(2000.0), px(900.0)), cx));
    assert!(!picker_open(&workspace, cx), "klik di luar tidak menutup picker");
}

#[gpui_kit::test]
fn icon_picker_keeps_agent_edit(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-icon-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("store.sqlite").to_string_lossy().to_string();
    let store = ProjectStore::open(path.clone()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let (handle, workspace) = open_with(cx, store, options(), 3000.0, 1000.0);
    step(cx, handle, |window, cx| window.click("header-tile", cx));

    let agent = ProjectStore::open(path).expect("koneksi kedua");
    let mut project = stored_project(&workspace, cx);
    project.name = "Nama agent".into();
    agent.update_project(project.clone()).unwrap();
    cx.update(|cx| {
        let cached = workspace.read(cx).projects.iter().find(|p| p.id == project.id).unwrap().name.clone();
        assert_ne!(cached, "Nama agent", "cache sudah ter-reload, test tidak menguji apa-apa");
    });

    step(cx, handle, |window, cx| window.click("pick-bolt.fill", cx));
    let stored = agent.projects(false).unwrap().into_iter().find(|p| p.id == project.id).unwrap();
    assert_eq!(stored.name, "Nama agent");
    assert_eq!(stored.icon, "bolt.fill");
    drop(agent);
    drop(workspace);
    let _ = std::fs::remove_dir_all(&folder);
}

#[gpui_kit::test]
fn icon_picker_escape_closes_only_picker(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let card = cx.update(|cx| shown_card(workspace.read(cx), 0).1);
    step(cx, handle, |window, cx| window.click(name("card", &card), cx));
    step(cx, handle, |window, _| assert!(window.find("task-panel").visible()));
    // Tab Icon (fokus di kotak picker) lalu tab Emoji (fokus di search).
    for tab in ["picker-tab-icon", "picker-tab-emoji"] {
        step(cx, handle, |window, cx| window.click("header-tile", cx));
        step(cx, handle, |window, cx| window.click(tab, cx));
        step(cx, handle, |window, cx| window.press("escape", cx));
        assert!(!picker_open(&workspace, cx), "Escape tidak menutup picker ({tab})");
        step(cx, handle, |window, _| assert!(window.find("task-panel").visible(), "panel ikut tertutup ({tab})"));
        assert!(cx.update(|cx| workspace.read(cx).panel.is_some()));
    }
    // Picker tertutup: Escape berikutnya menutup panel seperti biasa.
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("task-panel").is_none()));
}

/// Draft editor tema yang terbuka.
fn theme_draft(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> crate::theme_edit::Draft {
    cx.update(|cx| match &workspace.read(cx).picker {
        Some(crate::pickers::Picker::Theme(editor)) => editor.read(cx).draft.clone(),
        _ => panic!("editor tema tertutup"),
    })
}

/// Buka editor tema lewat menu project: Edit Theme… item kedua.
fn open_theme_editor(cx: &mut TestAppContext, handle: AnyWindowHandle, workspace: &Entity<Workspace>) {
    pick(cx, handle, "project-menu".into(), 2);
    step(cx, handle, |window, _| assert!(window.find("theme-editor").visible(), "Edit Theme… tidak membuka editor"));
    assert!(cx.update(|cx| workspace.read(cx).blocked()), "shortcut tidak mati selama editor terbuka");
}

#[gpui_kit::test]
fn theme_editor_previews_and_saves(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    open_theme_editor(cx, handle, &workspace);
    let before = stored_project(&workspace, cx);
    step(cx, handle, |window, cx| window.click("theme-swatch-#0090FF", cx));
    // Window menampilkan draft, store belum ditulis.
    let preview = cx.update(|cx| workspace.read(cx).preview.clone()).expect("preview kosong");
    assert_eq!(preview.theme_colors.first().map(String::as_str), Some("#0090FF"));
    assert_eq!(stored_project(&workspace, cx), before, "store ditulis sebelum editor ditutup");
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!picker_open(&workspace, cx));
    assert!(cx.update(|cx| workspace.read(cx).preview.is_none()), "preview tidak dikosongkan");
    let stored = stored_project(&workspace, cx);
    assert_eq!(stored.theme_colors.first().map(String::as_str), Some("#0090FF"));
    assert_eq!((stored.name, stored.icon), (before.name, before.icon), "field selain tema ikut berubah");
}

#[gpui_kit::test]
fn theme_editor_drags_handle(cx: &mut TestAppContext) {
    use crate::theme_edit::{field_frame, handle_point};
    let (handle, workspace) = open(cx);
    open_theme_editor(cx, handle, &workspace);
    let bounds = cx.update_window(handle, |_, window, _| window.find("theme-field").bounds()).unwrap();
    let frame = field_frame(f32::from(bounds.size.width) as f64, f32::from(bounds.size.height) as f64);
    let window_point = |(x, y): (f64, f64)| point(bounds.origin.x + px(x as f32), bounds.origin.y + px(y as f32));
    let start = handle_point(theme_draft(&workspace, cx).handles[0], frame);
    // Drag handle besar ke kiri atas field.
    let target = (frame.0 - frame.2 * 0.5, frame.1 - frame.2 * 0.5);
    step(cx, handle, |window, cx| window.drag(window_point(start), window_point(target), cx));
    let draft = theme_draft(&workspace, cx);
    let moved = handle_point(draft.handles[0], frame);
    assert!((moved.0 - target.0).hypot(moved.1 - target.1) < 2.0, "handle tidak mengikuti pointer: {moved:?}");
    assert!(draft.changed().is_some());
    // Drag keluar field (dan keluar kotak) tetap jalan: handle berhenti di tepi field.
    let outside = (frame.0 + frame.2 * 6.0, frame.1);
    step(cx, handle, |window, cx| window.drag(window_point(moved), window_point(outside), cx));
    assert!(picker_open(&workspace, cx), "drag keluar kotak menutup editor");
    let edge = handle_point(theme_draft(&workspace, cx).handles[0], frame);
    assert!(
        (edge.0 - (frame.0 + frame.2)).abs() < 2.0 && (edge.1 - frame.1).abs() < 2.0,
        "handle tidak di tepi: {edge:?}"
    );
}

#[gpui_kit::test]
fn theme_editor_mode_and_swatches(cx: &mut TestAppContext) {
    use openboard_core::ThemeMode;
    let (handle, workspace) = open(cx);
    open_theme_editor(cx, handle, &workspace);
    step(cx, handle, |window, cx| window.click("theme-mode-dark", cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_mode, ThemeMode::Dark);
    step(cx, handle, |window, cx| window.click("theme-mode-light", cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_mode, ThemeMode::Light);
    // Plus menambah handle sampai tiga, minus mengurangi sampai satu.
    let count = theme_draft(&workspace, cx).handles.len();
    for _ in 0..3 {
        step(cx, handle, |window, cx| window.click("theme-more", cx));
    }
    assert_eq!(theme_draft(&workspace, cx).handles.len(), 3, "dari {count}");
    for _ in 0..3 {
        step(cx, handle, |window, cx| window.click("theme-less", cx));
    }
    assert_eq!(theme_draft(&workspace, cx).handles.len(), 1);
    // Halaman preset: No color hanya di halaman terakhir.
    step(cx, handle, |window, _| assert!(window.try_find("theme-no-color").is_none()));
    step(cx, handle, |window, cx| window.click("theme-next", cx));
    step(cx, handle, |window, _| assert!(window.find("theme-swatch-#F4C2C2").visible(), "halaman Pastel"));
    step(cx, handle, |window, cx| window.click("theme-next", cx));
    step(cx, handle, |window, cx| window.click("theme-no-color", cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_intensity, 0);
    // Swatch setelah No color menaikkan intensity ke 50.
    step(cx, handle, |window, cx| window.click("theme-swatch-#4E4E4E", cx));
    let draft = theme_draft(&workspace, cx);
    assert_eq!(draft.project.theme_intensity, 50);
    assert_eq!(draft.project.theme_colors[0], "#4E4E4E");
    step(cx, handle, |window, cx| window.click("theme-prev", cx));
    step(cx, handle, |window, _| assert!(window.try_find("theme-no-color").is_none()));
    // Klik di luar kotak menutup dan menyimpan.
    step(cx, handle, |window, cx| window.click_at("picker-backdrop", point(px(2000.0), px(900.0)), cx));
    assert!(!picker_open(&workspace, cx));
    let stored = stored_project(&workspace, cx);
    assert_eq!((stored.theme_mode, stored.theme_intensity), (ThemeMode::Light, 50));
}

#[gpui_kit::test]
fn theme_editor_wave_and_dial(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    open_theme_editor(cx, handle, &workspace);
    let (wave, dial) = cx
        .update_window(handle, |_, window, _| (window.find("theme-wave").bounds(), window.find("theme-dial").bounds()))
        .unwrap();
    let width = f32::from(wave.size.width) as f64;
    let mid = wave.size.height / 2.0;
    // Klik di seperempat wave.
    let x = 11.0 + (width - 22.0) * 0.25;
    step(cx, handle, |window, cx| window.click_at("theme-wave", point(px(x as f32), mid), cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_intensity, crate::theme_edit::wave_value(x, width));
    // Drag sampai keluar kanan kotak: penuh.
    let from = point(wave.origin.x + px(x as f32), wave.origin.y + mid);
    step(cx, handle, |window, cx| window.drag(from, point(from.x + px(900.0), from.y), cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_intensity, 100);
    // Dial: lurus ke atas 50, lewat -150° di kiri bawah 0, lewat 150° di kanan bawah 100.
    let top = point(dial.origin.x + px(38.0), dial.origin.y + px(4.0));
    step(cx, handle, |window, cx| window.drag(top, top, cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_grain, 50);
    let low = point(dial.origin.x + px(30.0), dial.origin.y + px(74.0));
    step(cx, handle, |window, cx| window.drag(top, low, cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_grain, 0);
    step(cx, handle, |window, cx| window.drag(top, point(dial.origin.x + px(46.0), dial.origin.y + px(74.0)), cx));
    assert_eq!(theme_draft(&workspace, cx).project.theme_grain, 100);
    step(cx, handle, |window, cx| window.press("escape", cx));
    let stored = stored_project(&workspace, cx);
    assert_eq!((stored.theme_intensity, stored.theme_grain), (100, 100));
}

#[gpui_kit::test]
fn theme_editor_unchanged_saves_nothing(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = stored_project(&workspace, cx);
    open_theme_editor(cx, handle, &workspace);
    // Mode yang sama dan pindah halaman bukan perubahan.
    let mode = match before.theme_mode {
        openboard_core::ThemeMode::Auto => "theme-mode-auto",
        openboard_core::ThemeMode::Light => "theme-mode-light",
        openboard_core::ThemeMode::Dark => "theme-mode-dark",
    };
    step(cx, handle, |window, cx| window.click(mode, cx));
    step(cx, handle, |window, cx| window.click("theme-next", cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!picker_open(&workspace, cx));
    assert_eq!(stored_project(&workspace, cx), before, "editor tanpa perubahan menulis store");
    assert!(cx.update(|cx| workspace.read(cx).preview.is_none()));
}

/// Form project yang terbuka: judul, name, key.
fn project_form(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Option<(&'static str, String, String)> {
    cx.update(|cx| match &workspace.read(cx).dialog {
        Some(crate::dialogs::Dialog::Project(form)) => {
            Some((form.title(), form.name.read(cx).value().to_string(), form.key.read(cx).value().to_string()))
        }
        _ => None,
    })
}

fn project_names(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Vec<String> {
    cx.update(|cx| workspace.read(cx).store.projects(false).unwrap().into_iter().map(|p| p.name).collect())
}

#[gpui_kit::test]
fn project_form_creates(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = project_names(&workspace, cx).len();
    step(cx, handle, |window, cx| window.press("ctrl-shift-n", cx));
    assert_eq!(project_form(&workspace, cx), Some(("New project", String::new(), String::new())));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert_eq!(project_form(&workspace, cx), None);

    step(cx, handle, |window, cx| window.click("new-project", cx));
    // Nama kosong ditolak core: error tampil dan form tetap terbuka.
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert!(cx.update(|cx| workspace.read(cx).error.is_some()));
    step(cx, handle, |window, cx| window.click("error-ok", cx));
    step(cx, handle, |window, cx| window.input("Roket Baru", cx));
    step(cx, handle, |window, cx| window.click("form-key", cx));
    step(cx, handle, |window, cx| window.input("RKT", cx));
    // Lebih dari lima karakter tidak masuk.
    step(cx, handle, |window, cx| window.input("XYZ", cx));
    assert_eq!(project_form(&workspace, cx).unwrap().2, "RKTXY");
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    assert_eq!(project_form(&workspace, cx), None);
    let project = stored_project(&workspace, cx);
    assert_eq!((project.name.as_str(), project.key.as_str()), ("Roket Baru", "RKTXY"));
    assert_eq!((project.icon.as_str(), project.theme_intensity), ("folder", 50));
    assert_eq!(project.color, crate::parts::TOKENS[before % crate::parts::TOKENS.len()]);
    assert_eq!(project_names(&workspace, cx).len(), before + 1);
}

#[gpui_kit::test]
fn project_form_edits(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-form-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("store.sqlite").to_string_lossy().to_string();
    let store = ProjectStore::open(path.clone()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let (handle, workspace) = open_with(cx, store, options(), 3000.0, 1000.0);
    let before = stored_project(&workspace, cx);
    // Project Settings… item ketiga.
    pick(cx, handle, "project-menu".into(), 3);
    assert_eq!(project_form(&workspace, cx), Some(("Project settings", before.name.clone(), before.key.clone())));

    // Agent mengubah icon selama form terbuka: Save tidak menimpanya.
    let agent = ProjectStore::open(path).expect("koneksi kedua");
    let mut edited = before.clone();
    edited.icon = "bolt.fill".into();
    agent.update_project(edited).unwrap();

    step(cx, handle, |window, cx| window.press("ctrl-a", cx));
    step(cx, handle, |window, cx| window.input("Nama baru", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(project_form(&workspace, cx), None, "Enter di name tidak menyimpan");
    let stored = stored_project(&workspace, cx);
    assert_eq!((stored.name.as_str(), stored.icon.as_str()), ("Nama baru", "bolt.fill"));
    assert_eq!(stored.key, before.key);
    drop(agent);
    drop(workspace);
    let _ = std::fs::remove_dir_all(&folder);
}

#[gpui_kit::test]
fn project_form_picks_icon_and_theme(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let first = stored_project(&workspace, cx);
    step(cx, handle, |window, cx| window.press("ctrl-shift-n", cx));
    step(cx, handle, |window, cx| window.input("Warna", cx));
    step(cx, handle, |window, cx| window.click("form-icon", cx));
    step(cx, handle, |window, cx| window.click("pick-bolt.fill", cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(!picker_open(&workspace, cx));
    assert!(project_form(&workspace, cx).is_some(), "Escape ikut menutup form");
    step(cx, handle, |window, cx| window.click("form-theme", cx));
    step(cx, handle, |window, cx| window.click("theme-swatch-#0090FF", cx));
    step(cx, handle, |window, cx| window.press("escape", cx));
    // Draft belum disimpan: project lama tidak tersentuh.
    assert_eq!(stored_project(&workspace, cx), first);
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    let project = stored_project(&workspace, cx);
    assert_eq!((project.name.as_str(), project.icon.as_str()), ("Warna", "bolt.fill"));
    assert_eq!(project.theme_colors.first().map(String::as_str), Some("#0090FF"));
    assert!(cx.update(|cx| workspace.read(cx).preview.is_none()), "preview tertinggal setelah Create");
}

#[gpui_kit::test]
fn project_form_cancel_restores_theme(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let before = stored_project(&workspace, cx);
    let preview = |cx: &mut TestAppContext| {
        cx.update(|cx| workspace.read(cx).preview.as_ref().and_then(|p| p.theme_colors.first().cloned()))
    };
    for close in ["cancel", "escape"] {
        pick(cx, handle, "project-menu".into(), 3);
        step(cx, handle, |window, cx| window.click("form-theme", cx));
        step(cx, handle, |window, cx| window.click("theme-swatch-#0090FF", cx));
        step(cx, handle, |window, cx| window.press("escape", cx));
        assert_eq!(preview(cx).as_deref(), Some("#0090FF"), "preview hilang selama form terbuka");
        // Editor dibuka dan ditutup lagi tanpa perubahan: preview tetap.
        step(cx, handle, |window, cx| window.click("form-theme", cx));
        step(cx, handle, |window, cx| window.press("escape", cx));
        assert_eq!(preview(cx).as_deref(), Some("#0090FF"));
        if close == "cancel" {
            step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
        } else {
            step(cx, handle, |window, cx| window.press("escape", cx));
        }
        assert_eq!(project_form(&workspace, cx), None, "{close} tidak menutup form");
        assert!(cx.update(|cx| workspace.read(cx).preview.is_none()), "preview tertinggal ({close})");
        assert_eq!(stored_project(&workspace, cx), before);
    }
}

#[gpui_kit::test]
fn project_menu_deletes(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let doomed = stored_project(&workspace, cx);
    let before = project_names(&workspace, cx).len();
    // Delete project… item terakhir: Change Icon…, Edit Theme…, Project Settings…, Move right,
    // Archived work items, Export project…, Archive project.
    pick(cx, handle, "project-menu".into(), 8);
    step(cx, handle, |window, cx| window.click("dialog-cancel", cx));
    assert_eq!(project_names(&workspace, cx).len(), before);
    pick(cx, handle, "project-menu".into(), 8);
    step(cx, handle, |window, cx| window.click("dialog-ok", cx));
    let names = project_names(&workspace, cx);
    assert_eq!(names.len(), before - 1);
    assert!(!names.contains(&doomed.name));
    assert_ne!(stored_project(&workspace, cx).id, doomed.id);
}

#[gpui_kit::test]
fn welcome_opens_project_form(cx: &mut TestAppContext) {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    let (handle, workspace) = open_with(cx, store, options(), 3000.0, 1000.0);
    step(cx, handle, |window, cx| window.click("welcome-new-project", cx));
    assert_eq!(project_form(&workspace, cx).map(|f| f.0), Some("New project"));
    step(cx, handle, |window, cx| window.press("escape", cx));
    // Home kosong punya tombol yang sama.
    step(cx, handle, |window, cx| window.press("ctrl-0", cx));
    step(cx, handle, |window, cx| window.click("home-new-project", cx));
    step(cx, handle, |window, cx| window.input("Pertama", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert_eq!(project_names(&workspace, cx), ["Pertama"]);
    assert_eq!(stored_project(&workspace, cx).name, "Pertama");
}

fn temp_folder(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("openboard-desktop-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn read_json(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Nama semua project di store, termasuk yang di-archive (export ikut membawanya).
fn all_names(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Vec<String> {
    cx.update(|cx| workspace.read(cx).store.projects(true).unwrap().into_iter().map(|p| p.name).collect())
}

/// Nama project di dalam file export.
fn exported_names(path: &std::path::Path) -> Vec<String> {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(read_json(path), ImportMode::Replace).expect("import hasil export");
    store.projects(true).unwrap().into_iter().map(|p| p.name).collect()
}

/// File export berisi satu project baru "Dari file".
fn import_source(folder: &std::path::Path) -> std::path::PathBuf {
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.create_project("Dari file".into()).expect("project");
    let path = folder.join("sumber.json");
    std::fs::write(&path, store.export_json().unwrap()).unwrap();
    path
}

/// Tekan Ctrl Shift I dan jawab dialog file dengan `path`.
fn import_file(cx: &mut TestAppContext, handle: AnyWindowHandle, path: std::path::PathBuf) {
    step(cx, handle, |window, cx| window.press("ctrl-shift-i", cx));
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    cx.run_until_parked();
}

fn message(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Option<String> {
    cx.update(|cx| workspace.read(cx).error.clone())
}

#[gpui_kit::test]
fn export_writes_file(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let folder = temp_folder("export");
    let path = folder.join("semua.json");
    step(cx, handle, |window, cx| window.press("ctrl-shift-e", cx));
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert_eq!(exported_names(&path), all_names(&workspace, cx));
    assert_eq!(message(&workspace, cx), None);
    // Tujuan yang tidak bisa ditulis (folder) jadi pesan error.
    step(cx, handle, |window, cx| window.press("ctrl-shift-e", cx));
    cx.simulate_new_path_selection(|_| Some(folder.clone()));
    cx.run_until_parked();
    let error = message(&workspace, cx).expect("pesan error");
    assert!(error.starts_with(&format!("Couldn't write {}: ", folder.display())), "{error}");
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn export_project_writes_only_it(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let folder = temp_folder("export-project");
    let path = folder.join("satu.json");
    let project = stored_project(&workspace, cx);
    assert_eq!(crate::transfer::export_name(Some(&project)), format!("OpenBoard {}.json", project.key));
    assert_eq!(crate::transfer::export_name(None), "OpenBoard.json");
    pick(cx, handle, "project-menu".into(), 6);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert_eq!(exported_names(&path), [project.name]);
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn import_merges(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let folder = temp_folder("merge");
    let source = import_source(&folder);
    let before = project_names(&workspace, cx);
    import_file(cx, handle, source.clone());
    step(cx, handle, |window, cx| window.click("choice-cancel", cx));
    assert_eq!(project_names(&workspace, cx), before);
    import_file(cx, handle, source);
    step(cx, handle, |window, cx| window.click("choice-0", cx));
    let after = project_names(&workspace, cx);
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.contains(&"Dari file".to_string()));
    let notice = Some("Imported 1 projects and 0 work items.".to_string());
    assert_eq!(message(&workspace, cx), notice);
    assert_eq!(cx.update(|cx| workspace.read(cx).notice.clone()), notice);
    step(cx, handle, |window, cx| window.click("error-ok", cx));
    assert_eq!(message(&workspace, cx), None);
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn import_replace_backs_up_first(cx: &mut TestAppContext) {
    let folder = temp_folder("replace");
    let path = folder.join("OpenBoard.sqlite");
    let store = ProjectStore::open(path.display().to_string()).expect("store file");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let opts = Options { store: Some(path), ..options() };
    let (handle, workspace) = open_with(cx, store, opts, 3000.0, 1000.0);
    let before = all_names(&workspace, cx);
    import_file(cx, handle, import_source(&folder));
    step(cx, handle, |window, cx| window.click("choice-1", cx));
    assert_eq!(all_names(&workspace, cx), ["Dari file"]);
    assert_eq!(exported_names(&folder.join("Backups/OpenBoard 2026-11-18 before import.json")), before);
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn import_replace_stops_without_backup(cx: &mut TestAppContext) {
    let folder = temp_folder("no-backup");
    let stopped = Some("Couldn't write a backup first, so nothing was replaced.".to_string());
    // Store `:memory:` tidak punya folder backup.
    let (handle, workspace) = open(cx);
    let before = project_names(&workspace, cx);
    import_file(cx, handle, import_source(&folder));
    step(cx, handle, |window, cx| window.click("choice-1", cx));
    assert_eq!(message(&workspace, cx), stopped);
    assert_eq!(project_names(&workspace, cx), before);
    step(cx, handle, |window, cx| window.click("error-ok", cx));
    // `Backups` berupa file biasa: folder tidak bisa dibuat.
    std::fs::write(folder.join("Backups"), "").unwrap();
    cx.update(|cx| workspace.update(cx, |w, _| w.store_path = Some(folder.join("OpenBoard.sqlite"))));
    import_file(cx, handle, folder.join("sumber.json"));
    step(cx, handle, |window, cx| window.click("choice-1", cx));
    assert_eq!(message(&workspace, cx), stopped);
    assert_eq!(project_names(&workspace, cx), before);
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn backup_once_a_day_keeps_fourteen(cx: &mut TestAppContext) {
    let folder = temp_folder("backup");
    let backups = folder.join("Backups");
    std::fs::create_dir_all(&backups).unwrap();
    for day in 1..=16 {
        std::fs::write(backups.join(format!("OpenBoard 2026-10-{day:02}.json")), "lama").unwrap();
    }
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    let opts = Options { store: Some(folder.join("OpenBoard.sqlite")), ..options() };
    let (_, workspace) = open_with(cx, store, opts, 1200.0, 800.0);
    let names = || {
        let mut names: Vec<String> =
            std::fs::read_dir(&backups).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    workspace.update(cx, |w, cx| w.start_polling(cx));
    cx.run_until_parked();
    let kept = names();
    assert_eq!(kept.len(), 14);
    assert_eq!(kept.first().unwrap(), "OpenBoard 2026-10-04.json");
    let today = backups.join("OpenBoard 2026-11-18.json");
    assert_eq!(kept.last().unwrap(), "OpenBoard 2026-11-18.json");
    // Hari yang sama tidak ditulis ulang.
    std::fs::write(&today, "tetap").unwrap();
    workspace.update(cx, |w, cx| w.back_up(cx));
    cx.run_until_parked();
    assert_eq!(read_json(&today), "tetap");
    // Dicek lagi setelah 3600 putaran poll.
    std::fs::remove_file(&today).unwrap();
    for _ in 0..3599 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert!(!today.exists());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(today.exists());
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn settings_appearance_and_accent(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.press("ctrl-,", cx));
    step(cx, handle, |window, _| assert!(window.find("settings-appearance").visible(), "Settings tidak terbuka"));
    // Item ketiga: Dark.
    pick(cx, handle, "settings-appearance".into(), 3);
    assert_eq!(cx.update(|cx| workspace.read(cx).settings.appearance), 2);
    step(cx, handle, |window, cx| window.click("settings-accent-pink", cx));
    assert_eq!(cx.update(|cx| workspace.read(cx).settings.accent.clone()), "pink");
    // Langsung berlaku dan dialog tetap terbuka; Escape menutupnya.
    step(cx, handle, |window, cx| window.press("escape", cx));
    step(cx, handle, |window, _| assert!(window.try_find("settings-appearance").is_none()));
}

#[gpui_kit::test]
fn settings_app_icon_changes_logo(cx: &mut TestAppContext) {
    let folder = temp_folder("icon");
    let path = folder.join("settings");
    let store = ProjectStore::open(":memory:".into()).expect("store memory");
    store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
    let options = Options { settings_path: Some(path.clone()), ..options() };
    let (handle, workspace) = open_with(cx, store, options, 3000.0, 1000.0);
    step(cx, handle, |window, _| assert!(window.find("app-logo").visible()));
    let logo =
        |cx: &mut TestAppContext| cx.update(|cx| crate::assets::app_icon_path(&workspace.read(cx).settings.icon));
    assert_eq!(logo(cx).as_ref(), "app-icon/columns-dark.png");
    step(cx, handle, |window, cx| window.click("settings", cx));
    // Item kedua: checklist-light.
    pick(cx, handle, "settings-icon".into(), 2);
    assert_eq!(logo(cx).as_ref(), "app-icon/checklist-light.png");
    assert!(read_json(&path).contains("icon=checklist-light"));
    step(cx, handle, |window, _| assert!(window.find("app-logo").visible()));
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn settings_exports_and_imports(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let folder = temp_folder("settings-data");
    let path = folder.join("semua.json");
    step(cx, handle, |window, cx| window.press("ctrl-,", cx));
    step(cx, handle, |window, cx| window.click("settings-export", cx));
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert_eq!(exported_names(&path), all_names(&workspace, cx));
    let source = import_source(&folder);
    step(cx, handle, |window, cx| window.click("settings-import", cx));
    cx.simulate_path_prompt_response(|_| Some(vec![source]));
    cx.run_until_parked();
    step(cx, handle, |window, cx| window.click("choice-0", cx));
    assert!(all_names(&workspace, cx).contains(&"Dari file".to_string()));
    std::fs::remove_dir_all(folder).ok();
}

#[gpui_kit::test]
fn settings_restores_archived_project(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let id = cx.update(|cx| {
        workspace.update(cx, |ws, cx| {
            let id = ws.projects[1].id.clone();
            ws.act(ws.store.set_project_archived(id.clone(), true), cx);
            id
        })
    });
    step(cx, handle, |window, cx| window.press("ctrl-,", cx));
    step(cx, handle, |window, cx| window.click(name("settings-restore", &id), cx));
    step(cx, handle, |window, _| {
        assert!(window.try_find(name("settings-restore", &id)).is_none(), "baris masih ada");
        assert!(window.find("settings-appearance").visible(), "Settings tertutup");
    });
    assert!(cx.update(|cx| workspace.read(cx).projects.iter().any(|p| p.id == id)));
}

/// Dibaca dari state palette yang terbuka: judul dan keterangan tiap baris, lalu index terpilih.
fn palette_state(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> Option<(Vec<(String, String)>, usize)> {
    cx.update(|cx| match &workspace.read(cx).dialog {
        Some(Dialog::Palette(state)) => {
            let rows = state.rows.iter().map(|r| (r.title.to_string(), r.trailing.to_string())).collect();
            Some((rows, state.selected))
        }
        _ => None,
    })
}

/// Buka Ctrl K dan ketik `query`; hasilnya baru terisi setelah step ini selesai.
fn search_palette(cx: &mut TestAppContext, handle: AnyWindowHandle, query: &str) {
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    step(cx, handle, |window, cx| {
        assert!(window.find("palette-input").visible(), "palette tidak terbuka");
        window.input(query, cx);
    });
}

#[gpui_kit::test]
fn palette_finds_work_items(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    // Task dari project lain, supaya terbukti pencarian lintas project.
    let (task, key) = cx.update(|cx| {
        let ws = workspace.read(cx);
        let project = ws.projects.iter().find(|p| p.id != ws.pid).expect("sample butuh dua project");
        let task = ws.store.tasks(project.id.clone()).unwrap().remove(0);
        let key = format!("{}-{}", project.key, task.number);
        (task, key)
    });
    search_palette(cx, handle, &task.title);
    let (rows, selected) = palette_state(&workspace, cx).expect("palette tertutup");
    assert_eq!(selected, 0);
    let at = rows.iter().position(|r| r == &(task.title.clone(), key.clone())).expect("task tidak ditemukan");
    step(cx, handle, |window, cx| window.click(name("palette-row", &at.to_string()), cx));
    assert!(palette_state(&workspace, cx).is_none(), "palette tidak tertutup");
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert_eq!(ws.pid, task.project_id);
        assert_eq!(ws.selected.as_ref(), Some(&task.id));
    });
}

#[gpui_kit::test]
fn palette_finds_project_and_module(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let (project, module) = cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.projects
            .iter()
            .find_map(|p| ws.store.modules(p.id.clone()).unwrap().into_iter().next().map(|m| (p.clone(), m)))
            .expect("sample butuh project yang punya module")
    });
    // Mulai dari project lain, supaya perpindahannya terbukti.
    let start = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            workspace.update(cx, |ws, cx| {
                let other = ws.projects.iter().find(|p| p.id != project.id).expect("butuh dua project").id.clone();
                ws.open_project(other, cx);
            })
        })
    };
    start(cx);

    search_palette(cx, handle, &project.name);
    let (rows, _) = palette_state(&workspace, cx).unwrap();
    assert_eq!(rows[0], (project.name.clone(), "Project".to_string()));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(palette_state(&workspace, cx).is_none());
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), project.id);

    start(cx);
    search_palette(cx, handle, &module.name);
    let (rows, _) = palette_state(&workspace, cx).unwrap();
    let at = rows.iter().position(|r| r == &(module.name.clone(), "Module".to_string())).expect("module hilang");
    step(cx, handle, |window, cx| window.click(name("palette-row", &at.to_string()), cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(ws.dialog.is_none());
        assert_eq!(ws.pid, project.id);
        assert!(ws.filter == Filter::module(&module.id), "filter module tidak aktif");
    });
}

#[gpui_kit::test]
fn palette_runs_command(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("side-search", cx));
    let (rows, _) = palette_state(&workspace, cx).expect("baris Search tidak membuka palette");
    assert_eq!(rows.len(), 9, "query kosong menampilkan semua command");
    assert_eq!(rows[0], ("New work item".to_string(), "Ctrl N".to_string()));
    step(cx, handle, |window, cx| window.input("settings", cx));
    let (rows, _) = palette_state(&workspace, cx).unwrap();
    // Work item yang memuat kata ini tampil di atas command.
    let at = rows.iter().position(|r| r == &("Settings".to_string(), "Ctrl ,".to_string())).expect("command hilang");
    for _ in 0..at {
        step(cx, handle, |window, cx| window.press("down", cx));
    }
    step(cx, handle, |window, cx| window.press("enter", cx));
    // Aksi membuka dialog lain, jadi palette harus sudah tertutup sebelum aksinya jalan.
    assert!(cx.update(|cx| matches!(workspace.read(cx).dialog, Some(Dialog::Settings { .. }))));
}

#[gpui_kit::test]
fn palette_keyboard_moves_selection(cx: &mut TestAppContext) {
    // Window pendek: baris terakhir harus digulir supaya terlihat.
    let (handle, workspace) = open_sized(cx, 1200.0, 420.0);
    let selected = |cx: &mut TestAppContext| palette_state(&workspace, cx).unwrap().1;
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    step(cx, handle, |window, cx| window.press("up", cx));
    assert_eq!(selected(cx), 0);
    for _ in 0..12 {
        step(cx, handle, |window, cx| window.press("down", cx));
    }
    assert_eq!(selected(cx), 8, "pilihan berhenti di baris terakhir");
    step(cx, handle, |window, _| assert!(window.find("palette-row-8").visible(), "baris terpilih tidak terlihat"));
    step(cx, handle, |window, cx| window.press("up", cx));
    assert_eq!(selected(cx), 7);
    // Fokus tetap di field: ketikan masih masuk dan pilihan kembali ke awal.
    step(cx, handle, |window, cx| window.input("show as", cx));
    assert_eq!(selected(cx), 0);
    step(cx, handle, |window, cx| window.press("down", cx));
    step(cx, handle, |window, cx| window.press("enter", cx));
    assert!(cx.update(|cx| workspace.read(cx).list), "Show as List tidak jalan");
}

#[gpui_kit::test]
fn palette_escape_closes(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    let pid = cx.update(|cx| workspace.read(cx).pid.clone());
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    assert!(palette_state(&workspace, cx).is_some());
    step(cx, handle, |window, cx| window.press("escape", cx));
    assert!(palette_state(&workspace, cx).is_none(), "Escape tidak menutup palette");
    // Fokus kembali ke window: shortcut langsung jalan lagi.
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    assert!(palette_state(&workspace, cx).is_some());
    assert_eq!(cx.update(|cx| workspace.read(cx).pid.clone()), pid);
}

// ---- Fokus keyboard dan paritas (F4.11) ----

/// Focus handle implisit milik `id`. `focused()` test support hanya mengenal handle eksplisit,
/// jadi handle diambil dengan mouse down di elemen (gpui memfokuskannya), lalu dilepas di luar
/// supaya tidak jadi klik.
fn handle_of(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &ElementId) -> FocusHandle {
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, point};
    let modifiers = Modifiers::default();
    step(cx, handle, |window, cx| {
        let position = window.find(id.clone()).bounds().center();
        assert!(position.y < window.viewport_size().height, "{id:?} di luar layar: perbesar window test");
        window.dispatch_event(
            MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false }
                .to_platform_input(),
            cx,
        );
        let focused = window.focused(cx).expect("mouse down memfokuskan elemen");
        let outside = point(px(-10.0), px(-10.0));
        window.dispatch_event(
            MouseUpEvent { button: MouseButton::Left, position: outside, modifiers, click_count: 1 }
                .to_platform_input(),
            cx,
        );
        focused
    })
}

/// Tekan `key` sampai `target` fokus; false bila tidak pernah.
fn tab_to(cx: &mut TestAppContext, handle: AnyWindowHandle, target: &FocusHandle, key: &str) -> bool {
    // 80 cukup untuk semua stop sidebar plus beberapa card; tiap putaran merender ulang window.
    (0..80).any(|_| {
        step(cx, handle, |window, cx| {
            window.press(key, cx);
            target.is_focused(window)
        })
    })
}

/// Elemen `id` bisa dicapai dengan `key` dari tempat lain.
fn reaches(cx: &mut TestAppContext, handle: AnyWindowHandle, id: ElementId, key: &str) -> bool {
    let target = handle_of(cx, handle, &id);
    step(cx, handle, |window, cx| window.press(key, cx));
    tab_to(cx, handle, &target, key)
}

fn first_task(workspace: &Entity<Workspace>, cx: &mut TestAppContext) -> String {
    cx.update(|cx| {
        let ws = workspace.read(cx);
        ws.lanes.iter().find_map(|lane| ws.shown(lane).first().map(|t| t.id.clone())).expect("ada task")
    })
}

#[gpui_kit::test]
fn tab_reaches_rows_and_cards(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 1400.0, 3000.0);
    let task = first_task(&workspace, cx);
    let project = cx.update(|cx| workspace.read(cx).projects[0].id.clone());
    assert!(reaches(cx, handle, "nav-home".into(), "tab"), "baris sidebar");
    assert!(reaches(cx, handle, name("card", &task), "tab"), "card");
    assert!(reaches(cx, handle, "nav-home".into(), "shift-tab"), "Shift-Tab kembali");

    step(cx, handle, |window, cx| window.click("mode-list", cx));
    assert!(reaches(cx, handle, name("row", &task), "tab"), "baris List");
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    assert!(reaches(cx, handle, name("home-project", &project), "tab"), "kartu project Home");

    // Selama ada dialog, Tab tidak masuk ke halaman di belakangnya.
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_some()));
    for _ in 0..10 {
        let escaped = step(cx, handle, |window, cx| {
            window.press("tab", cx);
            let dialog = workspace.read(cx).dialog.as_ref().expect("dialog").focus_handle(cx);
            !dialog.contains_focused(window, cx)
        });
        assert!(!escaped, "Tab menembus dialog");
    }
}

#[gpui_kit::test]
fn enter_activates_focused_row(cx: &mut TestAppContext) {
    use crate::state::View;
    let (handle, workspace) = open_sized(cx, 1400.0, 3000.0);
    let task = first_task(&workspace, cx);

    // Enter di card membuka panel; fokus tetap di card.
    let card = handle_of(cx, handle, &name("card", &task));
    assert!(tab_to(cx, handle, &card, "tab"));
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).selected.as_deref(), Some(task.as_str())));
    step(cx, handle, |window, _| assert!(card.is_focused(window), "fokus tetap di card"));
    step(cx, handle, |window, cx| window.press("escape", cx));

    let modules = handle_of(cx, handle, &"nav-modules".into());
    assert!(tab_to(cx, handle, &modules, "shift-tab"));
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).view, View::Modules));

    // Enter di kartu project Home: kartunya hilang dari layar, shortcut tetap hidup.
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    let project = cx.update(|cx| workspace.read(cx).projects[1].id.clone());
    let target = handle_of(cx, handle, &name("home-project", &project));
    assert!(tab_to(cx, handle, &target, "tab"));
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert_eq!(workspace.read(cx).pid, project));
    step(cx, handle, |_, _| {});
    step(cx, handle, |window, cx| window.press("ctrl-k", cx));
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_some(), "shortcut mati setelah fokus hilang"));
}

#[gpui_kit::test]
fn toolbar_matches_gtk(cx: &mut TestAppContext) {
    let (handle, _) = open(cx);
    step(cx, handle, |window, _| {
        let lefts: Vec<_> = ["mode-kanban", "mode-list", "filter-button", "display-button", "add-item"]
            .map(|id| window.find(id).bounds().left())
            .into();
        assert!(lefts.windows(2).all(|pair| pair[0] < pair[1]), "urutan toolbar: {lefts:?}");
        assert!(window.find("mode-kanban-text").visible() && window.find("mode-list-text").visible());
    });

    let (narrow, _) = open_sized(cx, 1000.0, 800.0);
    step(cx, narrow, |window, _| {
        assert!(window.find("mode-kanban").visible() && window.find("mode-list").visible());
        assert!(window.try_find("mode-kanban-text").is_none());
        assert!(window.try_find("mode-list-text").is_none());
    });
}

#[gpui_kit::test]
fn home_fits_narrow_window(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 800.0, 3000.0);
    step(cx, handle, |window, cx| window.click("nav-home", cx));
    let projects: Vec<String> = cx.update(|cx| workspace.read(cx).projects.iter().map(|p| p.id.clone()).collect());
    step(cx, handle, |window, _| {
        for id in &projects {
            let card = window.find(name("home-project", id)).bounds();
            assert!(card.right() <= px(800.0), "kartu project terpotong: {card:?}");
        }
    });

    let (wide, _) = open_sized(cx, 1600.0, 3000.0);
    step(cx, wide, |window, cx| window.click("nav-home", cx));
    step(cx, wide, |window, _| {
        let (overdue, week) = (window.find("home-overdue").bounds(), window.find("home-week").bounds());
        assert_eq!(overdue.top(), week.top(), "berdampingan");
        assert_ne!(overdue.size.height, week.size.height, "tinggi mengikuti isi masing-masing");
    });
}

#[gpui_kit::test]
fn rename_keeps_agent_edit(cx: &mut TestAppContext) {
    let (handle, workspace) = open(cx);
    step(cx, handle, |window, cx| window.click("nav-modules", cx));
    let (store, module) = cx.update(|cx| {
        let ws = workspace.read(cx);
        (ws.store.clone(), ws.modules[0].clone())
    });
    pick(cx, handle, name("module-menu", &module.id), 3);
    // "Agent" mengubah description selama prompt rename terbuka.
    store.update_module(openboard_core::Module { description: "dari agent".into(), ..module.clone() }).unwrap();
    type_in_prompt(cx, handle, "Nama baru");
    cx.update(|cx| {
        let edited = workspace.read(cx).modules.iter().find(|m| m.id == module.id).cloned().unwrap();
        assert_eq!(edited.description, "dari agent");
        assert!(edited.name.contains("Nama baru"), "{}", edited.name);
    });

    step(cx, handle, |window, cx| window.click("nav-labels", cx));
    let label = cx.update(|cx| workspace.read(cx).labels[0].clone());
    let color = if label.color == "red" { "blue" } else { "red" };
    pick(cx, handle, name("label-menu", &label.id), 1);
    store.update_label(openboard_core::TaskLabel { color: color.into(), ..label.clone() }).unwrap();
    type_in_prompt(cx, handle, "Label baru");
    cx.update(|cx| {
        let edited = workspace.read(cx).labels.iter().find(|l| l.id == label.id).cloned().unwrap();
        assert_eq!(edited.color, color);
        assert!(edited.name.contains("Label baru"), "{}", edited.name);
    });
}

#[gpui_kit::test]
fn open_option_shows_dialog(cx: &mut TestAppContext) {
    use crate::env::Open;
    for (value, id) in [
        ("new-task", "dialog"),
        ("new-project", "dialog"),
        ("project", "dialog"),
        ("settings", "settings-appearance"),
        ("search", "palette-input"),
        ("icon", "icon-picker"),
        ("theme", "theme-editor"),
    ] {
        let store = ProjectStore::open(":memory:".into()).expect("store memory");
        store.import_json(SAMPLE.into(), ImportMode::Replace).expect("import sample");
        let options = Options { open: Some(Open::parse(value).expect(value)), ..options() };
        let (handle, workspace) = open_with(cx, store, options, 1400.0, 900.0);
        step(cx, handle, |window, _| assert!(window.find(id).visible(), "{value} tidak terbuka"));
        assert!(cx.update(|cx| workspace.read(cx).blocked()), "{value}");
    }
    assert_eq!(Open::parse("nope"), None);
}

#[gpui_kit::test]
fn tab_confirms_delete(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 1400.0, 3000.0);
    // Panel task di belakang punya input dan editor sendiri: Tab tidak boleh sampai ke sana.
    let task = first_task(&workspace, cx);
    step(cx, handle, |window, cx| window.click(name("card", &task), cx));
    step(cx, handle, |window, cx| window.click("nav-labels", cx));
    let label = cx.update(|cx| workspace.read(cx).labels[0].id.clone());
    pick(cx, handle, name("label-menu", &label), crate::parts::TOKENS.len() + 1);
    step(cx, handle, |_, _| {});

    let inside = |cx: &mut TestAppContext| {
        step(cx, handle, |window, cx| {
            let dialog = workspace.read(cx).dialog.as_ref().expect("dialog").focus_handle(cx);
            dialog.contains_focused(window, cx)
        })
    };
    assert!(inside(cx), "konfirmasi mengambil fokus");
    for key in ["tab", "shift-tab"] {
        for _ in 0..5 {
            step(cx, handle, |window, cx| window.press(key, cx));
            assert!(inside(cx), "{key} menembus dialog");
        }
    }
    let ok = handle_of(cx, handle, &"dialog-ok".into());
    step(cx, handle, |window, cx| window.press("shift-tab", cx));
    assert!(tab_to(cx, handle, &ok, "tab"), "Tab sampai ke tombol Delete");
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| {
        let ws = workspace.read(cx);
        assert!(ws.dialog.is_none());
        assert!(ws.labels.iter().all(|l| l.id != label), "label terhapus");
    });
}

#[gpui_kit::test]
fn tab_reaches_buttons(cx: &mut TestAppContext) {
    let (handle, workspace) = open_sized(cx, 1400.0, 3000.0);
    assert!(reaches(cx, handle, "mode-list".into(), "tab"), "toolbar");
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert!(workspace.read(cx).list, "Enter di tombol List"));
    assert!(reaches(cx, handle, "add-item".into(), "tab"), "Add work item");
    assert!(reaches(cx, handle, "new-project".into(), "tab"), "bottom bar");
    assert!(reaches(cx, handle, "settings".into(), "tab"), "gear");
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_some(), "Enter di gear"));
    step(cx, handle, |_, _| {});

    for id in ["settings-export", "settings-import", "dialog-cancel"] {
        assert!(reaches(cx, handle, id.into(), "tab"), "{id}");
    }
    step(cx, handle, |window, cx| window.press("enter", cx));
    cx.update(|cx| assert!(workspace.read(cx).dialog.is_none(), "Enter di Close"));
}

#[gpui_kit::test]
fn tab_scrolls_to_offscreen_card(cx: &mut TestAppContext) {
    // Window sempit dan pendek: card terakhir lane paling kanan ada di luar board dua arah.
    let (handle, workspace) = open_sized(cx, 900.0, 500.0);
    let lane = cx.update(|cx| workspace.read(cx).lanes.last().expect("ada lane").id.clone());
    step(cx, handle, |_, cx| {
        workspace.update(cx, |w, cx| {
            for n in 0..8 {
                let result = w.store.create_task(lane.clone(), format!("Tambahan {n}"), false);
                assert!(w.act(result, cx).is_some());
            }
        })
    });
    let (card, board, list) = cx.update(|cx| {
        let ws = workspace.read(cx);
        let last = ws.lanes.last().and_then(|lane| ws.shown(lane).last().map(|t| t.id.clone())).expect("ada task");
        (name("card", &last), ws.scroll("board"), ws.scroll(format!("lane-list-{lane}")))
    });
    let inside = |cx: &mut TestAppContext| {
        step(cx, handle, |window, _| {
            let bounds = window.find(card.clone()).bounds();
            let x = bounds.left() >= board.bounds().left() && bounds.right() <= board.bounds().right();
            let y = bounds.top() >= list.bounds().top() && bounds.bottom() <= list.bounds().bottom();
            (x, y)
        })
    };
    assert_eq!(inside(cx), (false, false), "card harus mulai di luar layar");

    // `handle_of` butuh card di layar: gulir dulu, lalu kembalikan ke awal.
    let scroll_to = |cx: &mut TestAppContext, end: f32| {
        step(cx, handle, |window, _| {
            board.set_offset(point(-board.max_offset().x * end, px(0.0)));
            list.set_offset(point(px(0.0), -list.max_offset().y * end));
            window.refresh();
        })
    };
    scroll_to(cx, 1.0);
    let target = handle_of(cx, handle, &card);
    scroll_to(cx, 0.0);
    step(cx, handle, |window, cx| workspace.read(cx).focus.clone().focus(window, cx));
    assert_eq!(inside(cx), (false, false));

    // Mundur dari root: card terakhir ada di ujung urutan Tab.
    assert!(tab_to(cx, handle, &target, "shift-tab"), "card terakhir tidak terjangkau");
    step(cx, handle, |_, _| {});
    assert_eq!(inside(cx), (true, true), "card fokus tidak digulir ke layar");
}
