//! Dialog Settings: semua pilihan langsung berlaku, tanpa Save. Port dari `settings` di
//! `linux/src/dialogs.rs`.

use gpui_kit::component::Sizable;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::DropdownMenu;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;
use openboard_core::Project;

use crate::assets;
use crate::dialogs::Dialog;
use crate::forms::field;
use crate::menu::{self, MenuItem};
use crate::panel;
use crate::parts;
use crate::theme::{self, Palette};
use crate::workspace::Workspace;

/// Pilihan accent app Mac; yang pertama mengikuti sistem.
const ACCENTS: [&str; 10] =
    ["system", "indigo", "blue", "purple", "pink", "red", "orange", "green", "teal", "graphite"];
const APPEARANCES: [&str; 3] = ["System", "Light", "Dark"];

impl Workspace {
    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let archived = self.archived_projects();
        self.set_dialog(Some(Dialog::Settings { archived, focus }));
        cx.notify();
    }

    /// Dibaca saat dialog dibuka dan setelah Restore, bukan di render.
    fn archived_projects(&mut self) -> Vec<Project> {
        match self.store.projects(true) {
            Ok(projects) => projects.into_iter().filter(|p| p.archived).collect(),
            Err(error) => {
                self.error = Some(format!("Couldn't read projects: {error}"));
                Vec::new()
            }
        }
    }

    fn restore_project(&mut self, id: String, cx: &mut Context<Self>) {
        self.act(self.store.set_project_archived(id, false), cx);
        let fresh = self.archived_projects();
        if let Some(Dialog::Settings { archived, .. }) = &mut self.dialog {
            *archived = fresh;
        }
    }

    fn set_app_icon(&mut self, name: &str, cx: &mut Context<Self>) {
        #[cfg(all(target_os = "linux", not(test)))]
        if let Err(error) = assets::write_launcher_icon(name) {
            return self.show_error(error, cx);
        }
        self.settings.icon = name.to_string();
        self.save_settings();
        cx.notify();
    }
}

/// Isi dialog Settings, tanpa pembungkus dialog.
pub fn settings_dialog(
    workspace: &Workspace,
    archived: &[Project],
    palette: &Palette,
    cx: &mut Context<Workspace>,
) -> Div {
    let fg = palette.page_fg;
    let dim = fg.alpha(0.6);

    let looks = APPEARANCES
        .iter()
        .enumerate()
        .map(|(value, name)| {
            MenuItem::new(*name, move |ws: &mut Workspace, window, cx| ws.set_appearance(value as u8, window, cx))
        })
        .collect();
    let look = APPEARANCES[usize::from(workspace.settings.appearance.min(2))];
    let appearance = panel::choice_with("settings-appearance", look.into(), looks, fg, palette.border, true, cx);

    let accents = div().flex().gap(px(2.0)).children(ACCENTS.iter().map(|&name| {
        let on = workspace.settings.accent == name;
        let tip = if name == "system" { "Use the desktop's accent color" } else { name };
        parts::focus_stop(
            div()
                .id(SharedString::from(format!("settings-accent-{name}")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.0))
                .rounded_full()
                .border_2()
                .border_color(fg.alpha(if on { 0.8 } else { 0.0 }))
                .cursor_pointer()
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.set_accent(name.to_string(), window, cx)))
                .child(div().size(px(16.0)).rounded_full().bg(theme::accent(name, palette.dark).rgba())),
            true,
            palette.accent,
        )
        .test_support()
    }));

    let icons: Vec<MenuItem> = assets::APP_ICONS
        .iter()
        .map(|&(name, _)| MenuItem::new(name, move |ws: &mut Workspace, _, cx| ws.set_app_icon(name, cx)))
        .collect();
    let items = menu::builder(cx.weak_entity(), icons);
    // 20 nama: dibatasi tingginya supaya tetap muat di window pendek.
    let icon = Button::new("settings-icon")
        .tab_stop(true)
        .label(assets::app_icon_name(&workspace.settings.icon))
        .small()
        .w(px(150.0))
        .bg(fg.alpha(0.08))
        .border_1()
        .border_color(palette.border)
        .text_color(fg.rgba())
        .tooltip("Launchers may show the new icon only after you log in again.")
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
            items(menu.max_h(px(320.0)).scrollable(true), window, cx)
        });

    let export = parts::pill("settings-export", "Export everything…", fg, false, true)
        .on_click(cx.listener(|this, _, window, cx| this.export(None, window, cx)))
        .test_support();
    let import = parts::pill("settings-import", "Import…", fg, false, true)
        .on_click(cx.listener(|this, _, window, cx| this.import(window, cx)))
        .test_support();

    // `:memory:` tidak punya path.
    let path = workspace.store_path.as_ref().map(|path| {
        let text = path.display().to_string();
        let copied = text.clone();
        let copy = parts::pill("settings-copy-path", "Copy", fg, false, true)
            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copied.clone())))
            .test_support();
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w(px(0.0)).text_size(px(11.0)).text_color(dim).child(text))
            .child(copy)
    });

    let rows = archived.iter().map(|project| {
        let id = project.id.clone();
        let restore = parts::pill(SharedString::from(format!("settings-restore-{id}")), "Restore", fg, false, true)
            .on_click(cx.listener(move |this, _, _, cx| this.restore_project(id.clone(), cx)))
            .test_support();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w(px(0.0)).truncate().child(project.name.clone()))
            .child(restore)
    });
    let list =
        div().id("settings-archived").flex().flex_col().gap_1().max_h(px(160.0)).overflow_y_scroll().children(rows);

    let mut body = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).mb_1().child("Settings"))
        .child(field("Appearance", appearance, fg))
        .child(field("Accent", accents, fg))
        .child(field("App icon", icon, fg))
        .child(field("Data", div().flex().gap_2().child(export).child(import), fg))
        .children(path)
        .child(
            div()
                .text_size(px(11.0))
                .text_color(dim)
                .child("A JSON backup is written to Backups beside it once a day."),
        );
    if !archived.is_empty() {
        body = body
            .child(div().font_weight(FontWeight::SEMIBOLD).mt_2().child("Archived projects"))
            .child(parts::reveal_in(list, workspace.scroll("settings-archived")));
    }
    body
}
