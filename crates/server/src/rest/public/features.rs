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

use poem::{handler, web::Json, IntoResponse};
use serde::Serialize;

#[derive(Serialize)]
struct FeaturesResponse {
    edition: &'static str,
    version: String,
    /// Community always checks for updates, so this is always `true` here.
    /// The field exists so the WebUI can use one `/features` shape across
    /// editions; Pro/Enterprise can turn the check off in Settings.
    check_updates: bool,
    /// True only in the embedded desktop build (Cargo feature `desktop`).
    /// Omitted when false so the regular server's response is unchanged.
    #[serde(skip_serializing_if = "is_false")]
    desktop: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[handler]
pub async fn get_features() -> impl IntoResponse {
    Json(FeaturesResponse {
        edition: "community",
        version: env!("CARGO_PKG_VERSION").to_string(),
        check_updates: bichon_core::version::updates_enabled(),
        desktop: cfg!(feature = "desktop"),
    })
}
