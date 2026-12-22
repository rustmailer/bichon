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

#[cfg(feature = "desktop")]
use bichon_core::users::LoginResult;
#[cfg(not(feature = "desktop"))]
use bichon_core::ext::event_bus::{emit, Event};
#[cfg(not(feature = "desktop"))]
use bichon_core::token::AccessTokenModel;
#[cfg(not(feature = "desktop"))]
use bichon_core::users::UserModel;
#[cfg(not(feature = "desktop"))]
use bichon_core::utils::rate_limit::LOGIN_RATE_LIMITER_MANAGER;
#[cfg(not(feature = "desktop"))]
use super::too_many_requests;
#[cfg(not(feature = "desktop"))]
use crate::common::client_ip;
use poem::web::Json;
use poem::{handler, IntoResponse, Request, Response};
use serde::Deserialize;
#[cfg(not(feature = "desktop"))]
use tracing::error;

#[derive(Deserialize)]
pub struct LoginPayload {
    pub username: String,
    pub password: String,
}

/// Login endpoint
///
/// Accepts a plain text password and returns the `root_token`
/// on successful authentication.
#[handler]
pub async fn login(payload: Json<LoginPayload>, req: &Request) -> Response {
    // Desktop build: the only session issuer is the desktop app itself (it
    // mints the owner token and opens the WebUI with it). Password sign-in over
    // the loopback server is disabled so a browser — including one reusing
    // credentials/data from an older server data folder — cannot take over the
    // desktop session or replace its token.
    #[cfg(feature = "desktop")]
    {
        let _ = (&payload, req);
        let result = LoginResult {
            success: false,
            error_message: Some(
                "Password sign-in is disabled in Bichon Desktop. Please use the Bichon Desktop app window."
                    .to_string(),
            ),
            ..Default::default()
        };
        return match serde_json::to_string(&result) {
            Ok(body) => Response::builder()
                .status(http::StatusCode::OK)
                .content_type("application/json")
                .body(body)
                .into_response(),
            Err(_) => Response::builder()
                .status(http::StatusCode::INTERNAL_SERVER_ERROR)
                .body("Internal server error during response serialization.".to_string())
                .into_response(),
        };
    }
    #[cfg(not(feature = "desktop"))]
    {
    let login_username = payload.0.username.clone();

    let ip = client_ip::client_ip(req);
    if let Some(ip_addr) = &ip {
        if let Err(not_until) = LOGIN_RATE_LIMITER_MANAGER.check(&ip_addr.to_string()).await {
            return too_many_requests(not_until, "Too many login attempts.");
        }
    }

    match UserModel::authenticate_user(payload.0.username, payload.0.password) {
        Ok(result) => {
            // Audit: record the successful login (user + client IP).
            let username = result
                .access_token
                .as_deref()
                .and_then(|t| AccessTokenModel::resolve_user_from_token(t).ok())
                .map(|u| u.username)
                .unwrap_or(login_username);
            if let Some(ip) = ip {
                emit(Event::UserLoggedIn { user: username, ip });
            }
            match serde_json::to_string(&result) {
                Ok(json_string) => Response::builder()
                    .status(http::StatusCode::OK)
                    .content_type("application/json")
                    .body(json_string)
                    .into_response(),
                Err(_) => Response::builder()
                    .status(http::StatusCode::INTERNAL_SERVER_ERROR)
                    .body("Internal server error during response serialization.")
                    .into_response(),
            }
        }
        Err(e) => {
            error!("Authentication failed with system error: {:?}", e);
            Response::builder()
                .status(http::StatusCode::INTERNAL_SERVER_ERROR)
                .body("Authentication system failed.".to_string())
                .into_response()
        }
    }
    }
}
