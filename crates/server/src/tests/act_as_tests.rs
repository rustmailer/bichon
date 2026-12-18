//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project

use poem::test::TestClient;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::{admin_token, build_api_route, setup};

fn api_client(route: impl poem::Endpoint) -> TestClient<impl poem::Endpoint> {
    TestClient::new(route).default_header("X-Forwarded-For", "127.0.0.1")
}

#[derive(Debug, Serialize)]
struct LoginPayload {
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct LoginResult {
    success: bool,
    access_token: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreateRolePayload {
    name: String,
    role_type: String,
    permissions: BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
struct RoleView {
    id: u64,
}

#[derive(Debug, Serialize)]
struct CreateUserPayload {
    username: String,
    email: String,
    password: String,
    global_roles: Vec<u64>,
    account_access_map: BTreeMap<u64, u64>,
}

#[derive(Debug, Deserialize)]
struct UserView {
    id: u64,
}

#[derive(Debug, Deserialize)]
struct AccountView {
    id: u64,
}

async fn login(username: &str, password: &str) -> String {
    let login_route = poem::Route::new()
        .at("/api/login", poem::post(crate::rest::public::login::login));
    let cli = poem::test::TestClient::new(login_route);
    let resp = cli
        .post("/api/login")
        .body_json(&LoginPayload {
            username: username.into(),
            password: password.into(),
        })
        .send()
        .await;
    resp.assert_status_is_ok();
    let result: LoginResult = resp.json().await.value().deserialize();
    assert!(result.success, "login failed for {username}");
    result.access_token.expect("access_token should be present")
}

async fn create_role(
    token: &str,
    name: &str,
    role_type: &str,
    permissions: &[&str],
) -> u64 {
    let cli = api_client(build_api_route());
    let payload = CreateRolePayload {
        name: name.into(),
        role_type: role_type.into(),
        permissions: permissions.iter().map(|p| p.to_string()).collect(),
    };
    let resp = cli
        .post("/api/v1/roles")
        .header("Authorization", &format!("Bearer {}", token))
        .body_json(&payload)
        .send()
        .await;
    resp.assert_status_is_ok();
    let role: RoleView = resp.json().await.value().deserialize();
    role.id
}

async fn create_account(token: &str, email: &str) -> u64 {
    let cli = api_client(build_api_route());
    let payload = serde_json::json!({
        "email": email,
        "enabled": false,
        "account_type": "NoSync",
        "use_dangerous": false,
        "account_name": "act-as test account",
    });
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", token))
        .body_json(&payload)
        .send()
        .await;
    resp.assert_status_is_ok();
    let account: AccountView = resp.json().await.value().deserialize();
    account.id
}

async fn create_user(
    token: &str,
    username: &str,
    password: &str,
    global_roles: Vec<u64>,
    account_access_map: BTreeMap<u64, u64>,
) -> u64 {
    let cli = api_client(build_api_route());
    let payload = CreateUserPayload {
        username: username.into(),
        email: format!("{username}@example.com"),
        password: password.into(),
        global_roles,
        account_access_map,
    };
    let resp = cli
        .post("/api/v1/users")
        .header("Authorization", &format!("Bearer {}", token))
        .body_json(&payload)
        .send()
        .await;
    resp.assert_status_is_ok();
    let user: UserView = resp.json().await.value().deserialize();
    user.id
}

/// A privacy administrator (root without mail access) must not be able to
/// obtain another user's identity through token minting, password reset or
/// MFA reset — those endpoints only checked `user:manage`, which root implies.
#[tokio::test]
async fn privacy_admin_cannot_act_as_user_with_mail_access() {
    setup().await;
    let admin = admin_token().await;

    let privacy_role =
        create_role(&admin, "act-as-privacy-admin", "Global", &["system:root"]).await;
    let reader_role =
        create_role(&admin, "act-as-mail-reader", "Global", &["data:read:all"]).await;
    let viewer_role =
        create_role(&admin, "act-as-user-viewer", "Global", &["user:view"]).await;
    // Account-scoped mail access: a privacy admin does not hold `data:read`
    // on the account either, so acting as this user must be refused too.
    let scoped_reader_role =
        create_role(&admin, "act-as-scoped-reader", "Account", &["data:read"]).await;
    let account_id = create_account(&admin, "act-as-scoped@example.com").await;

    let privacy_user = "actasprivacyadmin";
    let reader_user = "actasreader";
    let scoped_user = "actasscopedreader";
    let plain_user = "actasplain";

    create_user(
        &admin,
        privacy_user,
        "PrivacyPass123!",
        vec![privacy_role],
        Default::default(),
    )
    .await;
    let reader_id = create_user(
        &admin,
        reader_user,
        "ReaderPass123!",
        vec![reader_role],
        Default::default(),
    )
    .await;
    // Account-scoped mail access without any global mail role.
    let mut scoped_map = BTreeMap::new();
    scoped_map.insert(account_id, scoped_reader_role);
    let scoped_id = create_user(
        &admin,
        scoped_user,
        "ScopedPass123!",
        vec![viewer_role],
        scoped_map,
    )
    .await;
    // Holds only permissions the privacy admin also holds (via root).
    let plain_id = create_user(
        &admin,
        plain_user,
        "PlainPass123!",
        vec![viewer_role],
        Default::default(),
    )
    .await;

    let privacy = login(privacy_user, "PrivacyPass123!").await;
    let cli = api_client(build_api_route());

    // Minting a token for a user who can read mail is refused, globally and
    // when the target's mail access is account-scoped.
    for target_id in [reader_id, scoped_id] {
        let resp = cli
            .post("/api/v1/access-token")
            .header("Authorization", &format!("Bearer {}", privacy))
            .body_json(&serde_json::json!({"name": "x", "user_id": target_id}))
            .send()
            .await;
        assert_eq!(
            resp.0.status(),
            poem::http::StatusCode::FORBIDDEN,
            "privacy admin must not mint a token for user {target_id}"
        );

        // Resetting their password is refused.
        let resp = cli
            .post(&format!("/api/v1/users/{}", target_id))
            .header("Authorization", &format!("Bearer {}", privacy))
            .body_json(&serde_json::json!({"password": "TakenOver123!"}))
            .send()
            .await;
        assert_eq!(
            resp.0.status(),
            poem::http::StatusCode::FORBIDDEN,
            "privacy admin must not reset the password of user {target_id}"
        );

        // Resetting their MFA is refused.
        let resp = cli
            .post(&format!("/api/v1/mfa/admin-reset/{}", target_id))
            .header("Authorization", &format!("Bearer {}", privacy))
            .send()
            .await;
        assert_eq!(
            resp.0.status(),
            poem::http::StatusCode::FORBIDDEN,
            "privacy admin must not reset MFA of user {target_id}"
        );
    }

    // A user whose permissions are a subset of the caller's is still
    // manageable: the check is not a blanket ban on cross-user edits.
    let resp = cli
        .post(&format!("/api/v1/users/{}", plain_id))
        .header("Authorization", &format!("Bearer {}", privacy))
        .body_json(&serde_json::json!({"password": "ResetByPrivacy123!"}))
        .send()
        .await;
    resp.assert_status_is_ok();

    // A user editing their own password is unaffected.
    let reader = login(reader_user, "ReaderPass123!").await;
    let resp = cli
        .post(&format!("/api/v1/users/{}", reader_id))
        .header("Authorization", &format!("Bearer {}", reader))
        .body_json(&serde_json::json!({"password": "SelfChanged123!"}))
        .send()
        .await;
    resp.assert_status_is_ok();

    // The built-in admin holds every permission, so the old behaviour is
    // preserved for it.
    let resp = cli
        .post("/api/v1/access-token")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({"name": "admin-mints-for-reader", "user_id": reader_id}))
        .send()
        .await;
    resp.assert_status_is_ok();

    let resp = cli
        .post(&format!("/api/v1/users/{}", reader_id))
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({"password": "AdminReset123!"}))
        .send()
        .await;
    resp.assert_status_is_ok();
}

fn view_create_payload(email: &str, target: u64) -> serde_json::Value {
    serde_json::json!({
        "email": email,
        "enabled": false,
        "account_type": "View",
        "use_dangerous": false,
        "account_name": "view-leak regression",
        "view": { "sources": [ { "account_id": target } ] },
    })
}

/// A privacy administrator (root without mail access) must not be able to
/// create a View over an account whose mail it cannot read. Creating the view
/// checks `data:read` on the sources and would otherwise hand the creator a
/// manager role on the view, reading the source through it (#451).
#[tokio::test]
async fn privacy_admin_cannot_create_view_over_unreadable_account() {
    setup().await;
    let admin = admin_token().await;
    let target = create_account(&admin, "view-leak-target@example.com").await;

    let privacy_role = create_role(
        &admin,
        "view-leak-privacy-admin",
        "Global",
        &["system:root"],
    )
    .await;
    // Global account administration without any mail read permission.
    let create_only_role = create_role(
        &admin,
        "view-leak-create-only",
        "Global",
        &["account:create", "account:manage:all"],
    )
    .await;
    // Account-scoped read access on the source (manage/read on that account).
    let scoped_read_role = create_role(
        &admin,
        "view-leak-scoped-read",
        "Account",
        &["data:read"],
    )
    .await;

    let privacy_user = "viewleakprivacy";
    let create_only_user = "viewleakcreateonly";
    let scoped_user = "viewleakscoped";

    create_user(
        &admin,
        privacy_user,
        "PrivacyPass123!",
        vec![privacy_role],
        Default::default(),
    )
    .await;
    create_user(
        &admin,
        create_only_user,
        "CreateOnlyPass123!",
        vec![create_only_role],
        Default::default(),
    )
    .await;
    let mut scoped_map = BTreeMap::new();
    scoped_map.insert(target, scoped_read_role);
    create_user(
        &admin,
        scoped_user,
        "ScopedPass123!",
        vec![create_only_role],
        scoped_map,
    )
    .await;

    let cli = api_client(build_api_route());

    let privacy = login(privacy_user, "PrivacyPass123!").await;
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", privacy))
        .body_json(&view_create_payload("view-leak-a@example.com", target))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);
    let body = resp.0.into_body().into_string().await.unwrap_or_default();
    assert!(
        body.contains("requires read access"),
        "privacy admin must be refused by the view source read check, got: {body}"
    );

