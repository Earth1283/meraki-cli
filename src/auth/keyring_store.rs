use keyring::Entry;

use crate::auth::{AuthStore, Session};
use crate::error::{MerakiError, Result};

const SERVICE_NAME: &str = "meraki-cli";
const ENTRY_USER: &str = "session";

pub struct KeyringStore {
    service: String,
    user: String,
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            service: SERVICE_NAME.to_string(),
            user: ENTRY_USER.to_string(),
        }
    }

    fn map_err(action: &str, err: keyring::Error) -> MerakiError {
        let hint = "If no OS keyring / Secret Service is available (e.g. headless Linux), switch backends with `meraki config set auth.backend encrypted-file` (or `--auth-store plain-file`).";
        MerakiError::AuthStore(format!("failed to {action}: {err}. {hint}"))
    }

    /// Runs synchronous `keyring` calls on a plain OS thread so `zbus::block_on`
    /// never panics when invoked from inside a Tokio runtime.
    fn run_off_runtime<T: Send + 'static>(
        f: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> Result<T> {
        std::thread::spawn(f).join().map_err(|_| {
            MerakiError::AuthStore("keyring worker thread panicked".to_string())
        })?
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthStore for KeyringStore {
    fn backend_name(&self) -> &'static str {
        "keyring"
    }

    fn location_description(&self) -> String {
        format!("OS keyring ({}:{})", self.service, self.user)
    }

    fn load(&self) -> Result<Option<Session>> {
        let service = self.service.clone();
        let user = self.user.clone();
        Self::run_off_runtime(move || {
            let entry =
                Entry::new(&service, &user).map_err(|e| Self::map_err("open keyring entry", e))?;
            match entry.get_password() {
                Ok(raw) => {
                    let session = serde_json::from_str::<Session>(&raw).map_err(|e| {
                        MerakiError::AuthStore(format!("corrupt session in OS keyring: {e}"))
                    })?;
                    Ok(Some(session))
                }
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(Self::map_err("read session from keyring", e)),
            }
        })
    }

    fn save(&self, session: &Session) -> Result<()> {
        let service = self.service.clone();
        let user = self.user.clone();
        let encoded = serde_json::to_string(session)?;
        Self::run_off_runtime(move || {
            let entry =
                Entry::new(&service, &user).map_err(|e| Self::map_err("open keyring entry", e))?;
            entry
                .set_password(&encoded)
                .map_err(|e| Self::map_err("save session to keyring", e))
        })
    }

    fn clear(&self) -> Result<()> {
        let service = self.service.clone();
        let user = self.user.clone();
        Self::run_off_runtime(move || {
            let entry =
                Entry::new(&service, &user).map_err(|e| Self::map_err("open keyring entry", e))?;
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(Self::map_err("clear session from keyring", e)),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keyring_load_does_not_panic_inside_tokio_runtime() {
        let store = KeyringStore {
            service: "meraki-cli-test-nonexistent".to_string(),
            user: "test-user".to_string(),
        };
        match store.load() {
            Ok(_) | Err(MerakiError::AuthStore(_)) => {}
            Err(other) => panic!("unexpected error variant: {other}"),
        }
    }
}
