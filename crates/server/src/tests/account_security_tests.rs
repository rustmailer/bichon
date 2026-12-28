//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project

use std::collections::{BTreeMap, BTreeSet};

use bichon_core::account::migration::{AccountModel, AccountType};
use bichon_core::account::payload::AccountCreateRequest;
use bichon_core::database::manager::DB_MANAGER;
use bichon_core::database::{delete_impl, insert_impl};
use poem::test::TestClient;
use serde::{Deserialize, Serialize};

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

#[allow(dead_code)]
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

#[allow(dead_code)]
async fn create_role(token: &str, name: &str, role_type: &str, permissions: &[&str]) -> u64 {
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

#[allow(dead_code)]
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

async fn create_nosync_account(token: &str, email: &str) -> u64 {
    let cli = api_client(build_api_route());
    let payload = serde_json::json!({
        "email": email,
        "enabled": false,
        "account_type": "NoSync",
        "use_dangerous": false,
        "account_name": "account security test",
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

/// Two local accounts must not share an email address: SMTP delivery resolves
/// a recipient by address, so a duplicate could shadow the real mailbox.
#[tokio::test]
async fn duplicate_account_email_is_rejected() {
    setup().await;
    let admin = admin_token().await;
    let cli = api_client(build_api_route());

    let email = "acctsec-dup@example.com";
    let first = create_nosync_account(&admin, email).await;

    // Creating a second non-view account with the same address (any case) fails.
    let payload = serde_json::json!({
        "email": "ACCTSEC-DUP@example.com",
        "enabled": false,
        "account_type": "NoSync",
        "use_dangerous": false,
    });
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&payload)
        .send()
        .await;
    assert_eq!(
        resp.0.status().as_u16(),
        409,
        "a duplicate local account email must be rejected"
    );

    // Changing another account's email to the taken address fails too.
    let other = create_nosync_account(&admin, "acctsec-dup-other@example.com").await;
    let resp = cli
        .post(&format!("/api/v1/account/{}", other))
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({ "email": email }))
        .send()
        .await;
    assert_eq!(
        resp.0.status().as_u16(),
        409,
        "renaming an account to a taken email must be rejected"
    );

    // Keeping its own address (even with different case) is still allowed.
    let resp = cli
        .post(&format!("/api/v1/account/{}", other))
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({ "email": "ACCTSEC-DUP-OTHER@example.com" }))
        .send()
        .await;
    resp.assert_status_is_ok();

    // Legacy duplicates that bypassed creation (direct DB rows) fail closed on
    // delivery lookup instead of picking whichever id sorts first.
    let legacy_email = "acctsec-legacy-dup@example.com";
    let mut ids = Vec::new();
    for user_id in [1u64, 2u64] {
        let account = AccountModel::new(
            user_id,
            AccountCreateRequest {
                email: legacy_email.to_string(),
                enabled: false,
                account_type: AccountType::NoSync,
                ..Default::default()
            },
        )
        .unwrap();
        ids.push(account.id);
        insert_impl(DB_MANAGER.db(), account).unwrap();
    }
    assert!(
        AccountModel::find_by_email(legacy_email).is_err(),
        "ambiguous delivery targets must fail closed"
    );
    for id in ids {
        let _ = delete_impl::<AccountModel>(DB_MANAGER.db(), &id.to_string());
    }
    let _ = first;
}
