use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarReminder {
    pub id: String,
    pub title: String,
    pub date: String,
    pub note: Option<String>,
}

pub struct ReminderStore {
    path: PathBuf,
}

impl ReminderStore {
    pub fn default_store() -> Self {
        Self {
            path: AppConfig::default_data_dir().join("reminders.json"),
        }
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn list(&self) -> Result<Vec<CalendarReminder>> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => Ok(serde_json::from_str(&raw)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    fn save(&self, items: &[CalendarReminder]) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(items)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }

    pub fn add(&self, title: &str, date: &str, note: Option<&str>) -> Result<CalendarReminder> {
        let mut items = self.list()?;
        let id = format!(
            "rem-{}-{}",
            Utc::now().timestamp_millis(),
            items.len() + 1
        );
        let item = CalendarReminder {
            id,
            title: title.trim().to_string(),
            date: date.trim().to_string(),
            note: note
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
        };
        items.push(item.clone());
        items.sort_by(|a, b| a.date.cmp(&b.date));
        self.save(&items)?;
        Ok(item)
    }

    pub fn remove(&self, id_or_prefix: &str) -> Result<bool> {
        let mut items = self.list()?;
        let before = items.len();
        items.retain(|r| r.id != id_or_prefix && !r.id.starts_with(id_or_prefix));
        let removed = items.len() < before;
        if removed {
            self.save(&items)?;
        }
        Ok(removed)
    }
}
