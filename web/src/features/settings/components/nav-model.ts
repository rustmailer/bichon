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

import type { ReactNode } from 'react'

export interface SettingsNavItem {
  href: string
  title: string
  icon: ReactNode
  /** Section heading; consecutive items with the same group share one. */
  group?: string
  /** Pages that need the full panel (tables, grids) instead of a form column. */
  wide?: boolean
  /** Small trailing badge (e.g. "Pro" for Desktop-locked features). */
  badge?: string
  /** Resolved at build time in the settings layout, never rendered as-is. */
  visible?: boolean
}

export interface SettingsNavGroup {
  name: string
  items: SettingsNavItem[]
}

/** `/settings` renders the profile panel, so treat it as profile when
 *  resolving the active row. */
export function resolveActiveHref(pathname: string): string {
  return pathname === '/settings' ? '/settings/profile' : pathname
}

/** Consecutive items with the same group form one section. Groups with no
 *  visible item never reach the nav, so no heading is rendered for them. */
export function groupNavItems(items: SettingsNavItem[]): SettingsNavGroup[] {
  return items.reduce<SettingsNavGroup[]>((acc, item) => {
    const name = item.group ?? ''
    const last = acc[acc.length - 1]
    if (last && last.name === name) {
      last.items.push(item)
    } else {
      acc.push({ name, items: [item] })
    }
    return acc
  }, [])
}
