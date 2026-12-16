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

//! Declared outbound connections for this build.
//!
//! The JSON is generated from `security/egress-allowlist.toml` by
//! `security/gen-egress.py` and embedded at compile time. It is public
//! information (no secrets, no operator data) so the endpoint is unauthenticated.

use poem::{handler, IntoResponse, Response};

const EGRESS_JSON: &str = include_str!("../../../../security/egress.json");

#[handler]
pub async fn get_security_egress() -> impl IntoResponse {
    Response::builder()
        .header(http::header::CONTENT_TYPE, "application/json")
        .header(http::header::CACHE_CONTROL, "no-cache")
        .body(EGRESS_JSON)
}
