//! Home: sapaan, tanggal, lalu Overdue dan Due this week berdampingan, In progress, dan kartu
//! project. Port dari `home` di `linux/src/pages.rs`; datanya `Workspace::all_tasks`.

use gpui_kit::*;
use openboard_core::{Project, TaskItem, TaskStatus};

use crate::dates;
use crate::pages::list::task_line;
use crate::parts;
use crate::theme::Palette;
use crate::workspace::Workspace;

/// Belum selesai dan due date sebelum `today` (`YYYY-MM-DD`).
pub fn is_overdue(task: &TaskItem, today: &str) -> bool {
    task.status != TaskStatus::Done && task.due_date.as_deref().is_some_and(|due| due < today)
}

/// Grup Home untuk satu task: `[overdue, due this week, in progress]`.
fn groups(task: &TaskItem, today: &str, week: &str) -> [bool; 3] {
    let due = task.due_date.as_deref();
    let open = task.status != TaskStatus::Done;
    [is_overdue(task, today), open && due.is_some_and(|d| d >= today && d <= week), task.status == TaskStatus::Doing]
}

pub fn page(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let fg = palette.page_fg;
    let now = workspace.clock.now();
    let today_date = now.date();
    let (today, week) = (dates::day_from(today_date, 0), dates::day_from(today_date, 7));

    let title = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(div().font_weight(FontWeight::BOLD).text_size(px(26.0)).child(dates::greeting(now.hour())))
        .child(div().text_color(fg.alpha(0.6)).child(dates::long_date(today_date)));

    let mut lines: [Vec<AnyElement>; 3] = Default::default();
    for project in &workspace.projects {
        let Some(tasks) = workspace.all_tasks.get(&project.id) else { continue };
        for task in tasks {
            for (index, wanted) in groups(task, &today, &week).into_iter().enumerate() {
                if wanted {
                    let line = task_line(workspace, palette, &project.key, task, cx).child(parts::project_tile(
                        project,
                        18.0,
                        fg.rgba(),
                    ));
                    lines[index].push(line.test_support().into_any_element());
                }
            }
        }
    }
    let specs = [
        ("home-overdue", "alert", "Overdue"),
        ("home-week", "calendar", "Due this week"),
        ("home-doing", "half", "In progress"),
    ];
    let mut blocks = specs.into_iter().zip(lines).map(|((id, icon, name), lines)| {
        let block = parts::block(icon, name, palette).id(id);
        let block = if lines.is_empty() {
            block.child(div().text_color(fg.alpha(0.6)).child("Nothing here."))
        } else {
            block.children(lines)
        };
        block.test_support()
    });
    let (overdue, week_block, doing) = (blocks.next().unwrap(), blocks.next().unwrap(), blocks.next().unwrap());
    // Berdampingan, setinggi isinya masing-masing; di bawah dua kali 300 px keduanya bertumpuk.
    let top = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(px(20.0))
        .child(overdue.flex_1().min_w(px(300.0)))
        .child(week_block.flex_1().min_w(px(300.0)));

    let body = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .px(px(if workspace.compact { 20.0 } else { 48.0 }))
        .py(px(if workspace.compact { 24.0 } else { 36.0 }))
        .child(title)
        .child(top)
        .child(doing)
        .child(projects(workspace, palette, cx));
    let page = div().id("page-home").flex_1().min_h(px(0.0)).overflow_y_scroll().child(body);
    parts::reveal_in(page, workspace.scroll("page-home")).test_support().into_any_element()
}

/// Block Projects: kartu `home-project-<id>` yang wrap sesuai lebar; klik membuka project.
fn projects(workspace: &Workspace, palette: &Palette, cx: &mut Context<Workspace>) -> Div {
    let mut block = parts::block("layers", "Projects", palette);
    let empty = Vec::new();
    if !workspace.projects.is_empty() {
        let mut row = div().flex().flex_wrap().gap(px(14.0));
        for project in &workspace.projects {
            let tasks = workspace.all_tasks.get(&project.id).unwrap_or(&empty);
            row = row.child(project_card(project, tasks, palette, !workspace.blocked(), cx));
        }
        block = block.child(row);
    }
    if workspace.projects.is_empty() {
        let new = parts::primary("home-new-project", "New project", palette.accent, !workspace.blocked())
            .on_click(cx.listener(|this, _, window, cx| this.open_project_form(None, window, cx)))
            .test_support();
        block = block.child(div().flex().child(new));
    }
    block
}

fn project_card(
    project: &Project,
    tasks: &[TaskItem],
    palette: &Palette,
    stop: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let fg = palette.page_fg;
    let dim = fg.alpha(0.6);
    let done = tasks.iter().filter(|t| t.status == TaskStatus::Done).count();
    let name = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(parts::project_tile(project, 26.0, fg.rgba()))
        .child(div().flex_1().min_w(px(0.0)).truncate().font_weight(FontWeight::SEMIBOLD).child(project.name.clone()))
        .child(div().text_size(px(11.0)).text_color(dim).child(project.key.clone()));
    let bar = div().flex().child(parts::progress(done, tasks.len(), fg, palette.accent));
    let numbers = div()
        .flex()
        .text_size(px(11.0))
        .text_color(dim)
        .child(format!("{} open", tasks.len() - done))
        .child(div().flex_1())
        .child(super::overview::percent(done, tasks.len()));
    let pid = project.id.clone();
    let card = div()
        .id(SharedString::from(format!("home-project-{}", project.id)))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .w(px(260.0))
        .px(px(13.0))
        .py(px(11.0))
        .border_1()
        .border_color(fg.alpha(0.0))
        .rounded(px(10.0))
        .bg(palette.lane.rgba())
        .cursor_pointer()
        .hover(move |style| style.bg(fg.alpha(0.06)))
        .child(name)
        .child(bar)
        .child(numbers)
        .on_click(cx.listener(move |this, _, _, cx| this.open_project(pid.clone(), cx)));
    parts::focus_stop(card, stop, palette.accent).test_support()
}
