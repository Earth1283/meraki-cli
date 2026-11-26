use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{MerakiError, Result};

pub const DEFAULT_SUPABASE_URL: &str = "https://qjzryyxpbofeesmtdpvi.supabase.co";
pub const DEFAULT_SUPABASE_ANON_KEY: &str = "sb_publishable_A46q6yNO7bKHJO4WqrqCkQ_4K8nO2TY";
pub const DEFAULT_APP_URL: &str = "https://meraki-education.app";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum AuthBackend {
    #[default]
    Keyring,
    EncryptedFile,
    PlainFile,
    Env,
}

impl AuthBackend {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Keyring => "keyring",
            Self::EncryptedFile => "encrypted-file",
            Self::PlainFile => "plain-file",
            Self::Env => "env",
        }
    }
}

impl std::fmt::Display for AuthBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AuthBackend {
    type Err = MerakiError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "keyring" | "os" | "os-keyring" => Ok(Self::Keyring),
            "encrypted-file" | "encrypted" | "enc" => Ok(Self::EncryptedFile),
            "plain-file" | "plain" | "file" => Ok(Self::PlainFile),
            "env" => Ok(Self::Env),
            other => Err(MerakiError::Config(format!(
                "unknown auth backend '{other}' (expected: keyring, encrypted-file, plain-file, env)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GradingScale {
    #[default]
    Standard,
    Legacy,
}

impl GradingScale {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Legacy => "legacy",
        }
    }
}

impl FromStr for GradingScale {
    type Err = MerakiError;

    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "standard" => Ok(Self::Standard),
            "legacy" => Ok(Self::Legacy),
            other => Err(MerakiError::Config(format!(
                "unknown grading scale '{other}' (expected: standard, legacy)"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    pub backend: AuthBackend,
    pub encrypted_file_path: Option<PathBuf>,
    pub plain_file_path: Option<PathBuf>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            backend: AuthBackend::Keyring,
            encrypted_file_path: None,
            plain_file_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EndpointsConfig {
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub app_url: String,
}

impl Default for EndpointsConfig {
    fn default() -> Self {
        Self {
            supabase_url: DEFAULT_SUPABASE_URL.to_string(),
            supabase_anon_key: DEFAULT_SUPABASE_ANON_KEY.to_string(),
            app_url: DEFAULT_APP_URL.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub grading_scale: GradingScale,
    pub theme: String,
    pub default_tab: String,
    pub auto_refresh_secs: u64,
    pub time_format: String,
    pub mouse: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            grading_scale: GradingScale::Standard,
            theme: "default".to_string(),
            default_tab: "overview".to_string(),
            auto_refresh_secs: 0,
            time_format: "12h".to_string(),
            mouse: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub auth: AuthConfig,
    pub endpoints: EndpointsConfig,
    pub ui: UiConfig,
}

impl AppConfig {
    pub fn default_config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("meraki-cli")
    }

    pub fn default_config_path() -> PathBuf {
        if let Ok(path) = std::env::var("MERAKI_CONFIG") {
            if !path.trim().is_empty() {
                return PathBuf::from(path);
            }
        }
        Self::default_config_dir().join("config.toml")
    }

    pub fn default_data_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("meraki-cli")
    }

    pub fn default_cache_dir() -> PathBuf {
        dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("meraki-cli")
    }

    pub fn load(path: Option<&Path>) -> Result<Self> {
        let resolved = path
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_config_path);
        match std::fs::read_to_string(&resolved) {
            Ok(raw) => toml::from_str::<Self>(&raw).map_err(|e| {
                MerakiError::Config(format!("failed to parse {}: {e}", resolved.display()))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(MerakiError::Io(e)),
        }
    }

    pub fn save(&self, path: Option<&Path>) -> Result<PathBuf> {
        let resolved = path
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_config_path);
        if let Some(parent) = resolved.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let encoded = toml::to_string_pretty(self)
            .map_err(|e| MerakiError::Config(format!("failed to serialize config: {e}")))?;
        std::fs::write(&resolved, encoded)?;
        Ok(resolved)
    }

    pub fn effective_auth_backend(&self, cli_override: Option<AuthBackend>) -> Result<AuthBackend> {
        if let Some(b) = cli_override {
            return Ok(b);
        }
        if let Ok(env_val) = std::env::var("MERAKI_AUTH_STORE") {
            if !env_val.trim().is_empty() {
                return AuthBackend::from_str(&env_val);
            }
        }
        Ok(self.auth.backend)
    }

    pub fn resolved_plain_session_path(&self, config_path: Option<&Path>) -> PathBuf {
        if let Some(p) = &self.auth.plain_file_path {
            return p.clone();
        }
        let dir = config_path
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_config_dir);
        dir.join("session.json")
    }

    pub fn resolved_encrypted_session_path(&self, config_path: Option<&Path>) -> PathBuf {
        if let Some(p) = &self.auth.encrypted_file_path {
            return p.clone();
        }
        let dir = config_path
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .unwrap_or_else(Self::default_config_dir);
        dir.join("session.enc")
    }

    pub fn get_key(&self, key: &str) -> Result<String> {
        match key {
            "auth.backend" => Ok(self.auth.backend.to_string()),
            "auth.encrypted_file_path" => Ok(self
                .auth
                .encrypted_file_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()),
            "auth.plain_file_path" => Ok(self
                .auth
                .plain_file_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()),
            "endpoints.supabase_url" => Ok(self.endpoints.supabase_url.clone()),
            "endpoints.supabase_anon_key" => Ok(self.endpoints.supabase_anon_key.clone()),
            "endpoints.app_url" => Ok(self.endpoints.app_url.clone()),
            "ui.grading_scale" => Ok(self.ui.grading_scale.as_str().to_string()),
            "ui.theme" => Ok(self.ui.theme.clone()),
            "ui.default_tab" => Ok(self.ui.default_tab.clone()),
            "ui.auto_refresh_secs" => Ok(self.ui.auto_refresh_secs.to_string()),
            "ui.time_format" => Ok(self.ui.time_format.clone()),
            "ui.mouse" => Ok(self.ui.mouse.to_string()),
            _ => Err(MerakiError::Config(format!("unknown config key '{key}'"))),
        }
    }

    pub fn set_key(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "auth.backend" => self.auth.backend = AuthBackend::from_str(value)?,
            "auth.encrypted_file_path" => {
                self.auth.encrypted_file_path = if value.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(value))
                };
            }
            "auth.plain_file_path" => {
                self.auth.plain_file_path = if value.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(value))
                };
            }
            "endpoints.supabase_url" => {
                self.endpoints.supabase_url = value.trim_end_matches('/').to_string();
            }
            "endpoints.supabase_anon_key" => {
                self.endpoints.supabase_anon_key = value.trim().to_string();
            }
            "endpoints.app_url" => {
                self.endpoints.app_url = value.trim_end_matches('/').to_string();
            }
            "ui.grading_scale" => self.ui.grading_scale = GradingScale::from_str(value)?,
            "ui.theme" => self.ui.theme = value.trim().to_string(),
            "ui.default_tab" => self.ui.default_tab = value.trim().to_string(),
            "ui.auto_refresh_secs" => {
                self.ui.auto_refresh_secs = value.trim().parse().map_err(|_| {
                    MerakiError::Config(format!("invalid integer for ui.auto_refresh_secs: {value}"))
                })?;
            }
            "ui.time_format" => {
                let v = value.trim();
                if v != "12h" && v != "24h" {
                    return Err(MerakiError::Config(
                        "ui.time_format must be '12h' or '24h'".to_string(),
                    ));
                }
                self.ui.time_format = v.to_string();
            }
            "ui.mouse" => {
                self.ui.mouse = value.trim().parse().map_err(|_| {
                    MerakiError::Config(format!("invalid boolean for ui.mouse: {value}"))
                })?;
            }
            _ => return Err(MerakiError::Config(format!("unknown config key '{key}'"))),
        }
        Ok(())
    }
}
