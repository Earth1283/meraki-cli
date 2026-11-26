pub mod env_store;
pub mod file_store;
pub mod keyring_store;

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::config::{AppConfig, AuthBackend};
use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Zeroize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: Option<i64>,
    pub user_id: String,
    pub email: String,
}

pub trait AuthStore: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn location_description(&self) -> String;
    fn load(&self) -> Result<Option<Session>>;
    fn save(&self, session: &Session) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

/// Builds the configured AuthStore implementation.
pub fn build_auth_store(
    backend: AuthBackend,
    config: &AppConfig,
    config_path: Option<&Path>,
) -> Arc<dyn AuthStore> {
    match backend {
        AuthBackend::Keyring => Arc::new(keyring_store::KeyringStore::new()),
        AuthBackend::EncryptedFile => Arc::new(file_store::EncryptedFileStore::new(
            config.resolved_encrypted_session_path(config_path),
        )),
        AuthBackend::PlainFile => Arc::new(file_store::PlainFileStore::new(
            config.resolved_plain_session_path(config_path),
        )),
        AuthBackend::Env => Arc::new(env_store::EnvStore::new()),
    }
}
