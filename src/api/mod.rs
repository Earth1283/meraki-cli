pub mod mfa;
pub mod serverfn;
pub mod types;

use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use chrono::Utc;
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::api::serverfn::{decode_server_fn_response, encode_server_fn_body};
use crate::api::types::*;
use crate::auth::{AuthStore, Session};
use crate::config::AppConfig;
use crate::domain::submission::{
    can_turn_in, submission_storage_path, turn_in_problem, turn_in_write, TurnInOp,
};
use crate::error::{MerakiError, Result};

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
pub const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(1500)];
pub const DEFAULT_PAGE_SIZE: usize = 100;
pub const DEGRADED_PAGE_LIMIT: usize = 20;

const FN_ASSESSMENT_WITH_QUESTIONS: &str =
    "7cb06537c536f77255905af66a89d7c4dfa691e83a9096078709110c3a571da9";
const FN_SUBMIT_ASSESSMENT: &str =
    "7d62ba3d6bcbca16b644ea201e5915ef5652106aac524f5331494e48dd9657cf";
const FN_NOTIFY_MESSAGE: &str =
    "b6d92294f634873df182796b77a7b3ee247ce7573b4b9c02e05d0ef5f5b82216";
const FN_ACTIVITY_FEED: &str =
    "5be8a2da4b23158c74ac7dace718c1a9991a24c1596ce3152d5fc329da82d0f1";
const FN_CHECKINS_LIST: &str =
    "79f987dd61a5621d2c55dae2a3eb8e075bcacc69e7b5a4806fd8f320bae6880f";
const FN_MFA_STATUS: &str =
    "918c33ea84c5f1d4ec6755282dc64048ccf6a1c13604c65b1ce28553bc8d33ca";

pub fn normalize_email(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.contains('@') {
        trimmed.to_string()
    } else {
        format!("{trimmed}@meraki.local")
    }
}

pub fn parse_content_range_total(header: Option<&str>) -> Option<u64> {
    let h = header?;
    let (_, after_slash) = h.rsplit_once('/')?;
    after_slash.trim().parse::<u64>().ok()
}

fn is_transient_status(status: u16) -> bool {
    matches!(status, 408 | 502 | 503 | 504)
}

fn expiry_of(v: &Value) -> Option<i64> {
    if let Some(exp) = v.get("expires_at").and_then(|x| x.as_i64()) {
        return Some(exp);
    }
    v.get("expires_in")
        .and_then(|x| x.as_i64())
        .map(|secs| Utc::now().timestamp() + secs)
}

#[derive(Clone)]
pub struct MerakiClient {
    pub(crate) http: reqwest::Client,
    pub(crate) supabase_url: String,
    pub(crate) supabase_anon_key: String,
    pub(crate) app_url: String,
    store: Arc<dyn AuthStore>,
    session: Arc<RwLock<Option<Session>>>,
    refresh_lock: Arc<Mutex<()>>,
}

impl MerakiClient {
    pub fn new(config: &AppConfig, store: Arc<dyn AuthStore>) -> Result<Self> {
        let initial_session = store.load()?;
        let http = reqwest::Client::builder().timeout(REQUEST_TIMEOUT).build()?;
        Ok(Self {
            http,
            supabase_url: config.endpoints.supabase_url.trim_end_matches('/').to_string(),
            supabase_anon_key: config.endpoints.supabase_anon_key.clone(),
            app_url: config.endpoints.app_url.trim_end_matches('/').to_string(),
            store,
            session: Arc::new(RwLock::new(initial_session)),
            refresh_lock: Arc::new(Mutex::new(())),
        })
    }

    /// Construct a client without loading from disk first (e.g., if caller wants to handle keyring errors explicitly).
    pub fn with_initial_session(
        config: &AppConfig,
        store: Arc<dyn AuthStore>,
        initial_session: Option<Session>,
    ) -> Result<Self> {
        let http = reqwest::Client::builder().timeout(REQUEST_TIMEOUT).build()?;
        Ok(Self {
            http,
            supabase_url: config.endpoints.supabase_url.trim_end_matches('/').to_string(),
            supabase_anon_key: config.endpoints.supabase_anon_key.clone(),
            app_url: config.endpoints.app_url.trim_end_matches('/').to_string(),
            store,
            session: Arc::new(RwLock::new(initial_session)),
            refresh_lock: Arc::new(Mutex::new(())),
        })
    }

    pub fn store(&self) -> &dyn AuthStore {
        self.store.as_ref()
    }

    pub fn get_session(&self) -> Option<Session> {
        self.session.read().ok().and_then(|g| g.clone())
    }

    pub fn is_logged_in(&self) -> bool {
        self.get_session().is_some()
    }

    pub fn reload_session_from_store(&self) -> Result<Option<Session>> {
        let loaded = self.store.load()?;
        if let Ok(mut guard) = self.session.write() {
            *guard = loaded.clone();
        }
        Ok(loaded)
    }

