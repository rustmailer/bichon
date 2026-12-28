//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project

use std::collections::HashSet;

use poem::http::header;
use poem::test::TestClient;
use poem::{get, handler, Endpoint, EndpointExt, Route};

use crate::rest::cors::{cors_middleware, SameOriginPassthrough};

#[handler]
async fn ok() -> &'static str {
    "ok"
}

fn app(origins: Option<&[&str]>) -> impl Endpoint {
    let origins: Option<HashSet<String>> =
        origins.map(|list| list.iter().map(|o| (*o).to_string()).collect());
    Route::new()
        .at("/", get(ok))
        .with(cors_middleware(origins, 86400))
        .with(SameOriginPassthrough::new("http://localhost:15630"))
}

const BACKEND: &str = "localhost:15630";

#[tokio::test]
async fn no_configured_origins_denies_cross_origin_and_allows_same_origin() {
    let cli = TestClient::new(app(None));

    // Cross-origin: rejected outright, no CORS headers.
    cli.get("/")
        .header(header::ORIGIN, "https://evil.example")
        .header(header::HOST, BACKEND)
        .send()
        .await
        .assert_status(http::StatusCode::FORBIDDEN);

    // Same-origin: browser sends Origin on non-GET requests; it must pass and
    // needs no CORS headers.
    let resp = cli
        .get("/")
        .header(header::ORIGIN, "http://localhost:15630")
        .header(header::HOST, BACKEND)
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header_is_not_exist(header::ACCESS_CONTROL_ALLOW_ORIGIN);

    // No Origin at all (plain same-origin GET, curl): untouched.
    cli.get("/").send().await.assert_status_is_ok();
}

#[tokio::test]
async fn configured_origin_is_allowed_with_credentials() {
    let cli = TestClient::new(app(Some(&["https://app.example"])));

    let resp = cli
        .get("/")
        .header(header::ORIGIN, "https://app.example")
        .header(header::HOST, BACKEND)
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "https://app.example");
    resp.assert_header(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, "true");
    resp.assert_header(header::VARY, "Origin");
}

#[tokio::test]
async fn unlisted_origin_is_denied_even_with_a_list() {
    let cli = TestClient::new(app(Some(&["https://app.example"])));
    cli.get("/")
        .header(header::ORIGIN, "https://evil.example")
        .header(header::HOST, BACKEND)
        .send()
        .await
        .assert_status(http::StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn same_origin_is_not_reflected_and_needs_no_list_entry() {
    let cli = TestClient::new(app(Some(&["https://app.example"])));
    let resp = cli
        .get("/")
        .header(header::ORIGIN, "http://localhost:15630")
        .header(header::HOST, BACKEND)
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header_is_not_exist(header::ACCESS_CONTROL_ALLOW_ORIGIN);
}

/// The Vite dev server runs on a loopback origin with a different port. Debug
/// builds accept it without a `BICHON_CORS_ORIGINS` entry; release builds do
/// not, and a remote page cannot forge a loopback `Origin`.
#[cfg(debug_assertions)]
#[tokio::test]
async fn debug_build_allows_the_vite_dev_origin() {
    let cli = TestClient::new(app(None));
    let resp = cli
        .get("/")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::HOST, BACKEND)
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "http://localhost:5173");
}

#[tokio::test]
async fn forwarded_host_is_recognised_as_same_origin() {
    let cli = TestClient::new(app(None));
    let resp = cli
        .get("/")
        .header(header::ORIGIN, "https://archive.example.com")
        .header(header::HOST, "10.0.0.5:15630")
        .header("x-forwarded-host", "archive.example.com")
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header_is_not_exist(header::ACCESS_CONTROL_ALLOW_ORIGIN);
}

/// Docker reverse proxies commonly rewrite `Host` to the upstream container
/// name (nginx `proxy_pass` without `proxy_set_header Host $host`). The
/// browser-computed Fetch Metadata header still proves the request is
/// same-origin, so the WebUI works with no `BICHON_CORS_ORIGINS` entry.
#[tokio::test]
async fn rewritten_host_with_same_origin_fetch_metadata_is_allowed() {
    let cli = TestClient::new(app(None));
    let resp = cli
        .get("/")
        .header(header::ORIGIN, "https://archive.example.com")
        .header(header::HOST, "bichon:15630")
        .header("sec-fetch-site", "same-origin")
        .send()
        .await;
    resp.assert_status_is_ok();
    resp.assert_header_is_not_exist(header::ACCESS_CONTROL_ALLOW_ORIGIN);

    // A cross-site request with the same rewritten Host is still rejected.
    cli.get("/")
        .header(header::ORIGIN, "https://evil.example")
        .header(header::HOST, "bichon:15630")
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .assert_status(http::StatusCode::FORBIDDEN);
}