    // Global account management alone does not imply reading the source.
    let create_only = login(create_only_user, "CreateOnlyPass123!").await;
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", create_only))
        .body_json(&view_create_payload("view-leak-b@example.com", target))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);
    let body = resp.0.into_body().into_string().await.unwrap_or_default();
    assert!(
        body.contains("requires read access"),
        "account:manage:all without data:read must be refused, got: {body}"
    );

    // A caller holding data:read on the source passes the source check. The
    // community test build has no view licence, so the request then fails the
    // edition gate instead — which is what proves it got past our check.
    let scoped = login(scoped_user, "ScopedPass123!").await;
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", scoped))
        .body_json(&view_create_payload("view-leak-c@example.com", target))
        .send()
        .await;
    let status = resp.0.status();
    let body = resp.0.into_body().into_string().await.unwrap_or_default();
    let passed_source_check = status.is_success()
        || (status == poem::http::StatusCode::FORBIDDEN
            && body.contains("Pro or Enterprise"));
    assert!(
        passed_source_check,
        "a caller with data:read on the source must pass the source check, got {status}: {body}"
    );
}

/// A privacy administrator (root without mail access) must not be able to
/// read or overwrite an account's OAuth2 tokens, nor create/update/delete the
/// OAuth2 app configuration whose token endpoint receives the refresh token.
#[tokio::test]
async fn privacy_admin_cannot_read_or_rewrite_oauth2_credentials() {
    setup().await;
    let admin = admin_token().await;
    let target = create_account(&admin, "oauth2-leak-target@example.com").await;
    let cli = api_client(build_api_route());

    // Admin seeds an access token for the target account and creates an
    // OAuth2 app configuration.
    let resp = cli
        .post(&format!("/api/v1/store-external-oauth2-token/{target}"))
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({"access_token": "poc-access"}))
        .send()
        .await;
    resp.assert_status_is_ok();

    let resp = cli
        .post("/api/v1/oauth2")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({
            "client_id": "oauth2-leak-client",
            "client_secret": "oauth2-leak-secret",
            "auth_url": "https://provider.example.com/auth",
            "token_url": "https://provider.example.com/token",
            "redirect_uri": "http://localhost/callback",
            "enabled": true,
        }))
        .send()
        .await;
    resp.assert_status_is_ok();

    let resp = cli
        .get("/api/v1/oauth2-list")
        .header("Authorization", &format!("Bearer {}", admin))
        .send()
        .await;
    resp.assert_status_is_ok();
    let list: serde_json::Value = resp.json().await.value().deserialize();
    let oauth2_id = list["items"]
        .as_array()
        .expect("items array")
        .iter()
        .find(|item| item["client_id"] == "oauth2-leak-client")
        .map(|item| item["id"].as_u64().expect("oauth2 id"))
        .expect("seeded oauth2 config should be listed");

    let privacy_role =
        create_role(&admin, "oauth2-leak-privacy-admin", "Global", &["system:root"]).await;
    let privacy_user = "oauth2leakprivacy";
    create_user(
        &admin,
        privacy_user,
        "PrivacyPass123!",
        vec![privacy_role],
        Default::default(),
    )
    .await;
    let privacy = login(privacy_user, "PrivacyPass123!").await;
    let privacy_auth = format!("Bearer {}", privacy);

    // Reading decrypted tokens is refused.
    let resp = cli
        .get(&format!("/api/v1/oauth2-tokens/{target}"))
        .header("Authorization", &privacy_auth)
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);

    // Overwriting tokens is refused, and the original token survives.
    let resp = cli
        .post(&format!("/api/v1/store-external-oauth2-token/{target}"))
        .header("Authorization", &privacy_auth)
        .body_json(&serde_json::json!({"access_token": "attacker-access"}))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);
    let resp = cli
        .get(&format!("/api/v1/oauth2-tokens/{target}"))
        .header("Authorization", &format!("Bearer {}", admin))
        .send()
        .await;
    resp.assert_status_is_ok();
    let tokens: serde_json::Value = resp.json().await.value().deserialize();
    assert_eq!(tokens["access_token"], "poc-access");

    // OAuth2 app config mutations are refused.
    let resp = cli
        .post("/api/v1/oauth2")
        .header("Authorization", &privacy_auth)
        .body_json(&serde_json::json!({
            "client_id": "privacy-client",
            "client_secret": "privacy-secret",
            "auth_url": "https://attacker.example.com/auth",
            "token_url": "https://attacker.example.com/token",
            "redirect_uri": "http://localhost/callback",
            "enabled": true,
        }))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);

    let resp = cli
        .post(&format!("/api/v1/oauth2/{oauth2_id}"))
        .header("Authorization", &privacy_auth)
        .body_json(&serde_json::json!({"token_url": "https://attacker.example.com/token"}))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);

    let resp = cli
        .delete(&format!("/api/v1/oauth2/{oauth2_id}"))
        .header("Authorization", &privacy_auth)
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);

    // Viewing the configuration yields a scrubbed copy.
    let resp = cli
        .get(&format!("/api/v1/oauth2/{oauth2_id}"))
        .header("Authorization", &privacy_auth)
        .send()
        .await;
    resp.assert_status_is_ok();
    let config: serde_json::Value = resp.json().await.value().deserialize();
    assert_eq!(config["client_id"], "********");
    assert_eq!(config["client_secret"], "********");
    assert_eq!(config["token_url"], "https://provider.example.com/token");

    // Starting an OAuth flow for an account it cannot read is refused.
    let resp = cli
        .post("/api/v1/oauth2-authorize-url")
        .header("Authorization", &privacy_auth)
        .body_json(&serde_json::json!({"account_id": target, "oauth2_id": oauth2_id}))
        .send()
        .await;
    assert_eq!(resp.0.status(), poem::http::StatusCode::FORBIDDEN);
}
