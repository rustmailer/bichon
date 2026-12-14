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
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

/**
 * Display names for the built-in roles.
 *
 * The API deliberately exposes stable technical names (`account_viewer`,
 * `compliance_officer`, ...) because they are identifiers, not UI copy. Showing
 * them raw in a dialog or a badge makes the product look unfinished, and
 * `account_manager` is hard to scan next to `account_viewer`.
 *
 * Custom roles are user-authored and are returned unchanged: title-casing them
 * would silently rename something the administrator typed.
 */
const BUILTIN_LABELS: Record<string, string> = {
  admin: 'Admin',
  manager: 'Manager',
  member: 'Member',
  compliance_officer: 'Compliance Officer',
  account_manager: 'Account Manager',
  account_viewer: 'Account Viewer',
}

export function roleDisplayName(name: string): string {
  return BUILTIN_LABELS[name.trim().toLowerCase()] ?? name
}
