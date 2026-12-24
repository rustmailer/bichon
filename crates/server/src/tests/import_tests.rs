//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! Regression tests for #448: an account manager (non-root) must be able to
//! open the Import page — load upload limits and list their own NoSync
//! accounts — without hitting the root-only system configuration endpoint.

use bichon_core::users::role::{DEFAULT_ACCOUNT_MANAGER_ROLE_ID, DEFAULT_MEMBER_ROLE_ID};
use poem::http::StatusCode;
use poem::test::TestClient;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
struct CreateUserPayload {
    username: String,
    email: String,
    password: String,
    global_roles: Vec<u64>,
    account_access_map: BTreeMap<u64, u64>,
}

#[derive(Debug, Deserialize)]
struct AccountItem {
    id: u64,
}

#[derive(Debug, Deserialize)]
struct DataPage {
    items: Vec<AccountItem>,
}

#[derive(Debug, Deserialize)]
struct ImportLimits {
    web_mbox_upload_limit_mb: u64,
    web_pst_upload_limit_mb: u64,
}

async fn login(username: &str, password: &str) -> String {
    let login_route =
        poem::Route::new().at("/api/login", poem::post(crate::rest::public::login::login));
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

async fn create_account(token: &str, email: &str) -> u64 {
    let cli = api_client(build_api_route());
    let payload = serde_json::json!({
        "email": email,
        "enabled": true,
        "account_type": "NoSync",
        "use_dangerous": false,
        "account_name": "import test account",
    });
    let resp = cli
        .post("/api/v1/account")
        .header("Authorization", &format!("Bearer {}", token))
        .body_json(&payload)
        .send()
        .await;
    resp.assert_status_is_ok();
    let account: AccountItem = resp.json().await.value().deserialize();
    account.id
}

async fn create_user(
    token: &str,
    username: &str,
    password: &str,
    global_roles: Vec<u64>,
    account_access_map: BTreeMap<u64, u64>,
) {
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
}

#[tokio::test]
async fn account_manager_reads_import_limits_without_root() {
    setup().await;
    let admin = admin_token().await;

    let assigned = create_account(&admin, "import-mgr-assigned@example.com").await;
    let other = create_account(&admin, "import-mgr-other@example.com").await;

    let mut map = BTreeMap::new();
    map.insert(assigned, DEFAULT_ACCOUNT_MANAGER_ROLE_ID);
    create_user(
        &admin,
        "importmgr",
        "ImportMgrPass123!",
        vec![DEFAULT_MEMBER_ROLE_ID],
        map,
    )
    .await;

    let token = login("importmgr", "ImportMgrPass123!").await;
    let cli = api_client(build_api_route());

    // The old Import page called /system-configurations, which is root-only.
    let resp = cli
        .get("/api/v1/system-configurations")
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await;
    resp.assert_status(StatusCode::FORBIDDEN);

    // The dedicated import-limits endpoint must work for an account manager.
    let resp = cli
        .get("/api/v1/import-limits")
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await;
    resp.assert_status_is_ok();
    let limits: ImportLimits = resp.json().await.value().deserialize();
    assert!(limits.web_mbox_upload_limit_mb > 0);
    assert!(limits.web_pst_upload_limit_mb > 0);

    // The account list is scoped to authorized accounts only.
    let resp = cli
        .get("/api/v1/accounts?desc=true")
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await;
    resp.assert_status_is_ok();
    let page: DataPage = resp.json().await.value().deserialize();
    let ids: Vec<u64> = page.items.iter().map(|a| a.id).collect();
    assert!(ids.contains(&assigned), "assigned account must be listed");
    assert!(!ids.contains(&other), "unassigned account must not be listed");
}
