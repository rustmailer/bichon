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

use crate::{
    error::{code::ErrorCode, BichonResult},
    raise_error,
};
//use poem_openapi::Object;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "web-api", derive(poem_openapi::Object))]
pub struct AccessTokenCreateRequest {
    /// An optional description of the token's purpose or usage.
    #[cfg_attr(feature = "web-api", oai(validator(max_length = "32")))]
    pub name: Option<String>,
    /// The expiration interval for this token, in hours.
    /// None means the token does not expire (this applies only to API tokens).
    pub expire_in: Option<u64>,
    /// The ID of the user for whom the token is being created.
    /// If not specified, the token will be created for the current authenticated user.
    /// Accessing this for another user typically requires `USER_MANAGE` permissions.
    pub user_id: Option<u64>,
    /// Restrict this token to the metrics endpoint (`GET /api/v1/metrics`).
    ///
    /// The token keeps the normal API-token lifecycle (expiry, revocation,
    /// last-access tracking), but every other endpoint rejects it. The owner
    /// must hold the `system:metrics` permission, otherwise creation fails.
    /// Defaults to `false` for backward compatibility.
    #[serde(default)]
    #[cfg_attr(feature = "web-api", oai(default))]
    pub metrics_only: bool,
}

/// Request to create a scoped MCP connection token via the Pro AI-access API.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct McpTokenCreateRequest {
    /// Optional human label shown in the connections list.
    pub name: Option<String>,
    /// Expiry in hours from now. `None` = no expiry.
    pub expire_in: Option<u64>,
    /// What this connection may read (intersected with the owner's RBAC).
    pub policy: crate::token::McpPolicy,
}

impl McpTokenCreateRequest {
    pub fn validate(&self) -> BichonResult<()> {
        if let Some(expire_in) = self.expire_in {
            if expire_in == 0 {
                return Err(raise_error!(
                    "expire_in must be a positive duration in hours; zero is not allowed."
                        .into(),
                    ErrorCode::InvalidParameter
                ));
            }
        }
        if let Some(name) = &self.name {
            if name.chars().count() > 64 {
                return Err(raise_error!(
                    "name must be at most 64 characters.".into(),
                    ErrorCode::InvalidParameter
                ));
            }
        }
        self.policy.validate()
    }
}

impl AccessTokenCreateRequest {
    pub fn validate(&self) -> BichonResult<()> {
        if let Some(expire_in) = self.expire_in {
            if expire_in == 0 {
                return Err(raise_error!(
                    "expire_in must be a positive duration in hours; zero is not allowed.".into(),
                    ErrorCode::InvalidParameter
                ));
            }
        }
        Ok(())
    }
}
