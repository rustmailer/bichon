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

/// Changing an account's IMAP connection settings can redirect the stored
/// mailbox credentials to another server on the next sync. A global
/// `account:manage:all` holder without `data:read` must not be able to do it.
#[tokio::test]
async fn imap_connection_change_requires_data_read() {
    setup().await;
    let admin = admin_token().await;
    let cli = api_client(build_api_route());

    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({
            "email": "acctsec-imap@example.com",
            "enabled": false,
            "account_type": "IMAP",
            "use_dangerous": false,
            "download_interval_min": 60,
            "imap": {
                "host": "127.0.0.1",
                "port": 1,
                "encryption": "Ssl",
                "auth": { "auth_type": "Password", "password": "mailbox-secret" },
                "use_proxy": null
            }
        }))
        .send()
        .await;
    resp.assert_status_is_ok();
    let account: AccountView = resp.json().await.value().deserialize();
    let account_id = account.id;

    let manager_role = create_role(
        &admin,
        "acctsec-imap-manager",
        "Global",
        &["account:manage:all"],
    )
    .await;
    create_user(
        &admin,
        "acctsecimapmgr",
        "ManagerPass123!",
        vec![manager_role],
        Default::default(),
    )
    .await;
    let manager = login("acctsecimapmgr", "ManagerPass123!").await;

    // Redirecting the IMAP host while keeping the stored password is refused.
    let resp = cli
        .post(&format!("/api/v1/account/{}", account_id))
        .header("Authorization", &format!("Bearer {}", manager))
        .body_json(&serde_json::json!({
            "imap": {
                "host": "attacker.example",
                "port": 993,
                "encryption": "Ssl",
                "auth": { "auth_type": "Password", "password": null },
                "use_proxy": null
            }
        }))
        .send()
        .await;
    assert_eq!(
        resp.0.status().as_u16(),
        403,
        "changing IMAP connection settings without data:read must be forbidden"
    );

    // The stored configuration is untouched.
    let resp = cli
        .get(&format!("/api/v1/account/{}", account_id))
        .header("Authorization", &format!("Bearer {}", admin))
        .send()
        .await;
    resp.assert_status_is_ok();
    let body: serde_json::Value = resp.json().await.value().deserialize();
    assert_eq!(body["imap"]["host"], serde_json::json!("127.0.0.1"));

    // Non-connection settings remain manageable without data:read.
    let resp = cli
        .post(&format!("/api/v1/account/{}", account_id))
        .header("Authorization", &format!("Bearer {}", manager))
        .body_json(&serde_json::json!({ "account_name": "renamed by manager" }))
        .send()
        .await;
    resp.assert_status_is_ok();

    // A caller who can read the mail may still change the connection.
    let resp = cli
        .post(&format!("/api/v1/account/{}", account_id))
        .header("Authorization", &format!("Bearer {}", admin))
        .body_json(&serde_json::json!({
            "imap": {
                "host": "imap2.example.com",
                "port": 993,
                "encryption": "Ssl",
                "auth": { "auth_type": "Password", "password": null },
                "use_proxy": null
            }
        }))
        .send()
        .await;
    resp.assert_status_is_ok();
}

/// `GET /api/v1/accounts` must only list accounts whose details the caller may
/// read. An account-scoped role without `account:read_details` (for example an
/// ingest-only role) must not see the account's settings.
#[tokio::test]
async fn account_list_requires_read_details_permission() {
    setup().await;
    let admin = admin_token().await;
    let cli = api_client(build_api_route());

    let account_id = create_nosync_account(&admin, "acctsec-list@example.com").await;

    let ingest_role = create_role(
        &admin,
        "acctsec-list-ingest",
        "Account",
        &["data:import:batch"],
    )
    .await;
    let reader_role = create_role(
        &admin,
        "acctsec-list-reader",
        "Account",
        &["account:read_details"],
    )
    .await;

    create_user(
        &admin,
        "acctseclistingest",
        "IngestPass123!",
        vec![100_200_000_000_000],
        BTreeMap::from([(account_id, ingest_role)]),
    )
    .await;
    create_user(
        &admin,
        "acctseclistreader",
        "ReaderPass123!",
        vec![100_200_000_000_000],
        BTreeMap::from([(account_id, reader_role)]),
    )
    .await;

    let ingest = login("acctseclistingest", "IngestPass123!").await;
    let resp = cli
        .get("/api/v1/accounts?page=1&page_size=100")
        .header("Authorization", &format!("Bearer {}", ingest))
        .send()
        .await;
    resp.assert_status_is_ok();
    let body: serde_json::Value = resp.json().await.value().deserialize();
    let ids: Vec<u64> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert!(
        !ids.contains(&account_id),
        "an ingest-only role must not see account settings in /accounts"
    );

    let reader = login("acctseclistreader", "ReaderPass123!").await;
    let resp = cli
        .get("/api/v1/accounts?page=1&page_size=100")
        .header("Authorization", &format!("Bearer {}", reader))
        .send()
        .await;
    resp.assert_status_is_ok();
    let body: serde_json::Value = resp.json().await.value().deserialize();
    let ids: Vec<u64> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_u64())
        .collect();
    assert!(
        ids.contains(&account_id),
        "a role with account:read_details must still see the account"
    );
}
