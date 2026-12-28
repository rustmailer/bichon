//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project

use std::time::{SystemTime, UNIX_EPOCH};

use bichon_core::users::UserModel;
use bichon_core::utils::totp;
use poem::test::TestClient;
use serde::{Deserialize, Serialize};

use super::{admin_token, build_api_route, setup};

const ADMIN_ROLE_ID: u64 = 100_000_000_000_000;
const USER_PASSWORD: &str = "initial-pass-123";

#[derive(Debug, Serialize)]
struct CreateUserPayload {
    username: String,
    email: String,
    password: String,
    global_roles: Vec<u64>,
    account_access_map: std::collections::BTreeMap<u64, u64>,
}

#[derive(Debug, Deserialize)]
struct UserView {
    id: u64,
}

#[derive(Debug, Deserialize)]
struct MfaEnrollResult {
    secret: String,
}

fn current_code(secret: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before epoch")
        .as_secs();
    totp::totp_code_at(secret, now, 6).expect("valid TOTP secret")
}

/// Re-enrolling TOTP on an account with an active factor must prove possession
/// of the current factor (authenticator code or recovery code). Otherwise a
/// bare bearer token could call `/mfa/enroll` to set `totp_enabled = false`
/// without passing the `/mfa/disable` code check, and password logins would
/// stop asking for MFA.
#[tokio::test]
async fn re_enroll_requires_current_factor_code() {
    setup().await;
    let admin = admin_token().await;
    let cli = TestClient::new(build_api_route())
        .default_header("X-Forwarded-For", "127.0.0.1");

    let username = "mfaenroll1";
    let resp = cli
        .post("/api/v1/users")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&CreateUserPayload {
            username: username.into(),
            email: "mfaenroll1@example.com".into(),
            password: USER_PASSWORD.into(),
            global_roles: vec![ADMIN_ROLE_ID],
            account_access_map: Default::default(),
        })
        .send()
        .await;
    resp.assert_status_is_ok();
    let user: UserView = resp.json().await.value().deserialize();

    let user_token = UserModel::authenticate_user(username.into(), USER_PASSWORD.into())
        .expect("initial login")
        .access_token
        .expect("user token");
    let auth = format!("Bearer {}", user_token);

    // First enrollment does not need a code: no factor is active yet.
    let resp = cli
        .post("/api/v1/mfa/enroll")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({}))
        .send()
        .await;
    resp.assert_status_is_ok();
    let first: MfaEnrollResult = resp.json().await.value().deserialize();

    let resp = cli
        .post("/api/v1/mfa/confirm")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({ "code": current_code(&first.secret) }))
        .send()
        .await;
    resp.assert_status_is_ok();
    assert!(
        UserModel::find(user.id).unwrap().unwrap().totp_enabled,
        "MFA must be active after confirmation"
    );

    // Re-enroll without any code must be rejected.
    let resp = cli
        .post("/api/v1/mfa/enroll")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({}))
        .send()
        .await;
    assert_eq!(
        resp.0.status().as_u16(),
        400,
        "re-enroll without a current factor code must be rejected"
    );

    // A wrong code must be rejected too.
    let real = current_code(&first.secret);
    let wrong = if real == "000000" { "111111" } else { "000000" };
    let resp = cli
        .post("/api/v1/mfa/enroll")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({ "code": wrong }))
        .send()
        .await;
    assert_eq!(
        resp.0.status().as_u16(),
        400,
        "re-enroll with a wrong code must be rejected"
    );

    // The active factor is untouched and password login still demands MFA.
    assert!(
        UserModel::find(user.id).unwrap().unwrap().totp_enabled,
        "a rejected re-enroll must not disable the active factor"
    );
    let login = UserModel::authenticate_user(username.into(), USER_PASSWORD.into())
        .expect("password login after rejected re-enroll");
    assert!(login.mfa_required, "password login must still require MFA");
    assert!(login.access_token.is_none());

    // With the current code the replacement succeeds and returns a new secret.
    let resp = cli
        .post("/api/v1/mfa/enroll")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({ "code": current_code(&first.secret) }))
        .send()
        .await;
    resp.assert_status_is_ok();
    let second: MfaEnrollResult = resp.json().await.value().deserialize();
    assert_ne!(
        second.secret, first.secret,
        "re-enroll must generate a fresh secret"
    );

    let resp = cli
        .post("/api/v1/mfa/confirm")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({ "code": current_code(&second.secret) }))
        .send()
        .await;
    resp.assert_status_is_ok();
    assert!(
        UserModel::find(user.id).unwrap().unwrap().totp_enabled,
        "the replacement factor must be active after confirmation"
    );
    let login = UserModel::authenticate_user(username.into(), USER_PASSWORD.into())
        .expect("password login after re-enroll");
    assert!(login.mfa_required);
    assert!(login.access_token.is_none());
}

