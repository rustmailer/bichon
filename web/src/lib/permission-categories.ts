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

/**
 * The single source of truth for how global/account permissions are grouped
 * in the WebUI (role editor, role details, user access details).
 *
 * Labels come from `getPermissions()` in `@/api/users/api`; this module only
 * carries the grouping. Keep the two in sync: a key listed here without a
 * label (or vice versa) is silently dropped by the dialogs' `if (!item)`
 * guard, which is how `backup:manage` went missing from every editor even
 * though the server accepted it (#465).
 */
export interface PermissionCategory {
  /** i18n key for the category heading (`roles.categories.*`). */
  titleKey: string
  keys: readonly string[]
}

const GLOBAL: readonly PermissionCategory[] = [
  {
    titleKey: 'roles.categories.identity',
    keys: [
      'system:access',
      'system:root',
      'system:metrics',
      'user:manage',
      'user:view',
      'token:manage',
      'account:create',
    ],
  },
  {
    titleKey: 'roles.categories.global_data',
    keys: [
      'account:manage:all',
      'data:read:all',
      'data:manage:all',
      'data:raw:download:all',
      'data:delete:all',
      'data:export:batch:all',
    ],
  },
  {
    titleKey: 'roles.categories.operations',
    keys: ['backup:manage'],
  },
]

const ACCOUNT: readonly PermissionCategory[] = [
  {
    titleKey: 'roles.categories.account_resource',
    keys: [
      'account:manage',
      'account:read_details',
      'data:read',
      'data:manage',
      'data:raw:download',
      'data:delete',
      'data:export:batch',
      'data:import:batch',
      'data:smtp:ingest',
    ],
  },
]

/** Enterprise-only permissions; inert without a Pro/Enterprise license. */
const COMPLIANCE: PermissionCategory = {
  titleKey: 'roles.categories.compliance',
  keys: ['legal:hold', 'timestamp:manage', 'compliance:audit', 'approval:decide'],
}

export function getPermissionCategories(
  roleType: 'Global' | 'Account',
  isEnterprise: boolean,
): readonly PermissionCategory[] {
  if (roleType === 'Account') {
    return ACCOUNT
  }
  return isEnterprise ? [...GLOBAL, COMPLIANCE] : GLOBAL
}
