use std::sync::RwLock;

use crate::auth::{AuthStore, Session};
use crate::error::{MerakiError, Result};

pub struct EnvStore {
    memory: RwLock<Option<Session>>,
}

impl EnvStore {
    pub fn new() -> Self {
        Self {
            memory: RwLock::new(None),
        }
    }

    fn read_from_env() -> Option<Session> {
        let access = std::env::var("MERAKI_ACCESS_TOKEN").ok()?;
        if access.trim().is_empty() {
            return None;
        }
        let refresh = std::env::var("MERAKI_REFRESH_TOKEN").unwrap_or_default();
        let user_id = std::env::var("MERAKI_USER_ID").unwrap_or_default();
        let email = std::env::var("MERAKI_EMAIL").unwrap_or_default();
        let expires_at = std::env::var("MERAKI_EXPIRES_AT")
            .ok()
            .and_then(|v| v.trim().parse::<i64>().ok());
        Some(Session {
            access_token: access,
            refresh_token: refresh,
            expires_at,
            user_id,
            email,
        })
    }
}

impl Default for EnvStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthStore for EnvStore {
    fn backend_name(&self) -> &'static str {
        "env"
    }

    fn location_description(&self) -> String {
        "MERAKI_ACCESS_TOKEN / MERAKI_REFRESH_TOKEN env vars (in-memory only for writes)"
            .to_string()
    }

    fn load(&self) -> Result<Option<Session>> {
        let guard = self
            .memory
            .read()
            .map_err(|_| MerakiError::AuthStore("env store lock poisoned".to_string()))?;
        if let Some(s) = guard.as_ref() {
            return Ok(Some(s.clone()));
        }
        Ok(Self::read_from_env())
    }

    fn save(&self, session: &Session) -> Result<()> {
        let mut guard = self
            .memory
            .write()
            .map_err(|_| MerakiError::AuthStore("env store lock poisoned".to_string()))?;
        *guard = Some(session.clone());
        Ok(())
    }

    fn clear(&self) -> Result<()> {
        let mut guard = self
            .memory
            .write()
            .map_err(|_| MerakiError::AuthStore("env store lock poisoned".to_string()))?;
        *guard = None;
        Ok(())
    }
}
