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

use bichon_core::account::migration::AccountModel;
use bichon_core::common::paginated::DataPage;
use bichon_core::error::code::ErrorCode;

use crate::common::auth::WrappedContext;
use crate::rest::api::ApiTags;
use crate::rest::ApiResult;
use bichon_core::ext::event_bus::{emit, Event};
use bichon_core::oauth2::entity::{OAuth2, OAuth2CreateRequest, OAuth2UpdateRequest};
use bichon_core::oauth2::flow::{AuthorizeUrlRequest, OAuth2Flow};
use bichon_core::oauth2::token::{ExternalOAuth2Request, OAuth2AccessToken};
use bichon_core::raise_error;
use bichon_core::users::permissions::Permission;
use poem_openapi::param::{Path, Query};
use poem_openapi::payload::{Json, PlainText};
use poem_openapi::OpenApi;

pub struct OAuth2Api;

#[OpenApi(prefix_path = "/api/v1", tag = "ApiTags::OAuth2")]
impl OAuth2Api {
    /// Retrieves the OAuth2 configuration for a specified id.
    ///
    /// Open to any authenticated caller; callers without `data:read:all` only
    /// receive masked records (the client secret is redacted).
    /// This endpoint fetches the OAuth2 configuration identified by the given id.
    #[oai(
        path = "/oauth2/:id",
        method = "get",
        operation_id = "get_oauth2_config"
    )]
    async fn get_oauth2_config(
        &self,
        /// The id of the OAuth2 configuration to retrieve
        id: Path<u64>,
        context: WrappedContext,
    ) -> ApiResult<Json<OAuth2>> {
        let id = id.0;
        let mut oauth2 = OAuth2::get(id)?.ok_or_else(|| {
            raise_error!(
                format!("OAuth2 configuration id='{id}' not found"),
                ErrorCode::ResourceNotFound
            )
        })?;
        // The full config is only for callers who can read mail: a privacy
        // administrator (root without mail access) must not see the client
        // secret or provider endpoints it could tamper with (#451).
        if context.has_permission(None, Permission::DATA_READ_ALL) {
            return Ok(Json(oauth2));
        }
        oauth2.scrub_sensitive_fields();
        Ok(Json(oauth2))
    }

    /// Deletes an OAuth2 configuration by name.
    ///
    /// Requires root privileges.
    /// This endpoint removes the OAuth2 configuration identified by the specified name.
    #[oai(
        path = "/oauth2/:id",
        method = "delete",
        operation_id = "remove_oauth2_config"
    )]
    async fn remove_oauth2_config(
        &self,
        /// The name of the OAuth2 configuration to retrieve
        id: Path<u64>,
        context: WrappedContext,
    ) -> ApiResult<()> {
        context.require_permission(None, Permission::ROOT)?;
        context.require_permission(None, Permission::DATA_READ_ALL)?;
        let id = id.0;
        let name = OAuth2::get(id)?
            .map(|o| o.description.unwrap_or_default())
            .unwrap_or_else(|| format!("oauth2-{id}"));
        OAuth2::delete(id)?;
        emit(Event::OAuth2ConfigRemoved {
            user: context.user.username.clone(),
            oauth2_id: id,
            name,
        });
        Ok(())
    }

    /// Creates a new OAuth2 configuration.
    ///
    /// Requires root privileges.
    /// This endpoint creates a new OAuth2 configuration based on the provided request data.
    #[oai(
        path = "/oauth2",
        method = "post",
        operation_id = "create_oauth2_config"
    )]
    async fn create_oauth2_config(
        &self,
        /// A JSON payload containing the details for the new OAuth2 configuration
        request: Json<OAuth2CreateRequest>,
        context: WrappedContext,
    ) -> ApiResult<()> {
        context.require_permission(None, Permission::ROOT)?;
        // OAuth2 configs drive token exchange for mail accounts: editing the
        // token endpoint would send a victim account's refresh token to the
        // attacker. Require explicit mail-read access on top of root (#451).
        context.require_permission(None, Permission::DATA_READ_ALL)?;
        let name = request.0.description.clone().unwrap_or_default();
        let entity = OAuth2::new(request.0)?;
        let id = entity.id;
        entity.save()?;
        emit(Event::OAuth2ConfigCreated {
            user: context.user.username.clone(),
            oauth2_id: id,
            name,
            client_type: entity.client_type,
        });
        Ok(())
    }

    /// Updates an existing OAuth2 configuration.
    ///
    /// Requires root privileges.
    /// This endpoint updates the OAuth2 configuration identified by the specified name
    #[oai(
        path = "/oauth2/:id",
        method = "post",
        operation_id = "update_oauth2_config"
    )]
    async fn update_oauth2_config(
        &self,
        /// The name of the OAuth2 configuration to update
        id: Path<u64>,
        /// A JSON payload containing the updated configuration details
        payload: Json<OAuth2UpdateRequest>,
        context: WrappedContext,
    ) -> ApiResult<()> {
        context.require_permission(None, Permission::ROOT)?;
        context.require_permission(None, Permission::DATA_READ_ALL)?;
        let id = id.0;
        let name = OAuth2::get(id)?
            .map(|o| o.description.unwrap_or_default())
            .unwrap_or_else(|| format!("oauth2-{id}"));
        let updated = OAuth2::update(id, payload.0)?;
        emit(Event::OAuth2ConfigUpdated {
            user: context.user.username.clone(),
            oauth2_id: id,
            name,
            client_type: updated.client_type,
        });
        Ok(())
    }

    /// Lists OAuth2 configurations with pagination and sorting options.
    ///
    /// This endpoint retrieves a paginated list of OAuth2 configurations, allowing for
    /// optional pagination and sorting parameters. It is open to any authenticated
    /// caller so account managers can pick a provider to authorize; callers without
    /// `data:read:all` only receive masked records (the client secret is redacted).
    #[oai(
        path = "/oauth2-list",
        method = "get",
        operation_id = "list_oauth2_config"
    )]
    async fn list_oauth2_config(
        &self,
        /// Optional. The page number to retrieve (starting from 1).
        page: Query<Option<u64>>,
        /// Optional. The number of items per page.
        page_size: Query<Option<u64>>,
        /// Optional. Whether to sort the list in descending order.
        desc: Query<Option<bool>>,
        context: WrappedContext,
    ) -> ApiResult<Json<DataPage<OAuth2>>> {
        let mut list = OAuth2::paginate_list(page.0, page_size.0, desc.0)?;
        if context.has_permission(None, Permission::DATA_READ_ALL) {
            return Ok(Json(list));
        }
        // Callers without mail-read access only see masked data.
        for item in &mut list.items {
            item.scrub_sensitive_fields();
        }

        Ok(Json(list))
    }

    /// Generates an OAuth2 authorization URL for a specific account.
    ///
    /// This endpoint creates an authorization URL for the specified OAuth2 configuration
    /// and account ID. It requires root access and returns the URL as plain text.
    #[oai(
        path = "/oauth2-authorize-url",
        method = "post",
        operation_id = "create_oauth2_authorize_url"
    )]
    async fn create_oauth2_authorize_url(
        &self,
        /// A JSON payload containing the OAuth2 configuration name and account ID.
        request: Json<AuthorizeUrlRequest>,
        context: WrappedContext,
    ) -> ApiResult<PlainText<String>> {
        let request = request.0;
        // Starting an OAuth flow binds the provider account's tokens to this
        // account, so require management *and* mail-read access on it: a
        // privacy administrator must not be able to rewire another account's
        // credentials by global `account:create` alone (#451).
        context.require_permission(Some(request.account_id), Permission::ACCOUNT_MANAGE)?;
        context.require_permission(Some(request.account_id), Permission::DATA_READ)?;

        let flow = OAuth2Flow::new(request.oauth2_id);
        Ok(PlainText(flow.authorize_url(request.account_id)?))
    }

    /// Retrieves OAuth2 access tokens for a specified account.
    ///
    /// This endpoint fetches the OAuth2 access tokens associated with the given account ID.
    #[oai(
        path = "/oauth2-tokens/:account_id",
        method = "get",
        operation_id = "get_oauth2_tokens"
    )]
    async fn get_oauth2_tokens(
        &self,
        /// The ID of the account to retrieve access tokens for
        account_id: Path<u64>,
        context: WrappedContext,
    ) -> ApiResult<Json<OAuth2AccessToken>> {
        let account = account_id.0;
        context.require_permission(Some(account), Permission::ACCOUNT_MANAGE)?;
        // Tokens are returned decrypted and are the mailbox's own
        // credentials: only a caller who can read the account's mail may
        // retrieve them. Root alone (account management) is not enough (#451).
        context.require_permission(Some(account), Permission::DATA_READ)?;
        Ok(Json(OAuth2AccessToken::get(account)?.ok_or_else(|| {
            raise_error!(
                "OAuth2 access tokens not found".into(),
                ErrorCode::ResourceNotFound
            )
        })?))
    }

    /// Configures an external OAuth2 token for a specified account.
    ///
    /// This endpoint allows two usage modes:
    /// 1. If only an `access_token` is provided, Bichon will store it directly.
    ///    - In this mode, Bichon **cannot refresh** the token, since it has no
    ///      associated OAuth2 configuration or refresh token.
    ///    - The caller is responsible for periodically updating the access token
    ///      by calling this endpoint again.
    /// 2. If both `oauth2_id` and `refresh_token` are provided, it means the external
    ///    OAuth2 authorization flow has been completed outside Bichon.
    ///    - Since the OAuth2 configuration (including client_id and client_secret)
    ///      is already stored in Bichon, the service can use the refresh token
    ///      to obtain new access tokens automatically.
    ///
    /// Note: The `oauth2_id` must reference a valid OAuth2 configuration
    /// already created in Bichon.
    #[oai(
        path = "/store-external-oauth2-token/:account_id",
        method = "post",
        operation_id = "store_external_oauth2_token"
    )]
    async fn store_external_oauth2_token(
        &self,
        account_id: Path<u64>,
        request: Json<ExternalOAuth2Request>,
        context: WrappedContext,
    ) -> ApiResult<()> {
        let account_id = account_id.0;
        AccountModel::check_account_exists(account_id)?;
        // Check account access permissions
        context.require_permission(Some(account_id), Permission::ACCOUNT_MANAGE)?;
        // Overwriting the tokens redirects mail sync to another mailbox (or
        // breaks it): require mail-read access on the account as well (#451).
        context.require_permission(Some(account_id), Permission::DATA_READ)?;
        OAuth2AccessToken::upsert_external_oauth_token(account_id, request.0)?;
        emit(Event::OAuth2TokenStored {
            user: context.user.username.clone(),
            account_id,
        });
        Ok(())
    }
}
