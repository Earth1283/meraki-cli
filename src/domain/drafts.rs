use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDraft {
    pub assignment_id: String,
    pub body: String,
    pub file_path: Option<String>,
    pub updated_at: i64,
    pub cloud_dirty: bool,
    pub synced_at: Option<i64>,
}

pub struct DraftStore {
    root: PathBuf,
}

impl DraftStore {
    pub fn default_store() -> Self {
        Self {
            root: AppConfig::default_data_dir().join("drafts"),
        }
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    fn user_file(&self, user_id: &str) -> PathBuf {
        let safe_uid: String = user_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        self.root.join(format!("{safe_uid}.json"))
    }

    fn load_map(&self, user_id: &str) -> Result<HashMap<String, LocalDraft>> {
        let path = self.user_file(user_id);
        match fs::read_to_string(&path) {
            Ok(raw) => Ok(serde_json::from_str(&raw)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    fn save_map(&self, user_id: &str, map: &HashMap<String, LocalDraft>) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let path = self.user_file(user_id);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string_pretty(map)?)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn list(&self, user_id: &str) -> Result<Vec<LocalDraft>> {
        let mut drafts: Vec<LocalDraft> = self.load_map(user_id)?.into_values().collect();
        drafts.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        Ok(drafts)
    }

    pub fn read(&self, user_id: &str, assignment_id: &str) -> Result<Option<LocalDraft>> {
        Ok(self.load_map(user_id)?.remove(assignment_id))
    }

    pub fn write(&self, user_id: &str, draft: LocalDraft) -> Result<()> {
        let mut map = self.load_map(user_id)?;
        map.insert(draft.assignment_id.clone(), draft);
        self.save_map(user_id, &map)
    }

    pub fn save_text(
        &self,
        user_id: &str,
        assignment_id: &str,
        body: String,
        file_path: Option<String>,
        cloud_dirty: bool,
        synced_at: Option<i64>,
    ) -> Result<LocalDraft> {
        let draft = LocalDraft {
            assignment_id: assignment_id.to_string(),
            body,
            file_path,
            updated_at: Utc::now().timestamp(),
            cloud_dirty,
            synced_at,
        };
        self.write(user_id, draft.clone())?;
        Ok(draft)
    }

    pub fn remove(&self, user_id: &str, assignment_id: &str) -> Result<bool> {
        let mut map = self.load_map(user_id)?;
        let existed = map.remove(assignment_id).is_some();
        if existed {
            self.save_map(user_id, &map)?;
        }
        Ok(existed)
    }
}
