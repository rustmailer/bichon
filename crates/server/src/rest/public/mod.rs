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


use governor::clock::{Clock, QuantaClock, QuantaInstant};
use governor::NotUntil;
use poem::{IntoResponse, Response};

/// The `429` shared by the login-family endpoints (password, MFA, forced
/// password change).
///
/// `Retry-After` tells the WebUI how long the wait is; without it the login
/// form could only show Axios' bare "Request failed with status code 429".
pub(crate) fn too_many_requests(
    not_until: NotUntil<QuantaInstant>,
    message: &str,
) -> Response {
    let wait = not_until.wait_time_from(QuantaClock::default().now());
    let retry_after = wait.as_secs().max(1);
    Response::builder()
        .status(http::StatusCode::TOO_MANY_REQUESTS)
        .header("Retry-After", retry_after.to_string())
        .body(format!("{message} Try again in {retry_after} seconds."))
        .into_response()
}

#[cfg(feature = "desktop")]
pub mod desktop_license;
pub mod features;
pub mod login;
pub mod logout;
pub mod mfa;
pub mod oauth2;
pub mod password;
pub mod status;
