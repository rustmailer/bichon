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


type PermissionCheck = {
  canGlobal: (permission: string) => boolean
  canAccount: (accountId: number, permission: string) => boolean
}

/**
 * Whether the current user may view or change the OAuth2 credentials linked to
 * `accountId` (start an authorization, import external tokens, or view the
 * stored tokens).
 *
 * Mirrors the per-account backend gate shared by
 * `POST /api/v1/oauth2-authorize-url`, `POST /api/v1/store-external-oauth2-token`
 * and `GET /api/v1/oauth2-tokens/:account_id`
 * (crates/server/src/rest/api/oauth2.rs): the caller needs `account:manage`
 * AND `data:read` on the target account. `system:root` satisfies
 * `account:manage` but does not imply `data:read` (a mail-content
 * permission), and a global `account:manage`/`account:manage:all` does not
 * imply `data:read` either. An account-level `account:manage` does imply
 * `data:read` on that account.
 */
export function can_access_oauth2_account(
  { canGlobal, canAccount }: PermissionCheck,
  accountId: number,
): boolean {
  const canManage =
    canGlobal('system:root') ||
    canGlobal('account:manage') ||
    canGlobal('account:manage:all') ||
    canAccount(accountId, 'account:manage')
  const canRead =
    canGlobal('data:read') ||
    canGlobal('data:read:all') ||
    canAccount(accountId, 'data:read') ||
    canAccount(accountId, 'account:manage')
  return canManage && canRead
}