    fn persist_session(&self, session: Option<Session>) -> Result<()> {
        match &session {
            Some(s) => self.store.save(s)?,
            None => self.store.clear()?,
        }
        if let Ok(mut guard) = self.session.write() {
            *guard = session;
        }
        Ok(())
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        invisible: bool,
    ) -> Result<LoginOutcome> {
        let normalized_email = normalize_email(email);
        let url = format!("{}/auth/v1/token?grant_type=password", self.supabase_url);
        let resp = self
            .http
            .post(&url)
            .header("apikey", &self.supabase_anon_key)
            .json(&json!({
                "email": normalized_email,
                "password": password,
                "gotrue_meta_security": {},
            }))
            .send()
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "login".to_string(),
                body,
            });
        }

        let v: Value = resp.json().await?;
        let access_token = v["access_token"]
            .as_str()
            .ok_or_else(|| MerakiError::AuthStore("no access_token in login response".to_string()))?
            .to_string();
        let refresh_token = v["refresh_token"]
            .as_str()
            .ok_or_else(|| MerakiError::AuthStore("no refresh_token in login response".to_string()))?
            .to_string();

        let totp_factor = v["user"]["factors"].as_array().and_then(|factors| {
            factors
                .iter()
                .find(|f| f["factor_type"] == "totp" && f["status"] == "verified")
        });

        if let Some(factor) = totp_factor {
            let factor_id = factor["id"].as_str().unwrap_or_default().to_string();
            return Ok(LoginOutcome::MfaRequired(PendingMfa {
                factor_id,
                access_token,
                refresh_token,
                expires_at: expiry_of(&v),
                user_id: v["user"]["id"].as_str().unwrap_or_default().to_string(),
                email: normalized_email,
                invisible,
            }));
        }

        let session = self.start_session(&v, &normalized_email, invisible).await?;
        Ok(LoginOutcome::SignedIn(session))
    }

    pub(crate) async fn start_session(
        &self,
        token_resp: &Value,
        email: &str,
        invisible: bool,
    ) -> Result<Session> {
        let session = Session {
            access_token: token_resp["access_token"]
                .as_str()
                .ok_or_else(|| MerakiError::AuthStore("missing access_token".to_string()))?
                .to_string(),
            refresh_token: token_resp["refresh_token"]
                .as_str()
                .ok_or_else(|| MerakiError::AuthStore("missing refresh_token".to_string()))?
                .to_string(),
            expires_at: expiry_of(token_resp),
            user_id: token_resp["user"]["id"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            email: email.to_string(),
        };
        self.persist_session(Some(session.clone()))?;

        // Best-effort login_events audit row (same as official site), skipped in invisible mode.
        if !session.user_id.is_empty() && !invisible {
            let _ = self
                .insert_row("login_events", json!({ "user_id": session.user_id }), false)
                .await;
        }
        Ok(session)
    }

    pub(crate) fn update_tokens_from_response(&self, v: &Value) -> Result<Session> {
        let mut current = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        current.access_token = v["access_token"]
            .as_str()
            .ok_or_else(|| MerakiError::AuthStore("missing access_token in refresh".to_string()))?
            .to_string();
        current.refresh_token = v["refresh_token"]
            .as_str()
            .ok_or_else(|| MerakiError::AuthStore("missing refresh_token in refresh".to_string()))?
            .to_string();
        current.expires_at = expiry_of(v);
        self.persist_session(Some(current.clone()))?;
        Ok(current)
    }

    pub async fn sign_out(&self, local_only: bool) -> Result<()> {
        let token = self.get_session().map(|s| s.access_token);
        if !local_only {
            if let Some(tok) = token {
                let url = format!("{}/auth/v1/logout?scope=global", self.supabase_url);
                let _ = self
                    .http
                    .post(&url)
                    .header("apikey", &self.supabase_anon_key)
                    .header("Authorization", format!("Bearer {tok}"))
                    .send()
                    .await;
            }
        }
        self.persist_session(None)?;
        Ok(())
    }

    pub fn local_logout(&self) -> Result<()> {
        self.persist_session(None)
    }

    async fn ensure_fresh_token(&self, stale_token: &str) -> Result<String> {
        {
            let cur = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
            if cur.access_token != stale_token {
                return Ok(cur.access_token);
            }
        }

        let _guard = self.refresh_lock.lock().await;
        let cur = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        if cur.access_token != stale_token {
            return Ok(cur.access_token);
        }

        // Check if another process updated the store while we waited.
        if let Ok(Some(stored)) = self.store.load() {
            if stored.refresh_token != cur.refresh_token && stored.access_token != stale_token {
                if let Ok(mut w) = self.session.write() {
                    *w = Some(stored.clone());
                }
                return Ok(stored.access_token);
            }
        }

        let url = format!("{}/auth/v1/token?grant_type=refresh_token", self.supabase_url);
        let resp = self
            .http
            .post(&url)
            .header("apikey", &self.supabase_anon_key)
            .json(&json!({ "refresh_token": cur.refresh_token }))
            .send()
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            if status == 429 || status >= 500 {
                return Err(MerakiError::Transient {
                    status,
                    message: format!("token refresh unavailable ({status}): {body}"),
                });
            }
            return Err(MerakiError::AuthExpired(format!(
                "token refresh failed ({status}): {body}"
            )));
        }

        let token_json: Value = resp.json().await?;
        let updated = self.update_tokens_from_response(&token_json)?;
        Ok(updated.access_token)
    }

    pub async fn refresh_session(&self) -> Result<Session> {
        let cur = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        self.ensure_fresh_token(&cur.access_token).await?;
        self.get_session().ok_or(MerakiError::NotLoggedIn)
    }

    pub async fn refresh_session_if_due(&self, margin_secs: i64) -> Result<bool> {
        let Some(cur) = self.get_session() else {
            return Ok(false);
        };
        let Some(exp) = cur.expires_at else {
            return Ok(false);
        };
        if exp - Utc::now().timestamp() > margin_secs {
            return Ok(false);
        }
        self.ensure_fresh_token(&cur.access_token).await?;
        Ok(true)
    }

    pub(crate) async fn authed_supabase_request<F>(
        &self,
        method: Method,
        path: &str,
        configure: F,
    ) -> Result<Response>
    where
        F: Fn(RequestBuilder) -> RequestBuilder,
    {
        let token = self
            .get_session()
            .ok_or(MerakiError::NotLoggedIn)?
            .access_token;
        let url = format!("{}{}", self.supabase_url, path);

        let build = |tok: &str| {
            let req = self
                .http
                .request(method.clone(), &url)
                .header("apikey", &self.supabase_anon_key)
                .header("Authorization", format!("Bearer {tok}"));
            configure(req)
        };

        let resp = build(&token).send().await?;
        if resp.status().as_u16() == 401 {
            let fresh = self.ensure_fresh_token(&token).await?;
            return Ok(build(&fresh).send().await?);
        }
        Ok(resp)
    }

    async fn authed_app_request<F>(
        &self,
        method: Method,
        path: &str,
        override_token: Option<&str>,
        configure: F,
    ) -> Result<Response>
    where
        F: Fn(RequestBuilder) -> RequestBuilder,
    {
        let url = format!("{}{}", self.app_url, path);
        if let Some(tok) = override_token {
            let req = self
                .http
                .request(method, &url)
                .header("Authorization", format!("Bearer {tok}"));
            return Ok(configure(req).send().await?);
        }

        let token = self
            .get_session()
            .ok_or(MerakiError::NotLoggedIn)?
            .access_token;
        let build = |tok: &str| {
            let req = self
                .http
                .request(method.clone(), &url)
                .header("Authorization", format!("Bearer {tok}"));
            configure(req)
        };
        let resp = build(&token).send().await?;
        if resp.status().as_u16() == 401 {
            let fresh = self.ensure_fresh_token(&token).await?;
            return Ok(build(&fresh).send().await?);
        }
        Ok(resp)
    }

    async fn with_retry<T, F, Fut>(&self, mut op: F) -> Result<T>
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let mut attempt = 0usize;
        loop {
            match op().await {
                Ok(v) => return Ok(v),
                Err(err) => {
                    if attempt >= RETRY_DELAYS.len() || !err.is_transient() {
                        return Err(err);
                    }
                    tokio::time::sleep(RETRY_DELAYS[attempt]).await;
                    attempt += 1;
                }
            }
        }
    }

    async fn check_table_response(&self, table: &str, resp: Response) -> Result<Response> {
        if resp.status().is_success() {
            return Ok(resp);
        }
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if status == 500 && body.contains("57014") {
            return Err(MerakiError::StatementTimeout(format!(
                "GET {table} failed (500): {body}"
            )));
        }
        if is_transient_status(status) {
            return Err(MerakiError::Transient {
                status,
                message: format!("GET {table} failed ({status}): {body}"),
            });
        }
        Err(MerakiError::Http {
            status,
            context: format!("GET {table}"),
            body,
        })
    }

    pub async fn get_table<T: DeserializeOwned>(&self, table: &str, query: &str) -> Result<Vec<T>> {
        self.with_retry(|| async {
            let path = if query.is_empty() {
                format!("/rest/v1/{table}")
            } else {
                format!("/rest/v1/{table}?{query}")
            };
            let resp = self.authed_supabase_request(Method::GET, &path, |r| r).await?;
            let resp = self.check_table_response(table, resp).await?;
            Ok(resp.json::<Vec<T>>().await?)
        })
        .await
    }

    pub async fn get_table_page<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<PageResult<T>> {
        let ladder = [
            (true, limit),
            (false, limit),
            (false, limit.min(DEGRADED_PAGE_LIMIT)),
        ];
        for (idx, &(with_count, step_limit)) in ladder.iter().enumerate() {
            let res = self
                .with_retry(|| async {
                    let path = format!(
                        "/rest/v1/{table}?{query}&limit={step_limit}&offset={offset}"
                    );
                    let resp = self
                        .authed_supabase_request(Method::GET, &path, |r| {
                            if with_count {
                                r.header("Prefer", "count=exact")
                            } else {
                                r
                            }
                        })
                        .await?;
                    let resp = self.check_table_response(table, resp).await?;
                    let total = parse_content_range_total(
                        resp.headers()
                            .get("content-range")
                            .and_then(|v| v.to_str().ok()),
                    );
                    let rows = resp.json::<Vec<T>>().await?;
                    Ok(PageResult {
                        rows,
                        total,
                        requested: step_limit,
                    })
                })
                .await;

            match res {
                Ok(page) => return Ok(page),
                Err(MerakiError::StatementTimeout(_)) if idx + 1 < ladder.len() => continue,
                Err(err) => return Err(err),
            }
        }
        unreachable!()
    }

    pub async fn call_rpc<T: DeserializeOwned>(&self, name: &str, body: Value) -> Result<T> {
        self.with_retry(|| async {
            let resp = self
                .authed_supabase_request(Method::POST, &format!("/rest/v1/rpc/{name}"), |r| {
                    r.json(&body)
                })
                .await?;
            let status = resp.status().as_u16();
            if !resp.status().is_success() {
                let text = resp.text().await.unwrap_or_default();
                if is_transient_status(status) {
                    return Err(MerakiError::Transient {
                        status,
                        message: format!("POST rpc/{name} failed ({status}): {text}"),
                    });
                }
                return Err(MerakiError::Http {
                    status,
                    context: format!("POST rpc/{name}"),
                    body: text,
                });
            }
            Ok(resp.json::<T>().await?)
        })
        .await
    }

    pub async fn insert_row(
        &self,
        table: &str,
        body: Value,
        return_id: bool,
    ) -> Result<Option<String>> {
        let path = if return_id {
            format!("/rest/v1/{table}?select=id")
        } else {
            format!("/rest/v1/{table}")
        };
        let resp = self
            .authed_supabase_request(Method::POST, &path, |r| {
                let r = if return_id {
                    r.header("Prefer", "return=representation")
                        .header("Accept", "application/vnd.pgrst.object+json")
                } else {
                    r.header("Prefer", "return=minimal")
                };
                r.json(&body)
            })
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("POST {table}"),
                body: text,
            });
        }
        if return_id {
            let v: Value = resp.json().await?;
            return Ok(v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string()));
        }
        Ok(None)
    }

    pub async fn update_row(&self, table: &str, id: &str, body: Value) -> Result<()> {
        let encoded_id = urlencoding::encode(id);
        let path = format!("/rest/v1/{table}?id=eq.{encoded_id}&select=id");
        let resp = self
            .authed_supabase_request(Method::PATCH, &path, |r| {
                r.header("Prefer", "return=representation").json(&body)
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("PATCH {table}"),
                body: text,
            });
        }
        let rows: Vec<Value> = resp.json().await?;
        if rows.is_empty() {
            return Err(MerakiError::Http {
                status: 403,
                context: format!("PATCH {table}"),
                body: format!("PATCH {table} changed nothing (row missing or filtered by RLS)"),
            });
        }
        Ok(())
    }

    pub async fn update_draft_submission(
        &self,
        id: &str,
        student_id: &str,
        body: Value,
    ) -> Result<()> {
        let path = format!(
            "/rest/v1/assignment_submissions?id=eq.{}&student_id=eq.{}&status=eq.draft&select=id",
            urlencoding::encode(id),
            urlencoding::encode(student_id)
        );
        let resp = self
            .authed_supabase_request(Method::PATCH, &path, |r| {
                r.header("Prefer", "return=representation").json(&body)
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "Draft sync".to_string(),
                body: text,
            });
        }
        let rows: Vec<Value> = resp.json().await?;
        if rows.is_empty() {
            return Err(MerakiError::Validation(
                "This assignment is no longer a draft. Your local copy is still saved."
                    .to_string(),
            ));
        }
        Ok(())
    }

    pub async fn delete_row(&self, table: &str, id: &str) -> Result<()> {
        let path = format!(
            "/rest/v1/{table}?id=eq.{}&select=id",
            urlencoding::encode(id)
        );
        let resp = self
            .authed_supabase_request(Method::DELETE, &path, |r| {
                r.header("Prefer", "return=representation")
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("DELETE {table}"),
                body: text,
            });
        }
        let rows: Vec<Value> = resp.json().await?;
        if rows.is_empty() {
            return Err(MerakiError::Http {
                status: 403,
                context: format!("DELETE {table}"),
                body: format!("DELETE {table} removed nothing (not allowed or already gone)"),
            });
        }
        Ok(())
    }

    pub async fn upload_file(
        &self,
        storage_path: &str,
        bytes: Vec<u8>,
        file_name: &str,
        mime_type: Option<&str>,
    ) -> Result<()> {
        let bucket = "school-files";
        let path = format!("/storage/v1/object/{bucket}/{storage_path}");
        let mime = mime_type
            .map(|s| s.to_string())
            .unwrap_or_else(|| {
                mime_guess::from_path(file_name)
                    .first_or_octet_stream()
                    .essence_str()
                    .to_string()
            });

        let resp = self
            .authed_supabase_request(Method::POST, &path, |r| {
                let part = reqwest::multipart::Part::bytes(bytes.clone())
                    .file_name(file_name.to_string())
                    .mime_str(&mime)
                    .unwrap_or_else(|_| reqwest::multipart::Part::bytes(bytes.clone()));
                let form = reqwest::multipart::Form::new()
                    .text("cacheControl", "3600")
                    .part("", part);
                r.header("x-upsert", "false").multipart(form)
            })
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "storage upload".to_string(),
                body: text,
            });
        }
        Ok(())
    }

    pub async fn get_signed_file_url(
        &self,
        storage_path: &str,
        bucket: &str,
        expires_in: u64,
    ) -> Result<String> {
        let path = format!("/storage/v1/object/sign/{bucket}/{storage_path}");
        let resp = self
            .authed_supabase_request(Method::POST, &path, |r| {
                r.json(&json!({ "expiresIn": expires_in }))
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "sign file".to_string(),
                body: text,
            });
        }
        let v: Value = resp.json().await?;
        let signed = v["signedURL"]
            .as_str()
            .ok_or_else(|| MerakiError::Seroval("no signedURL in storage response".to_string()))?;
        Ok(format!("{}/storage/v1{}", self.supabase_url, signed))
    }

    pub async fn download_file(&self, storage_path: &str, dest: &Path) -> Result<u64> {
        let url = self
            .get_signed_file_url(storage_path, "school-files", 3600)
            .await?;
        let resp = self.http.get(&url).send().await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "download file".to_string(),
                body,
            });
        }
        let bytes = resp.bytes().await?;
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await?;
            }
        }
        tokio::fs::write(dest, &bytes).await?;
        Ok(bytes.len() as u64)
    }

    pub async fn call_server_fn_post(
        &self,
        id: &str,
        data: Option<Value>,
    ) -> Result<Option<Value>> {
        let path = format!("/_serverFn/{id}");
        let encoded_body = match data {
            Some(ref d) => Some(encode_server_fn_body(d)?),
            None => None,
        };
        let resp = self
            .authed_app_request(Method::POST, &path, None, |r| {
                let r = r
                    .header("Accept", "application/json")
                    .header("x-tsr-serverfn", "true");
                match &encoded_body {
                    Some(b) => r.json(b),
                    None => r,
                }
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("serverFn/{id}"),
                body: text.chars().take(200).collect(),
            });
        }
        let body: Value = resp.json().await?;
        let (result, error) = decode_server_fn_response(&body)?;
        if let Some(err) = error {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| err.to_string());
            return Err(MerakiError::Seroval(msg));
        }
        Ok(result)
    }

    pub async fn call_server_fn_get(
        &self,
        id: &str,
        data: Option<Value>,
    ) -> Result<Option<Value>> {
        let path = match data {
            Some(ref d) => {
                let encoded = encode_server_fn_body(d)?;
                let json_str = serde_json::to_string(&encoded)?;
                format!("/_serverFn/{id}?payload={}", urlencoding::encode(&json_str))
            }
            None => format!("/_serverFn/{id}"),
        };
        let resp = self
            .authed_app_request(Method::GET, &path, None, |r| {
                r.header("Accept", "application/json")
                    .header("x-tsr-serverfn", "true")
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("serverFn/{id}"),
                body: text.chars().take(200).collect(),
            });
        }
        let body: Value = resp.json().await?;
        let (result, error) = decode_server_fn_response(&body)?;
        if let Some(err) = error {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| err.to_string());
            return Err(MerakiError::Seroval(msg));
        }
        Ok(result)
    }

    pub async fn get_message_contacts(&self) -> Result<Vec<MessageContact>> {
        let val: Value = self.call_rpc("message_contacts", json!({})).await?;
        if val.is_null() {
            return Ok(Vec::new());
        }
        Ok(serde_json::from_value(val)?)
    }

    pub async fn get_message_participant_names(&self) -> Result<Vec<MessageParticipantName>> {
        let val: Value = self
            .call_rpc("message_participant_names", json!({}))
            .await?;
        if val.is_null() {
            return Ok(Vec::new());
        }
        Ok(serde_json::from_value(val)?)
    }

    pub async fn get_activity_feed(&self) -> Result<Vec<ActivityItem>> {
        let result = self
            .call_server_fn_get(FN_ACTIVITY_FEED, Some(json!({ "previewStudentId": null })))
            .await?;
        match result {
            Some(v) if v.is_array() => Ok(serde_json::from_value(v)?),
            _ => Ok(Vec::new()),
        }
    }

    /// Fallback check-ins loader observed in the November HARs when `/rest/v1/checkins` returns 403.
    pub async fn get_checkins_via_server_fn(&self) -> Result<Vec<Checkin>> {
        let result = self
            .call_server_fn_get(FN_CHECKINS_LIST, Some(json!({ "teacherMode": false })))
            .await?;
        let Some(Value::Array(items)) = result else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let mood = item.get("mood").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let note = item
                .get("note")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let date = item
                .get("date")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let created_at = item
                .get("createdAt")
                .or_else(|| item.get("created_at"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            out.push(Checkin {
                id,
                mood,
                note,
                date,
                created_at,
            });
        }
        Ok(out)
    }

    /// Queries the Meraki app's MFA session status `(has, verified)` endpoint.
    pub async fn get_mfa_session_status(&self) -> Result<(bool, bool)> {
        let result = self.call_server_fn_post(FN_MFA_STATUS, None).await?;
        let has = result
            .as_ref()
            .and_then(|v| v.get("has"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let verified = result
            .as_ref()
            .and_then(|v| v.get("verified"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok((has, verified))
    }

    /// Lightweight unread message count via PostgREST `HEAD` + `Prefer: count=exact`.
    pub async fn get_unread_message_count(&self) -> Result<Option<u64>> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        let path = format!(
            "/rest/v1/messages?select=id&recipient_id=eq.{}&read=eq.false",
            urlencoding::encode(&session.user_id)
        );
        let resp = self
            .authed_supabase_request(Method::HEAD, &path, |r| r.header("Prefer", "count=exact"))
            .await?;
        let resp = self.check_table_response("messages", resp).await?;
        Ok(parse_content_range_total(
            resp.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
        ))
    }

    pub async fn get_login_history(&self, user_id: &str, limit: usize) -> Result<Vec<LoginEvent>> {
        let query = format!(
            "select=id,signed_in_at&user_id=eq.{}&order=signed_in_at.desc&limit={limit}",
            urlencoding::encode(user_id)
        );
        self.get_table("login_events", &query).await
    }

    pub async fn get_assessment_questions(&self, assessment_id: &str) -> Result<Vec<QuizQuestion>> {
        let result = self
            .call_server_fn_post(
                FN_ASSESSMENT_WITH_QUESTIONS,
                Some(json!({ "assessmentId": assessment_id })),
            )
            .await?;
        let questions = result
            .and_then(|v| v.get("questions").cloned())
            .filter(|v| v.is_array())
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        Ok(questions)
    }

    pub async fn get_assessment_answers(
        &self,
        submission_id: &str,
    ) -> Result<Vec<AssessmentAnswer>> {
        let query = format!(
            "select=id,question_id,response,is_correct,points_awarded,feedback,created_at&submission_id=eq.{}&order=created_at.asc",
            urlencoding::encode(submission_id)
        );
        self.get_table("assessment_answers", &query).await
    }

    pub async fn submit_assessment_answers(
        &self,
        assessment_id: &str,
        answers: &[(String, usize)],
    ) -> Result<QuizSubmissionResult> {
        let formatted: Vec<Value> = answers
            .iter()
            .map(|(qid, choice)| {
                json!({
                    "questionId": qid,
                    "response": { "choice": choice }
                })
            })
            .collect();
        let result = self
            .call_server_fn_post(
                FN_SUBMIT_ASSESSMENT,
                Some(json!({
                    "assessmentId": assessment_id,
                    "answers": formatted,
                })),
            )
            .await?;
        match result {
            Some(v) => Ok(serde_json::from_value(v)?),
            None => Ok(QuizSubmissionResult::default()),
        }
    }

    pub async fn get_submission_annotations(
        &self,
        submission_id: &str,
    ) -> Result<Vec<SubmissionAnnotation>> {
        let query = format!(
            "select=id,mark_code,mark_symbol,mark_label,excerpt,start_offset,end_offset,comment,created_at&submission_id=eq.{}&order=start_offset.asc.nullslast",
            urlencoding::encode(submission_id)
        );
        self.get_table("submission_annotations", &query).await
    }

    pub async fn get_rubric_scoring(
        &self,
        rubric_id: &str,
        assignment_id: &str,
    ) -> Result<(Option<Rubric>, Option<RubricScore>)> {
        let r_query = format!(
            "select=id,title,description,criteria,total_points&id=eq.{}",
            urlencoding::encode(rubric_id)
        );
        let s_query = format!(
            "select=selections,comment,points_earned&assignment_id=eq.{}&limit=1",
            urlencoding::encode(assignment_id)
        );
        let (rubrics, scores): (Vec<Rubric>, Vec<RubricScore>) = tokio::try_join!(
            self.get_table("rubrics", &r_query),
            self.get_table("rubric_scores", &s_query),
        )?;
        Ok((rubrics.into_iter().next(), scores.into_iter().next()))
    }

    pub async fn notify_message_recipient(&self, message_id: &str) -> Result<bool> {
        let result = self
            .call_server_fn_post(FN_NOTIFY_MESSAGE, Some(json!({ "message_id": message_id })))
            .await?;
        Ok(result
            .as_ref()
            .and_then(|v| v.get("sent"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false))
    }

    pub async fn resolve_own_student(&self) -> Result<Option<StudentRecord>> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        if session.user_id.is_empty() {
            return Ok(None);
        }
        let rows: Vec<StudentRecord> = self
            .get_table(
                "students",
                &format!(
                    "select=id,first_name,last_name,grade_level&user_id=eq.{}",
                    urlencoding::encode(&session.user_id)
                ),
            )
            .await?;
        Ok(rows.into_iter().next())
    }

    /// Loads the full student dataset using the same step groups, student_id scoping,
    /// and 57014 statement-timeout fallback ladder as `meraki-web`.
    pub async fn fetch_full_dataset(&self) -> Result<FullDataset> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        let mut ds = FullDataset {
            own_user_id: session.user_id.clone(),
            ..Default::default()
        };

        match self.resolve_own_student().await {
            Ok(Some(st)) => {
                ds.own_student_name = st.full_name();
                ds.own_student_id = Some(st.id);
            }
            Ok(None) => {}
            Err(e) => {
                if e.is_auth_expired() {
                    return Err(e);
                }
                ds.warnings.push(format!("student record: {e}"));
            }
        }

        let sid_filter = ds
            .own_student_id
            .as_deref()
            .map(urlencoding::encode)
            .map(|s| s.into_owned());

        let scope = |base: &str, extra: Option<&str>| -> String {
            match (sid_filter.as_deref(), extra) {
                (Some(sid), Some(pat)) => format!("{base}&{}", pat.replace("{id}", sid)),
                _ => base.to_string(),
            }
        };

        // Group 1: Core
        let attendance_q = scope(
            "select=id,date,status,note,class_id&order=date.desc",
            Some("student_id=eq.{id}"),
        );
        let (classes_r, calendar_r, enrollments_r, attendance_r) = tokio::join!(
            self.get_table::<ClassInfo>(
                "classes",
                "select=id,name,subject,period,room,term,teacher_id,teacher_name,weights,grade_level,timezone&order=period.asc",
            ),
            self.get_table::<CalendarEvent>(
                "calendar_events",
                "select=id,title,description,event_date,start_time,end_time,location,category,color,audience,audiences,class_id,class_ids,grade_level&order=event_date.asc&limit=69",
            ),
            self.get_table::<Enrollment>(
                "enrollments",
                "select=id,student_id,class_id,students(id,first_name,last_name,grade_level,student_number)&order=class_id.asc",
            ),
            self.get_table_page::<AttendanceRecord>(
                "attendance",
                &attendance_q,
                0,
                DEFAULT_PAGE_SIZE,
            ),
        );
        Self::collect_field(&mut ds.classes, classes_r, "classes", &mut ds.warnings)?;
        Self::collect_field(&mut ds.calendar, calendar_r, "calendar", &mut ds.warnings)?;
        Self::collect_field(&mut ds.enrollments, enrollments_r, "enrollments", &mut ds.warnings)?;
        Self::collect_page(&mut ds.attendance, attendance_r, "attendance", &mut ds.warnings)?;

        // Group 2: Academics (heavy paged tables run sequentially alongside light tables)
        let grades_q = scope(
            "select=id,points_earned,comment,updated_at,assignment_id,assignments(title,points_possible,due_date,class_id)&order=updated_at.desc",
            Some("student_id=eq.{id}&is_draft=eq.false"),
        );
        let assign_subs_q = scope(
            "select=id,assignment_id,submitted_at,status,body,teacher_note,file_upload_id,file_uploads(id,file_name,storage_path)&order=submitted_at.desc",
            Some("student_id=eq.{id}"),
        );

        let light_acad = async {
            tokio::join!(
                self.get_table::<Assignment>(
                    "assignments",
                    "select=id,title,category,due_date,points_possible,description,submission_mode,rubric_id,created_at,class_id&status=eq.published&order=due_date.asc",
                ),
                self.get_table::<ReportCard>(
                    "report_cards",
                    "select=id,class_id,term,grade_pct,letter,comment,published,updated_at&order=updated_at.desc",
                ),
                self.get_table::<Assessment>(
                    "assessments",
                    "select=id,title,kind,instructions,due_at,available_from,closes_at,time_limit_minutes,published,grammar_check_enabled,assignment_id,class_id,classes(name)&order=due_at.desc&limit=69",
                ),
                self.get_table::<Standard>(
                    "standards",
                    "select=id,code,description,subject,grade_level&order=code.asc",
                ),
                self.get_table::<AssignmentStandard>(
                    "assignment_standards",
                    "select=id,standard_id,assignment_id,assignments(title,class_id)",
                ),
            )
        };
        let heavy_acad = async {
            let g = self
                .get_table_page::<Grade>("grades", &grades_q, 0, DEFAULT_PAGE_SIZE)
                .await;
            let asub = self
                .get_table_page::<AssignmentSubmission>(
                    "assignment_submissions",
                    &assign_subs_q,
                    0,
                    DEFAULT_PAGE_SIZE,
                )
                .await;
            let qsub = self
                .get_table_page::<AssessmentSubmission>(
                    "assessment_submissions",
                    "select=id,assessment_id,auto_score,manual_score,total_points,submitted_at,is_late,late_accepted,assessments(title,class_id,time_limit_minutes)&order=submitted_at.desc",
                    0,
                    DEFAULT_PAGE_SIZE,
                )
                .await;
            (g, asub, qsub)
        };

        let ((assign_r, rc_r, assess_r, std_r, astd_r), (grades_r, asub_r, qsub_r)) =
            tokio::join!(light_acad, heavy_acad);

        Self::collect_field(&mut ds.assignments, assign_r, "assignments", &mut ds.warnings)?;
        Self::collect_field(&mut ds.report_cards, rc_r, "report cards", &mut ds.warnings)?;
        Self::collect_field(&mut ds.assessments, assess_r, "assessments", &mut ds.warnings)?;
        Self::collect_field(&mut ds.standards, std_r, "standards", &mut ds.warnings)?;
        Self::collect_field(
            &mut ds.assignment_standards,
            astd_r,
            "assignment standards",
            &mut ds.warnings,
        )?;
        Self::collect_page(&mut ds.grades, grades_r, "grades", &mut ds.warnings)?;
        Self::collect_page(
            &mut ds.assignment_submissions,
            asub_r,
            "assignment submissions",
            &mut ds.warnings,
        )?;
        Self::collect_page(
            &mut ds.assessment_submissions,
            qsub_r,
            "assessment submissions",
            &mut ds.warnings,
        )?;

        // Group 3: Comms
        let (ann_r, msg_r, disc_r, contacts_r, names_r) = tokio::join!(
            self.get_table::<Announcement>(
                "announcements",
                "select=id,title,body,created_at,audience,author_id&order=created_at.desc&limit=69",
            ),
            self.get_table::<Message>(
                "messages",
                "select=id,subject,body,created_at,read,read_at,sender_id,recipient_id&order=created_at.desc&limit=150",
            ),
            self.get_table::<Discussion>(
                "discussions",
                "select=id,title,prompt,due_date,required_replies,graded,points_possible,closed,assignment_id,class_id,classes(name),created_at&order=created_at.desc&limit=69",
            ),
            self.get_message_contacts(),
            self.get_message_participant_names(),
        );
        Self::collect_field(&mut ds.announcements, ann_r, "announcements", &mut ds.warnings)?;
        Self::collect_field(&mut ds.messages, msg_r, "messages", &mut ds.warnings)?;
        Self::collect_field(&mut ds.discussions, disc_r, "discussions", &mut ds.warnings)?;
        Self::collect_field(
            &mut ds.message_contacts,
            contacts_r,
            "message contacts",
            &mut ds.warnings,
        )?;
        Self::collect_field(
            &mut ds.message_names,
            names_r,
            "message participant names",
            &mut ds.warnings,
        )?;

        // Group 4: Extras
        let (port_r, check_r, beh_r, det_r, files_r, activity_r, logins_r) = tokio::join!(
            self.get_table::<PortfolioItem>(
                "portfolio_items",
                "select=id,title,description,link,kind,created_at&order=created_at.desc",
            ),
            self.get_table::<Checkin>(
                "checkins",
                "select=id,mood,note,date,created_at&order=date.desc&limit=69",
            ),
            self.get_table::<BehaviorNote>(
                "behavior_notes",
                "select=id,kind,reason,notes,date,scored_zero,assignment_id,assignments(title),students(first_name,last_name)&order=date.desc&limit=69",
            ),
            self.get_table::<Detention>(
                "detentions",
                "select=id,reason,strike_count,scheduled_date,status,notes,created_at,students(first_name,last_name,guardian_email)&order=scheduled_date.desc",
            ),
            self.get_table::<FileUpload>(
                "file_uploads",
                "select=id,title,file_name,mime_type,size_bytes,storage_path,audience,created_at,uploaded_by,class_id,classes(name)&order=created_at.desc&limit=69",
            ),
            self.get_activity_feed(),
            async {
                if ds.own_user_id.is_empty() {
                    Ok(Vec::new())
                } else {
                    self.get_login_history(&ds.own_user_id, 100).await
                }
            }
        );
        Self::collect_field(&mut ds.portfolio, port_r, "portfolio", &mut ds.warnings)?;
        match check_r {
            Ok(rows) => {
                ds.checkins = rows;
                ds.checkins_unavailable = false;
            }
            Err(err) if err.is_auth_expired() => return Err(err),
            Err(rest_err) => match self.get_checkins_via_server_fn().await {
                Ok(rows) => {
                    ds.checkins = rows;
                    ds.checkins_unavailable = false;
                }
                Err(_) => {
                    ds.checkins_unavailable = true;
                    ds.warnings.push(format!("check-ins: {rest_err}"));
                }
            },
        }
        Self::collect_field(&mut ds.behavior_notes, beh_r, "behavior notes", &mut ds.warnings)?;
        Self::collect_field(&mut ds.detentions, det_r, "detentions", &mut ds.warnings)?;
        Self::collect_field(&mut ds.file_uploads, files_r, "class files", &mut ds.warnings)?;
        if let Ok(act) = activity_r {
            ds.activity = act;
        }
        Self::collect_field(&mut ds.login_events, logins_r, "login history", &mut ds.warnings)?;

        ds.fetched_at = Some(Utc::now().timestamp());
        Ok(ds)
    }

    fn collect_field<T>(
        target: &mut Vec<T>,
        res: Result<Vec<T>>,
        label: &str,
        warnings: &mut Vec<String>,
    ) -> Result<()> {
        match res {
            Ok(rows) => {
                *target = rows;
                Ok(())
            }
            Err(e) if e.is_auth_expired() => Err(e),
            Err(e) => {
                warnings.push(format!("{label}: {e}"));
                Ok(())
            }
        }
    }

    fn collect_page<T>(
        target: &mut Vec<T>,
        res: Result<PageResult<T>>,
        label: &str,
        warnings: &mut Vec<String>,
    ) -> Result<()> {
        match res {
            Ok(page) => {
                *target = page.rows;
                Ok(())
            }
            Err(e) if e.is_auth_expired() => Err(e),
            Err(e) => {
                warnings.push(format!("{label}: {e}"));
                Ok(())
            }
        }
    }

    // ---- RW Domain Operations ----

    pub async fn turn_in_assignment(
        &self,
        assignment: &Assignment,
        student_id: &str,
        body: &str,
        file_path: Option<&Path>,
        is_final: bool,
    ) -> Result<String> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        let existing_rows: Vec<AssignmentSubmission> = self
            .get_table(
                "assignment_submissions",
                &format!(
                    "select=id,assignment_id,status,file_upload_id&assignment_id=eq.{}&student_id=eq.{}",
                    urlencoding::encode(&assignment.id),
                    urlencoding::encode(student_id)
                ),
            )
            .await?;
        let existing = existing_rows.first();

        if !can_turn_in(assignment, existing) {
            return Err(MerakiError::Validation(
                "This assignment cannot be turned in online (either not online mode or already returned by teacher)."
                    .to_string(),
            ));
        }

        let file_meta = match file_path {
            Some(path) => {
                let bytes = tokio::fs::read(path).await?;
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("attachment")
                    .to_string();
                let mime = mime_guess::from_path(path)
                    .first_or_octet_stream()
                    .essence_str()
                    .to_string();
                Some((file_name, mime, bytes))
            }
            None => None,
        };

        if let Some(problem) = turn_in_problem(
            Some(student_id),
            is_final,
            body,
            file_meta.as_ref().map(|(_, _, b)| b.len()),
            existing,
        ) {
            return Err(MerakiError::Validation(problem.to_string()));
        }

        let mut file_upload_id = existing.and_then(|e| e.file_upload_id.clone());
        if let Some((file_name, mime, bytes)) = file_meta {
            let size_bytes = bytes.len();
            let storage_path = submission_storage_path(
                &assignment.id,
                student_id,
                &file_name,
                Utc::now().timestamp_millis(),
            );
            self.upload_file(&storage_path, bytes, &file_name, Some(&mime))
                .await?;
            let truncated_name: String = file_name.chars().take(200).collect();
            let inserted_id = self
                .insert_row(
                    "file_uploads",
                    json!({
                        "class_id": assignment.class_id,
                        "student_id": student_id,
                        "audience": "teachers",
                        "title": format!("{} — submission", assignment.title),
                        "storage_path": storage_path,
                        "file_name": truncated_name,
                        "mime_type": mime,
                        "size_bytes": size_bytes,
                        "uploaded_by": session.user_id,
                    }),
                    true,
                )
                .await?
                .ok_or_else(|| MerakiError::Seroval("missing file_uploads id".to_string()))?;
            file_upload_id = Some(inserted_id);
        }

        match turn_in_write(
            &assignment.id,
            student_id,
            existing,
            body,
            file_upload_id.as_deref(),
            is_final,
            Utc::now(),
        ) {
            TurnInOp::Update { id, data } => {
                self.update_row("assignment_submissions", &id, data).await?;
                Ok(id)
            }
            TurnInOp::Insert { data } => {
                let id = self
                    .insert_row("assignment_submissions", data, true)
                    .await?
                    .unwrap_or_default();
                Ok(id)
            }
        }
    }

    pub async fn save_cloud_draft(
        &self,
        assignment: &Assignment,
        student_id: &str,
        body: &str,
        file_path: Option<&Path>,
    ) -> Result<String> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        if assignment.submission_mode.as_deref() != Some("online") {
            return Err(MerakiError::Validation(
                "Cloud drafts are only supported for online assignments.".to_string(),
            ));
        }

        let existing_rows: Vec<AssignmentSubmission> = self
            .get_table(
                "assignment_submissions",
                &format!(
                    "select=id,assignment_id,status,file_upload_id&assignment_id=eq.{}&student_id=eq.{}",
                    urlencoding::encode(&assignment.id),
                    urlencoding::encode(student_id)
                ),
            )
            .await?;
        let existing = existing_rows.first();
        if let Some(ex) = existing {
            if ex.status.as_deref() != Some("draft") {
                return Err(MerakiError::Validation(
                    "This assignment is already submitted or returned; refusing to overwrite with a draft."
                        .to_string(),
                ));
            }
        }

        let mut file_upload_id = existing.and_then(|e| e.file_upload_id.clone());
        if let Some(path) = file_path {
            let bytes = tokio::fs::read(path).await?;
            if bytes.len() > crate::domain::submission::MAX_UPLOAD_BYTES {
                return Err(MerakiError::Validation(
                    "Attachment exceeds 25 MiB limit.".to_string(),
                ));
            }
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("attachment")
                .to_string();
            let mime = mime_guess::from_path(path)
                .first_or_octet_stream()
                .essence_str()
                .to_string();
            let size_bytes = bytes.len();
            let storage_path = submission_storage_path(
                &assignment.id,
                student_id,
                &file_name,
                Utc::now().timestamp_millis(),
            );
            self.upload_file(&storage_path, bytes, &file_name, Some(&mime))
                .await?;
            let truncated_name: String = file_name.chars().take(200).collect();
            let inserted_id = self
                .insert_row(
                    "file_uploads",
                    json!({
                        "class_id": assignment.class_id,
                        "student_id": student_id,
                        "audience": "teachers",
                        "title": format!("{} — submission", assignment.title),
                        "storage_path": storage_path,
                        "file_name": truncated_name,
                        "mime_type": mime,
                        "size_bytes": size_bytes,
                        "uploaded_by": session.user_id,
                    }),
                    true,
                )
                .await?
                .ok_or_else(|| MerakiError::Seroval("missing file_uploads id".to_string()))?;
            file_upload_id = Some(inserted_id);
        }

        let body_val = if body.trim().is_empty() {
            Value::Null
        } else {
            Value::String(body.to_string())
        };
        let payload = json!({
            "body": body_val,
            "file_upload_id": file_upload_id,
        });

        if let Some(ex) = existing {
            self.update_draft_submission(&ex.id, student_id, payload)
                .await?;
            Ok(ex.id.clone())
        } else {
            let id = self
                .insert_row(
                    "assignment_submissions",
                    json!({
                        "assignment_id": assignment.id,
                        "student_id": student_id,
                        "body": body_val,
                        "file_upload_id": file_upload_id,
                        "status": "draft",
                    }),
                    true,
                )
                .await?
                .unwrap_or_default();
            Ok(id)
        }
    }

    pub async fn send_message(
        &self,
        recipient_id: &str,
        subject: &str,
        body: &str,
        notify_recipient: bool,
    ) -> Result<(String, Option<bool>)> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        if body.trim().is_empty() {
            return Err(MerakiError::Validation(
                "Message body cannot be empty.".to_string(),
            ));
        }
        let msg_id = self
            .insert_row(
                "messages",
                json!({
                    "sender_id": session.user_id,
                    "recipient_id": recipient_id,
                    "subject": subject.trim(),
                    "body": body.trim(),
                }),
                true,
            )
            .await?
            .unwrap_or_default();

        let notify_res = if notify_recipient && !msg_id.is_empty() && recipient_id != session.user_id
        {
            match self.notify_message_recipient(&msg_id).await {
                Ok(sent) => Some(sent),
                Err(_) => Some(false),
            }
        } else {
            None
        };
        Ok((msg_id, notify_res))
    }

    pub async fn mark_message_read(&self, message_id: &str) -> Result<()> {
        self.update_row("messages", message_id, json!({ "read": true }))
            .await
    }

    pub async fn create_checkin(
        &self,
        student_id: &str,
        mood: i32,
        note: Option<&str>,
        date: &str,
    ) -> Result<String> {
        if !(1..=5).contains(&mood) {
            return Err(MerakiError::Validation(
                "Mood must be between 1 and 5.".to_string(),
            ));
        }
        let note_val = note
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_string()))
            .unwrap_or(Value::Null);
        match self
            .insert_row(
                "checkins",
                json!({
                    "student_id": student_id,
                    "mood": mood,
                    "note": note_val,
                    "date": date,
                }),
                true,
            )
            .await
        {
            Ok(id) => Ok(id.unwrap_or_default()),
            Err(MerakiError::Http { status: 403, .. }) => Err(MerakiError::Http {
                status: 403,
                context: "POST checkins".to_string(),
                body: "Check-ins returned 403 Forbidden (known Meraki server-side RLS regression on `has_role`)."
                    .to_string(),
            }),
            Err(e) => Err(e),
        }
    }

    pub async fn add_portfolio_item(
        &self,
        student_id: &str,
        title: &str,
        description: Option<&str>,
        link: Option<&str>,
    ) -> Result<String> {
        let session = self.get_session().ok_or(MerakiError::NotLoggedIn)?;
        let title_trimmed = title.trim();
        if title_trimmed.chars().count() < 2 {
            return Err(MerakiError::Validation(
                "Portfolio title must be at least 2 characters.".to_string(),
            ));
        }
        let desc_val = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_string()))
            .unwrap_or(Value::Null);
        let link_val = link
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| Value::String(s.to_string()))
            .unwrap_or(Value::Null);

        let id = self
            .insert_row(
                "portfolio_items",
                json!({
                    "student_id": student_id,
                    "title": title_trimmed,
                    "description": desc_val,
                    "link": link_val,
                    "kind": "artifact",
                    "added_by": session.user_id,
                }),
                true,
            )
            .await?
            .unwrap_or_default();
        Ok(id)
    }

    pub async fn delete_portfolio_item(&self, id: &str) -> Result<()> {
        self.delete_row("portfolio_items", id).await
    }
}
