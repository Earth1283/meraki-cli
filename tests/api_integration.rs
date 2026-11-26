use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use meraki_cli::api::types::{Assignment, LoginOutcome};
use meraki_cli::api::MerakiClient;
use meraki_cli::auth::file_store::PlainFileStore;
use meraki_cli::auth::Session;
use meraki_cli::config::AppConfig;

type RecordedHit = (String, String, HashMap<String, String>, String);

struct MockServer {
    addr: String,
    hits: Arc<Mutex<Vec<RecordedHit>>>,
    refresh_calls: Arc<AtomicUsize>,
}

impl MockServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(Mutex::new(Vec::new()));
        let refresh_calls = Arc::new(AtomicUsize::new(0));
        let grades_calls = Arc::new(AtomicUsize::new(0));

        let hits_c = hits.clone();
        let refresh_c = refresh_calls.clone();
        let grades_c = grades_calls.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let hits_c = hits_c.clone();
                let refresh_c = refresh_c.clone();
                let grades_c = grades_c.clone();

                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut content_len = 0usize;

                    loop {
                        let n = match sock.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => n,
                        };
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let head_str = String::from_utf8_lossy(&buf[..pos]);
                                for line in head_str.lines().skip(1) {
                                    if let Some((k, v)) = line.split_once(':') {
                                        if k.trim().eq_ignore_ascii_case("content-length") {
                                            content_len = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(end) = header_end {
                            if buf.len() >= end + content_len {
                                break;
                            }
                        }
                    }

                    let end = header_end.unwrap();
                    let head_str = String::from_utf8_lossy(&buf[..end]);
                    let mut lines = head_str.lines();
                    let req_line = lines.next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("").to_string();
                    let mut headers = HashMap::new();
                    for line in lines {
                        if let Some((k, v)) = line.split_once(':') {
                            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                        }
                    }
                    let body_str =
                        String::from_utf8_lossy(&buf[end..end + content_len]).to_string();

                    hits_c
                        .lock()
                        .unwrap()
                        .push((method.clone(), path.clone(), headers.clone(), body_str.clone()));

                    let (status, extra_headers, resp_body) =
                        route_request(&method, &path, &headers, &body_str, &refresh_c, &grades_c);

                    let mut resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                        resp_body.len()
                    );
                    for (k, v) in extra_headers {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    resp.push_str("\r\n");
                    let _ = sock.write_all(resp.as_bytes()).await;
                    if method != "HEAD" {
                        let _ = sock.write_all(resp_body.as_bytes()).await;
                    }
                });
            }
        });

        Self {
            addr,
            hits,
            refresh_calls,
        }
    }
}

