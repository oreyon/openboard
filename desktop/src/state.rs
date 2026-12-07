//! Halaman yang tampil dan filter board, port dari `linux/src/main.rs`.

use openboard_core::{Priority, TaskItem, TaskKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum View {
    Home,
    Overview,
    #[default]
    Items,
    Modules,
    Labels,
    Archived,
}

impl View {
    /// Nilai `OPENBOARD_VIEW`. `board` dan `list` sama-sama `Items`; mode list dibaca terpisah.
    pub fn parse(value: &str) -> Option<View> {
        Some(match value.trim() {
            "home" => View::Home,
            "overview" => View::Overview,
            "board" | "list" => View::Items,
            "modules" => View::Modules,
            "labels" => View::Labels,
            "archived" => View::Archived,
            _ => return None,
        })
    }

    /// Nama pendek untuk id elemen (`nav-<slug>`, `page-<slug>`).
    pub fn slug(self) -> &'static str {
        match self {
            View::Home => "home",
            View::Overview => "overview",
            View::Items => "items",
            View::Modules => "modules",
            View::Labels => "labels",
            View::Archived => "archived",
        }
    }
}

/// Menu Filters: work item lolos bila cocok dengan setiap bagian yang diisi.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Filter {
    pub kinds: Vec<TaskKind>,
    pub priorities: Vec<Priority>,
    pub labels: Vec<String>,
    pub module: Option<String>,
}

#[allow(dead_code)]
impl Filter {
    pub fn module(id: &str) -> Filter {
        Filter { module: Some(id.to_string()), ..Filter::default() }
    }

    pub fn label(id: &str) -> Filter {
        Filter { labels: vec![id.to_string()], ..Filter::default() }
    }

    pub fn active(&self) -> bool {
        *self != Filter::default()
    }

    pub fn matches(&self, task: &TaskItem) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&task.kind))
            && (self.priorities.is_empty() || self.priorities.contains(&task.priority))
            && (self.labels.is_empty() || self.labels.iter().any(|id| task.label_ids.contains(id)))
            && self.module.as_ref().is_none_or(|id| task.module_id.as_ref() == Some(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openboard_core::ProjectStore;

    #[test]
    fn filter_matches() {
        let store = ProjectStore::open(":memory:".into()).unwrap();
        let sample = include_str!("../../samples/sample-data.json");
        store.import_json(sample.into(), openboard_core::ImportMode::Replace).unwrap();
        let project = store.projects(false).unwrap().remove(0);
        let lane = store.lanes(project.id.clone()).unwrap().remove(0);
        let mut task = store.create_task(lane.id, "Filter me".into(), false).unwrap();
        task.kind = TaskKind::Bug;
        task.priority = Priority::High;
        task.label_ids = vec!["l1".into()];
        task.module_id = Some("m1".into());

        assert!(!Filter::default().active());
        assert!(Filter::default().matches(&task));
        assert!(Filter::label("l1").matches(&task));
        assert!(!Filter::label("l2").matches(&task));
        assert!(Filter::module("m1").matches(&task));
        assert!(!Filter::module("m2").matches(&task));
        let kinds = Filter { kinds: vec![TaskKind::Feature], ..Filter::default() };
        assert!(kinds.active());
        assert!(!kinds.matches(&task));
        // Semua bagian harus cocok sekaligus.
        let both = Filter { priorities: vec![Priority::High], ..Filter::module("m1") };
        assert!(both.matches(&task));
        let mismatch = Filter { priorities: vec![Priority::Low], ..Filter::module("m1") };
        assert!(!mismatch.matches(&task));

        assert_eq!(View::parse("board"), Some(View::Items));
        assert_eq!(View::parse("archived"), Some(View::Archived));
        assert_eq!(View::parse("nope"), None);
    }
}