/// The login MFA-verify endpoint must only accept a full 6-digit TOTP code.
/// A one- or five-digit guess used to be verified against a shorter TOTP
/// derived from the submitted length, shrinking the keyspace to 1-in-10.
#[tokio::test]
async fn mfa_verify_rejects_short_totp_codes() {
    setup().await;
    let admin = admin_token().await;
    let cli = TestClient::new(build_api_route())
        .default_header("X-Forwarded-For", "127.0.0.1");

    let username = "mfashort1";
    let resp = cli
        .post("/api/v1/users")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&CreateUserPayload {
            username: username.into(),
            email: "mfashort1@example.com".into(),
            password: USER_PASSWORD.into(),
            global_roles: vec![ADMIN_ROLE_ID],
            account_access_map: Default::default(),
        })
        .send()
        .await;
    resp.assert_status_is_ok();

    let user_token = UserModel::authenticate_user(username.into(), USER_PASSWORD.into())
        .expect("initial login")
        .access_token
        .expect("user token");
    let auth = format!("Bearer {}", user_token);

    let resp = cli
        .post("/api/v1/mfa/enroll")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({}))
        .send()
        .await;
    resp.assert_status_is_ok();
    let enroll: MfaEnrollResult = resp.json().await.value().deserialize();
    let resp = cli
        .post("/api/v1/mfa/confirm")
        .header("Authorization", &auth)
        .body_json(&serde_json::json!({ "code": current_code(&enroll.secret) }))
        .send()
        .await;
    resp.assert_status_is_ok();

    let login = UserModel::authenticate_user(username.into(), USER_PASSWORD.into())
        .expect("password login with MFA");
    assert!(login.mfa_required);
    let challenge = login.mfa_challenge.expect("MFA challenge");

    // Separate IP header so this test gets its own rate-limit bucket.
    let verify_cli = TestClient::new(poem::Route::new().at(
        "/api/auth/mfa/verify",
        poem::post(crate::rest::public::mfa::mfa_verify),
    ))
    .default_header("X-Forwarded-For", "198.51.100.42");
    let verify = |code: String, challenge: String| {
        let cli = &verify_cli;
        async move {
            let resp = cli
                .post("/api/auth/mfa/verify")
                .body_json(&serde_json::json!({ "challenge": challenge, "code": code }))
                .send()
                .await;
            resp.json().await.value().deserialize::<serde_json::Value>()
        }
    };

    // Every single-digit guess must be rejected; the challenge survives.
    for d in 0..5 {
        let body = verify(d.to_string(), challenge.clone()).await;
        assert_eq!(body["success"], serde_json::json!(false));
        assert!(body["access_token"].is_null());
    }
    let body = verify("12345".into(), challenge.clone()).await;
    assert_eq!(body["success"], serde_json::json!(false));
    let body = verify(format!("{}0", current_code(&enroll.secret)), challenge.clone()).await;
    assert_eq!(body["success"], serde_json::json!(false));

    // The real 6-digit code still works and returns a session.
    let body = verify(current_code(&enroll.secret), challenge.clone()).await;
    assert_eq!(body["success"], serde_json::json!(true));
    assert!(body["access_token"].as_str().is_some_and(|t| !t.is_empty()));

    // The one-time challenge was consumed.
    let body = verify(current_code(&enroll.secret), challenge).await;
    assert_eq!(body["success"], serde_json::json!(false));
}