fn route_request(
    method: &str,
    path: &str,
    headers: &HashMap<String, String>,
    body: &str,
    refresh_calls: &AtomicUsize,
    grades_calls: &AtomicUsize,
) -> (u16, Vec<(&'static str, String)>, String) {
    if method == "POST" && path == "/auth/v1/token?grant_type=password" {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(v["email"], "joshua@meraki.local");
        return (
            200,
            vec![],
            json!({
                "access_token": "aal1-token",
                "refresh_token": "aal1-refresh",
                "expires_in": 3600,
                "user": {
                    "id": "u-1",
                    "factors": [{ "id": "fac-1", "factor_type": "totp", "status": "verified" }]
                }
            })
            .to_string(),
        );
    }

    if method == "POST" && path == "/auth/v1/factors/fac-1/challenge" {
        return (200, vec![], json!({ "id": "chal-1" }).to_string());
    }

    if method == "POST" && path == "/auth/v1/factors/fac-1/verify" {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        if v["code"] != "428196" {
            return (422, vec![], json!({ "message": "Invalid TOTP" }).to_string());
        }
        return (
            200,
            vec![],
            json!({
                "access_token": "fresh-token",
                "refresh_token": "fresh-refresh",
                "expires_in": 3600,
                "user": { "id": "u-1" }
            })
            .to_string(),
        );
    }

    if method == "POST" && path == "/auth/v1/token?grant_type=refresh_token" {
        refresh_calls.fetch_add(1, Ordering::SeqCst);
        return (
            200,
            vec![],
            json!({
                "access_token": "fresh-token",
                "refresh_token": "rotated-refresh",
                "expires_in": 3600
            })
            .to_string(),
        );
    }

    if method == "POST" && path == "/rest/v1/login_events" {
        return (201, vec![], String::new());
    }

    if method == "GET" && path.starts_with("/rest/v1/classes") {
        let auth = headers.get("authorization").map(String::as_str).unwrap_or("");
        if auth == "Bearer stale-token" {
            return (401, vec![], json!({ "message": "JWT expired" }).to_string());
        }
        return (
            200,
            vec![],
            json!([{ "id": "c-1", "name": "AP Calculus BC" }]).to_string(),
        );
    }

    // 57014 ladder test: fail with 57014 on first two calls (with Prefer count=exact and limit=100),
    // succeed on step 3 (limit=20).
    if method == "GET" && path.starts_with("/rest/v1/grades") {
        let n = grades_calls.fetch_add(1, Ordering::SeqCst);
        if n < 2 {
            return (
                500,
                vec![],
                json!({ "code": "57014", "message": "canceling statement due to statement timeout" })
                    .to_string(),
            );
        }
        return (
            200,
            vec![("Content-Range", "0-0/42".to_string())],
            json!([{ "id": "g-1", "points_earned": 19.0, "assignment_id": "a-1" }]).to_string(),
        );
    }

    if method == "GET" && path.starts_with("/rest/v1/assignment_submissions") {
        return (200, vec![], json!([]).to_string());
    }

    if method == "POST" && path.starts_with("/storage/v1/object/school-files/") {
        return (200, vec![], json!({ "Key": "ok" }).to_string());
    }

    if method == "POST" && path == "/rest/v1/file_uploads?select=id" {
        return (201, vec![], json!({ "id": "file-99" }).to_string());
    }

    if method == "POST" && path == "/rest/v1/assignment_submissions?select=id" {
        return (201, vec![], json!({ "id": "sub-99" }).to_string());
    }

    if method == "POST" && path == "/rest/v1/messages?select=id" {
        return (201, vec![], json!({ "id": "msg-77" }).to_string());
    }

    if method == "POST" && path == "/_serverFn/b6d92294f634873df182796b77a7b3ee247ce7573b4b9c02e05d0ef5f5b82216" {
        return (
            200,
            vec![],
            json!({
                "t": 10,
                "i": 0,
                "p": {
                    "k": ["result", "error"],
                    "v": [
                        { "t": 10, "i": 1, "p": { "k": ["sent"], "v": [{ "t": 2, "s": 2 }] } },
                        { "t": 2, "s": 1 }
                    ]
                }
            })
            .to_string(),
        );
    }

    if method == "DELETE" && path.starts_with("/rest/v1/portfolio_items?id=eq.missing") {
        return (200, vec![], json!([]).to_string());
    }

    if method == "DELETE" && path.starts_with("/rest/v1/portfolio_items?id=eq.p-1") {
        return (200, vec![], json!([{ "id": "p-1" }]).to_string());
    }

    if method == "HEAD" && path.starts_with("/rest/v1/messages") {
        return (200, vec![("Content-Range", "0-6/7".to_string())], String::new());
    }

    if method == "GET" && path.starts_with("/_serverFn/79f987dd61a5621d2c55dae2a3eb8e075bcacc69e7b5a4806fd8f320bae6880f?payload=") {
        return (
            200,
            vec![],
            json!({
                "t": 10,
                "i": 0,
                "p": {
                    "k": ["result", "error"],
                    "v": [
                        {
                            "t": 9,
                            "i": 1,
                            "a": [{
                                "t": 10,
                                "i": 2,
                                "p": {
                                    "k": ["id", "mood", "note", "date", "createdAt"],
                                    "v": [
                                        { "t": 1, "s": "chk-1" },
                                        { "t": 0, "s": 4 },
                                        { "t": 1, "s": "Feeling good" },
                                        { "t": 1, "s": "2026-11-26" },
                                        { "t": 1, "s": "2026-11-26T10:00:00Z" }
                                    ]
                                }
                            }]
                        },
                        { "t": 2, "s": 1 }
                    ]
                }
            })
            .to_string(),
        );
    }

    (404, vec![], json!({ "error": format!("unhandled {method} {path}") }).to_string())
}

fn test_client(addr: &str, dir: &TempDir) -> MerakiClient {
    let mut cfg = AppConfig::default();
    cfg.endpoints.supabase_url = addr.to_string();
    cfg.endpoints.app_url = addr.to_string();
    let store = Arc::new(PlainFileStore::new(dir.path().join("session.json")));
    MerakiClient::new(&cfg, store).unwrap()
}

#[tokio::test]
async fn login_with_totp_and_single_flight_refresh() {
    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let client = test_client(&server.addr, &dir);

    let outcome = client.login("joshua", "secret", false).await.unwrap();
    let pending = match outcome {
        LoginOutcome::MfaRequired(p) => p,
        LoginOutcome::SignedIn(_) => panic!("expected MFA challenge"),
    };
    assert!(client.get_session().is_none());

    let bad = client.verify_login_code(&pending, "000000").await;
    assert!(bad.is_err());

    let session = client.verify_login_code(&pending, "428196").await.unwrap();
    assert_eq!(session.access_token, "fresh-token");
    assert_eq!(client.get_session().unwrap().access_token, "fresh-token");

    // Force stale token and fire 5 concurrent reads -> refresh endpoint called once.
    let stale = Session {
        access_token: "stale-token".into(),
        refresh_token: "old-refresh".into(),
        expires_at: None,
        user_id: "u-1".into(),
        email: "joshua@meraki.local".into(),
    };
    client.store().save(&stale).unwrap();
    client.reload_session_from_store().unwrap();

    let mut handles = Vec::new();
    for _ in 0..5 {
        let c = client.clone();
        handles.push(tokio::spawn(async move {
            c.get_table::<serde_json::Value>("classes", "select=id,name").await
        }));
    }
    for h in handles {
        let rows = h.await.unwrap().unwrap();
        assert_eq!(rows[0]["name"], "AP Calculus BC");
    }
    assert_eq!(server.refresh_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn statement_timeout_ladder_and_rw_mutations() {
    let server = MockServer::start().await;
    let dir = TempDir::new().unwrap();
    let client = test_client(&server.addr, &dir);
    client
        .store()
        .save(&Session {
            access_token: "fresh-token".into(),
            refresh_token: "r".into(),
            expires_at: Some(9_999_999_999),
            user_id: "u-1".into(),
            email: "joshua@meraki.local".into(),
        })
        .unwrap();
    client.reload_session_from_store().unwrap();

    // 57014 ladder recovers on step 3
    let page = client
        .get_table_page::<serde_json::Value>("grades", "select=id", 0, 100)
        .await
        .unwrap();
    assert_eq!(page.requested, 20);
    assert_eq!(page.total, Some(42));
    assert_eq!(page.rows.len(), 1);

    // Turn-in with file upload
    let attach = dir.path().join("hw.txt");
    std::fs::write(&attach, b"my homework").unwrap();
    let assign = Assignment {
        id: "a-1".into(),
        title: "PSet 4".into(),
        class_id: "c-1".into(),
        submission_mode: Some("online".into()),
        ..Default::default()
    };
    let sub_id = client
        .turn_in_assignment(&assign, "s-1", "answer text", Some(&attach), true)
        .await
        .unwrap();
    assert_eq!(sub_id, "sub-99");

    // Send message + notify serverFn
    let (msg_id, notified) = client
        .send_message("teacher-1", "Hi", "Question", true)
        .await
        .unwrap();
    assert_eq!(msg_id, "msg-77");
    assert_eq!(notified, Some(true));

    // Delete RLS check
    assert!(client.delete_portfolio_item("missing").await.is_err());
    client.delete_portfolio_item("p-1").await.unwrap();

    // Unread count via HEAD + Content-Range
    assert_eq!(client.get_unread_message_count().await.unwrap(), Some(7));

    // Check-ins fallback server function (GET ?payload=...)
    let checkins = client.get_checkins_via_server_fn().await.unwrap();
    assert_eq!(checkins.len(), 1);
    assert_eq!(checkins[0].id, "chk-1");
    assert_eq!(checkins[0].mood, 4);
    assert_eq!(checkins[0].note.as_deref(), Some("Feeling good"));

    let hits = server.hits.lock().unwrap();
    assert!(hits.iter().any(|(m, p, _, _)| m == "POST" && p.contains("/storage/v1/object/school-files/")));
}
