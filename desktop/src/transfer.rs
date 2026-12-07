//! Export, import, dan backup, sama dengan `linux/src/dialogs.rs` dan `linux/src/main.rs`.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use jiff::civil::Date;
use openboard_core::{ImportMode, Project, ProjectStore};

use crate::workspace::Workspace;

/// Jumlah file di folder `Backups` yang disimpan.
const KEEP: usize = 14;

/// Folder `Backups` di samping file store.
fn backups_folder(store_path: &Path) -> PathBuf {
    store_path.parent().unwrap_or(Path::new(".")).join("Backups")
}

/// Tulis export JSON ke `OpenBoard <hari> <tag>.json`; `false` bila gagal.
fn write_backup(store: &ProjectStore, folder: &Path, day: Date, tag: &str) -> bool {
    let name = format!("OpenBoard {day} {tag}");
    let Ok(json) = store.export_json() else { return false };
    let written = std::fs::create_dir_all(folder).is_ok()
        && std::fs::write(folder.join(format!("{}.json", name.trim_end())), json).is_ok();
    if !written {
        eprintln!("openboard-desktop: backup ke {} gagal", folder.display());
    }
    written
}

/// Satu backup per hari, 14 file terbaru disimpan.
pub fn back_up_if_due(store: &ProjectStore, store_path: &Path, day: Date) {
    let folder = backups_folder(store_path);
    let mut names: Vec<String> = std::fs::read_dir(&folder)
        .map(|entries| entries.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    names.retain(|name| name.ends_with(".json"));
    let today = format!("OpenBoard {day}");
    if names.iter().any(|name| name.starts_with(&today)) || !write_backup(store, &folder, day, "") {
        return;
    }
    names.sort();
    // Satu tempat sudah dipakai backup yang baru ditulis.
    for old in names.iter().rev().skip(KEEP - 1) {
        let _ = std::fs::remove_file(folder.join(old));
    }
}

/// Folder awal dialog file: Documents user, atau folder store.
fn start_folder(store_path: Option<&Path>) -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join("Documents"))
        .filter(|documents| documents.is_dir())
        .or_else(|| store_path.and_then(Path::parent).map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn export_name(project: Option<&Project>) -> String {
    project.map_or_else(|| "OpenBoard.json".into(), |p| format!("OpenBoard {}.json", p.key))
}

impl Workspace {
    /// Export semua, atau satu `project`, ke file yang dipilih lewat dialog sistem.
    pub fn export(&mut self, project: Option<Project>, window: &mut Window, cx: &mut Context<Self>) {
        let folder = start_folder(self.store_path.as_deref());
        let chosen = cx.prompt_for_new_path(&folder, Some(&export_name(project.as_ref())));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            this.update(cx, |workspace, cx| workspace.export_to(project.as_ref(), &path, cx)).ok();
        })
        .detach();
    }

    fn export_to(&mut self, project: Option<&Project>, path: &Path, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        let json = match project {
            Some(p) => self.store.export_project_json(p.id.clone()),
            None => self.store.export_json(),
        };
        match json {
            Ok(json) => {
                if let Err(error) = std::fs::write(path, json) {
                    self.show_error(format!("Couldn't write {}: {error}", path.display()), cx);
                }
            }
            Err(error) => self.show_error(error.to_string(), cx),
        }
    }

    /// Pilih file, lalu tanya Merge atau Replace.
    pub fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update_in(cx, |workspace, window, cx| workspace.ask_import(&path, window, cx)).ok();
        })
        .detach();
    }

    fn ask_import(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let json = match std::fs::read_to_string(path) {
            Ok(json) => json,
            Err(error) => return self.show_error(format!("Couldn't read {}: {error}", path.display()), cx),
        };
        self.choose(
            "Import this file?",
            "Merge adds its items and overwrites items with the same id. Replace deletes everything here first.",
            ["Merge", "Replace everything"],
            move |workspace, choice, _, cx| {
                let mode = if choice == 0 { ImportMode::Merge } else { ImportMode::Replace };
                workspace.import_json(json.clone(), mode, cx);
            },
            window,
            cx,
        );
    }

    fn import_json(&mut self, json: String, mode: ImportMode, cx: &mut Context<Self>) {
        self.flush_panel(cx);
        // Replace tidak bisa di-undo dari app: simpan isi lama dulu, atau jangan ganti.
        if mode == ImportMode::Replace {
            let day = self.clock.today();
            let backed_up = self
                .store_path
                .as_deref()
                .is_some_and(|path| write_backup(&self.store, &backups_folder(path), day, "before import"));
            if !backed_up {
                return self.show_error("Couldn't write a backup first, so nothing was replaced.", cx);
            }
        }
        if let Some(summary) = self.act(self.store.import_json(json, mode), cx) {
            let message = format!("Imported {} projects and {} work items.", summary.projects, summary.tasks);
            self.show_notice(message, cx);
        }
    }

    /// Backup harian di background executor supaya start dan UI tidak tertahan.
    pub fn back_up(&self, cx: &mut Context<Self>) {
        let Some(path) = self.store_path.clone() else { return };
        let (store, day) = (self.store.clone(), self.clock.today());
        cx.background_executor().spawn(async move { back_up_if_due(&store, &path, day) }).detach();
    }
}
