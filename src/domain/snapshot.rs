use std::fs;
use std::path::PathBuf;

use crate::api::types::FullDataset;
use crate::config::AppConfig;
use crate::error::Result;

pub struct SnapshotStore {
    dir: PathBuf,
}

impl SnapshotStore {
    pub fn default_store() -> Self {
        Self {
            dir: AppConfig::default_cache_dir().join("snapshots"),
        }
    }

    pub fn with_dir(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path_for(&self, user_id: &str) -> PathBuf {
        let safe: String = user_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        self.dir.join(format!("{safe}.json"))
    }

    pub fn load(&self, user_id: &str) -> Result<Option<FullDataset>> {
        if user_id.is_empty() {
            return Ok(None);
        }
        match fs::read_to_string(self.path_for(user_id)) {
            Ok(raw) => Ok(serde_json::from_str(&raw)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save(&self, user_id: &str, dataset: &FullDataset) -> Result<()> {
        if user_id.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(&self.dir)?;
        let path = self.path_for(user_id);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_string(dataset)?)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn clear(&self, user_id: &str) -> Result<()> {
        if user_id.is_empty() {
            return Ok(());
        }
        match fs::remove_file(self.path_for(user_id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}
