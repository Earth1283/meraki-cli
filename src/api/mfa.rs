use serde_json::{json, Value};

use crate::api::types::{AuthenticatorInfo, EnrollmentStart, PendingMfa};
use crate::api::MerakiClient;
use crate::auth::Session;
use crate::error::{MerakiError, Result};

pub const ISSUER: &str = "Meraki Education";
pub const BACKUP_CODES_PER_SET: usize = 8;

const FN_NEW_BACKUP_CODES: &str = "150abfdca47bba770803ae0bcb1f61aca8464c1e4743453d586fdb2b6e6571dc";
const FN_BACKUP_CODES_LEFT: &str = "35e495c29243781cb277b265b35ceebd34c15fac35cf13d0b52cafde85236890";
const FN_CLEAR_BACKUP_CODES: &str = "f91c892b3eaed6ce1c573baf261e553d9bafd69c4f9eb6e7ead9d9091635dd82";

impl MerakiClient {
    async fn mfa_auth_post(&self, path: &str, body: Value, token: Option<&str>) -> Result<Value> {
        let resp = match token {
            Some(tok) => {
                let url = format!("{}/auth/v1{}", self.supabase_url, path);
                self.http
                    .post(&url)
                    .header("apikey", &self.supabase_anon_key)
                    .header("Authorization", format!("Bearer {tok}"))
                    .json(&body)
                    .send()
                    .await?
            }
            None => {
                self.authed_supabase_request(reqwest::Method::POST, &format!("/auth/v1{path}"), |req| {
                    req.json(&body)
                })
                .await?
            }
        };

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            let msg = format!("POST {path} failed ({status}): {}", &text[..text.len().min(200)]);
            return match status {
                429 => Err(MerakiError::TooManyAttempts(msg)),
                400 | 422 => Err(MerakiError::WrongMfaCode(msg)),
                _ => Err(MerakiError::Http {
                    status,
                    context: path.to_string(),
                    body: text,
                }),
            };
        }
        Ok(resp.json().await?)
    }

    async fn challenge_and_verify(
        &self,
        factor_id: &str,
        code: &str,
        token: Option<&str>,
    ) -> Result<Value> {
        let challenge = self
            .mfa_auth_post(
                &format!("/factors/{factor_id}/challenge"),
                json!({ "factorId": factor_id }),
                token,
            )
            .await?;
        let challenge_id = challenge["id"]
            .as_str()
            .ok_or_else(|| MerakiError::AuthStore("missing challenge id in MFA challenge response".to_string()))?;
        self.mfa_auth_post(
            &format!("/factors/{factor_id}/verify"),
            json!({ "challenge_id": challenge_id, "code": code.trim() }),
            token,
        )
        .await
    }

    pub async fn verify_login_code(&self, pending: &PendingMfa, code: &str) -> Result<Session> {
        let token_resp = self
            .challenge_and_verify(&pending.factor_id, code, Some(&pending.access_token))
            .await?;
        self.start_session(&token_resp, &pending.email, pending.invisible)
            .await
    }

    async fn current_user_json(&self) -> Result<Value> {
        let resp = self
            .authed_supabase_request(reqwest::Method::GET, "/auth/v1/user", |r| r)
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "GET /auth/v1/user".to_string(),
                body,
            });
        }
        Ok(resp.json().await?)
    }

    pub async fn get_authenticator(&self) -> Result<Option<AuthenticatorInfo>> {
        let user = self.current_user_json().await?;
        let factor = user["factors"].as_array().and_then(|arr| {
            arr.iter()
                .find(|f| f["factor_type"] == "totp" && f["status"] == "verified")
        });
        Ok(factor.and_then(|f| {
            Some(AuthenticatorInfo {
                id: f["id"].as_str()?.to_string(),
                created_at: f["created_at"].as_str().map(|s| s.to_string()),
            })
        }))
    }

    pub async fn get_backup_codes_left(&self) -> Result<Option<u64>> {
        let result = self.call_server_fn_post(FN_BACKUP_CODES_LEFT, None).await?;
        Ok(result
            .as_ref()
            .and_then(|v| v.get("remaining"))
            .and_then(|v| v.as_u64()))
    }

    pub async fn start_enrollment(&self) -> Result<EnrollmentStart> {
        let user = self.current_user_json().await?;
        if let Some(factors) = user["factors"].as_array() {
            for factor in factors {
                if factor["status"] != "verified" {
                    if let Some(id) = factor["id"].as_str() {
                        let resp = self
                            .authed_supabase_request(
                                reqwest::Method::DELETE,
                                &format!("/auth/v1/factors/{id}"),
                                |r| r,
                            )
                            .await?;
                        if !resp.status().is_success() {
                            let status = resp.status().as_u16();
                            let body = resp.text().await.unwrap_or_default();
                            return Err(MerakiError::Http {
                                status,
                                context: format!("DELETE /auth/v1/factors/{id}"),
                                body,
                            });
                        }
                    }
                }
            }
        }

        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let resp = self
            .authed_supabase_request(reqwest::Method::POST, "/auth/v1/factors", |r| {
                r.json(&json!({
                    "friendly_name": format!("Authenticator {today}"),
                    "factor_type": "totp",
                    "issuer": ISSUER,
                }))
            })
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: "POST /auth/v1/factors".to_string(),
                body,
            });
        }
        let factor: Value = resp.json().await?;
        Ok(EnrollmentStart {
            id: factor["id"].as_str().unwrap_or_default().to_string(),
            qr_svg: factor["totp"]["qr_code"].as_str().unwrap_or_default().to_string(),
            secret: factor["totp"]["secret"].as_str().unwrap_or_default().to_string(),
        })
    }

    pub async fn confirm_enrollment(&self, factor_id: &str, code: &str) -> Result<Session> {
        let token_resp = self.challenge_and_verify(factor_id, code, None).await?;
        self.update_tokens_from_response(&token_resp)
    }

    pub async fn create_backup_codes(&self) -> Result<Vec<String>> {
        let result = self.call_server_fn_post(FN_NEW_BACKUP_CODES, None).await?;
        let codes = result
            .as_ref()
            .and_then(|v| v.get("codes"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        Ok(codes)
    }

    pub async fn disable_authenticator(&self, factor_id: &str, code: &str) -> Result<()> {
        let token_resp = self.challenge_and_verify(factor_id, code, None).await?;
        self.update_tokens_from_response(&token_resp)?;
        let resp = self
            .authed_supabase_request(
                reqwest::Method::DELETE,
                &format!("/auth/v1/factors/{factor_id}"),
                |r| r,
            )
            .await?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(MerakiError::Http {
                status,
                context: format!("DELETE /auth/v1/factors/{factor_id}"),
                body,
            });
        }
        let _ = self.call_server_fn_post(FN_CLEAR_BACKUP_CODES, None).await;
        self.refresh_session().await?;
        Ok(())
    }
}
