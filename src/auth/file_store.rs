use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use argon2::Argon2;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::auth::{AuthStore, Session};
use crate::error::{MerakiError, Result};

pub struct PlainFileStore {
    path: PathBuf,
}

impl PlainFileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl AuthStore for PlainFileStore {
    fn backend_name(&self) -> &'static str {
        "plain-file"
    }

    fn location_description(&self) -> String {
        self.path.display().to_string()
    }

    fn load(&self) -> Result<Option<Session>> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => {
                let session = serde_json::from_str::<Session>(&raw).map_err(|e| {
                    MerakiError::AuthStore(format!(
                        "failed to parse {}: {e}",
                        self.path.display()
                    ))
                })?;
                Ok(Some(session))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(MerakiError::Io(e)),
        }
    }

    fn save(&self, session: &Session) -> Result<()> {
        let json = serde_json::to_string_pretty(session)?;
        write_secret_file(&self.path, json.as_bytes())
    }

    fn clear(&self) -> Result<()> {
        remove_if_exists(&self.path)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct EncryptedPayload {
    version: u8,
    salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

type PassphraseFn = Arc<dyn Fn(&str) -> Result<Zeroizing<String>> + Send + Sync>;

pub struct EncryptedFileStore {
    path: PathBuf,
    cached_passphrase: Mutex<Option<Zeroizing<String>>>,
    prompt_fn: PassphraseFn,
}

impl EncryptedFileStore {
    pub fn new(path: PathBuf) -> Self {
        Self::with_prompt(
            path,
            Arc::new(|prompt| {
                if let Ok(env_pass) = std::env::var("MERAKI_STORE_PASSPHRASE") {
                    if !env_pass.is_empty() {
                        return Ok(Zeroizing::new(env_pass));
                    }
                }
                let pass = rpassword::prompt_password(prompt).map_err(|e| {
                    MerakiError::AuthStore(format!("failed to read passphrase: {e}"))
                })?;
                if pass.is_empty() {
                    return Err(MerakiError::AuthStore(
                        "passphrase cannot be empty (set MERAKI_STORE_PASSPHRASE or enter a passphrase)".to_string(),
                    ));
                }
                Ok(Zeroizing::new(pass))
            }),
        )
    }

    pub fn with_prompt(path: PathBuf, prompt_fn: PassphraseFn) -> Self {
        Self {
            path,
            cached_passphrase: Mutex::new(None),
            prompt_fn,
        }
    }

    fn get_passphrase(&self, prompt: &str) -> Result<Zeroizing<String>> {
        let mut guard = self.cached_passphrase.lock().map_err(|_| {
            MerakiError::AuthStore("encrypted store passphrase lock poisoned".to_string())
        })?;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        let pass = (self.prompt_fn)(prompt)?;
        *guard = Some(pass.clone());
        Ok(pass)
    }
}

impl AuthStore for EncryptedFileStore {
    fn backend_name(&self) -> &'static str {
        "encrypted-file"
    }

    fn location_description(&self) -> String {
        self.path.display().to_string()
    }

    fn load(&self) -> Result<Option<Session>> {
        let raw = match fs::read_to_string(&self.path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(MerakiError::Io(e)),
        };

        let payload: EncryptedPayload = serde_json::from_str(&raw).map_err(|e| {
            MerakiError::AuthStore(format!(
                "corrupt encrypted session file {}: {e}",
                self.path.display()
            ))
        })?;
        if payload.version != 1 {
            return Err(MerakiError::AuthStore(format!(
                "unsupported encrypted session version {}",
                payload.version
            )));
        }

        let salt = B64
            .decode(&payload.salt_b64)
            .map_err(|e| MerakiError::AuthStore(format!("invalid salt base64: {e}")))?;
        let nonce_bytes = B64
            .decode(&payload.nonce_b64)
            .map_err(|e| MerakiError::AuthStore(format!("invalid nonce base64: {e}")))?;
        let ciphertext = B64
            .decode(&payload.ciphertext_b64)
            .map_err(|e| MerakiError::AuthStore(format!("invalid ciphertext base64: {e}")))?;
        if nonce_bytes.len() != 12 {
            return Err(MerakiError::AuthStore(
                "invalid encrypted session nonce length".to_string(),
            ));
        }

        let pass = self.get_passphrase("Unlock Meraki session passphrase: ")?;
        let mut key_bytes = Zeroizing::new([0u8; 32]);
        Argon2::default()
            .hash_password_into(pass.as_bytes(), &salt, key_bytes.as_mut())
            .map_err(|e| MerakiError::AuthStore(format!("key derivation failed: {e}")))?;

        let cipher = ChaCha20Poly1305::new(Key::from_slice(key_bytes.as_ref()));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| {
                if let Ok(mut guard) = self.cached_passphrase.lock() {
                    *guard = None;
                }
                MerakiError::AuthStore(
                    "failed to decrypt session file (wrong passphrase or tampered file)"
                        .to_string(),
                )
            })?;
        let plaintext = Zeroizing::new(plaintext);
        let session = serde_json::from_slice::<Session>(&plaintext).map_err(|e| {
            MerakiError::AuthStore(format!("corrupt decrypted session JSON: {e}"))
        })?;
        Ok(Some(session))
    }

    fn save(&self, session: &Session) -> Result<()> {
        let pass = self.get_passphrase("Set/unlock Meraki session passphrase: ")?;
        let mut salt = [0u8; 16];
        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut salt);
        OsRng.fill_bytes(&mut nonce_bytes);

        let mut key_bytes = Zeroizing::new([0u8; 32]);
        Argon2::default()
            .hash_password_into(pass.as_bytes(), &salt, key_bytes.as_mut())
            .map_err(|e| MerakiError::AuthStore(format!("key derivation failed: {e}")))?;

        let plaintext = Zeroizing::new(serde_json::to_vec(session)?);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(key_bytes.as_ref()));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext.as_ref())
            .map_err(|e| MerakiError::AuthStore(format!("session encryption failed: {e}")))?;

        let payload = EncryptedPayload {
            version: 1,
            salt_b64: B64.encode(salt),
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
        };
        let json = serde_json::to_string_pretty(&payload)?;
        write_secret_file(&self.path, json.as_bytes())
    }

    fn clear(&self) -> Result<()> {
        remove_if_exists(&self.path)
    }
}

fn write_secret_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("tmp");
    let mut file = open_secret_file(&tmp_path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&tmp_path, path)?;
    set_owner_only_perms(path)?;
    Ok(())
}

#[cfg(unix)]
fn open_secret_file(path: &Path) -> Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(MerakiError::Io)
}

#[cfg(not(unix))]
fn open_secret_file(path: &Path) -> Result<fs::File> {
    fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(MerakiError::Io)
}

#[cfg(unix)]
fn set_owner_only_perms(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_owner_only_perms(_path: &Path) -> Result<()> {
    Ok(())
}

fn remove_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(MerakiError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn sample_session() -> Session {
        Session {
            access_token: "acc-123".to_string(),
            refresh_token: "ref-456".to_string(),
            expires_at: Some(1_900_000_000),
            user_id: "user-uuid".to_string(),
            email: "student@meraki.local".to_string(),
        }
    }

    #[test]
    fn plain_file_roundtrip_and_perms() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.json");
        let store = PlainFileStore::new(path.clone());
        assert_eq!(store.load().unwrap(), None);

        let s = sample_session();
        store.save(&s).unwrap();
        assert_eq!(store.load().unwrap(), Some(s));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        store.clear().unwrap();
        assert_eq!(store.load().unwrap(), None);
    }

    #[test]
    fn encrypted_file_roundtrip_and_wrong_passphrase() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.enc");
        let store = EncryptedFileStore::with_prompt(
            path.clone(),
            Arc::new(|_| Ok(Zeroizing::new("correct-horse-battery".to_string()))),
        );
        let s = sample_session();
        store.save(&s).unwrap();

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("acc-123"));
        assert!(!raw.contains("ref-456"));

        let reader_ok = EncryptedFileStore::with_prompt(
            path.clone(),
            Arc::new(|_| Ok(Zeroizing::new("correct-horse-battery".to_string()))),
        );
        assert_eq!(reader_ok.load().unwrap(), Some(s));

        let reader_bad = EncryptedFileStore::with_prompt(
            path.clone(),
            Arc::new(|_| Ok(Zeroizing::new("wrong-passphrase".to_string()))),
        );
        assert!(reader_bad.load().is_err());

        reader_ok.clear().unwrap();
        assert_eq!(reader_ok.load().unwrap(), None);
    }
}
