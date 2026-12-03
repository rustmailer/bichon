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

import * as React from 'react'
import { useCurrentUser } from '@/hooks/use-current-user'

interface FavoriteAccountContextValue {
  favoriteAccountIds: ReadonlySet<number>
  toggleFavoriteAccount: (accountId: number) => void
}

const EMPTY = new Set<number>()

// A default instead of a thrown error: previews and isolated tests render the
// accounts table without the authenticated shell around it.
const FavoriteAccountContext = React.createContext<FavoriteAccountContextValue>({
  favoriteAccountIds: EMPTY,
  toggleFavoriteAccount: () => {},
})

const storageKey = (userId: number) => `favorite_accounts:${userId}`
/** Key used by the single-favorite build; read once to migrate it. */
const legacyStorageKey = (userId: number) => `favorite_account:${userId}`

function readFavoriteIds(userId: number): Set<number> {
  try {
    const raw = window.localStorage.getItem(storageKey(userId))
    if (raw != null) {
      const parsed: unknown = JSON.parse(raw)
      if (Array.isArray(parsed)) {
        return new Set(
          parsed.filter(
            (id): id is number =>
              typeof id === 'number' && Number.isFinite(id) && id > 0
          )
        )
      }
    }
    const legacy = window.localStorage.getItem(legacyStorageKey(userId))
    const id = legacy == null ? null : Number(legacy)
    if (id != null && Number.isFinite(id) && id > 0) {
      return new Set([id])
    }
  } catch {
    // Corrupt or unavailable storage behaves like no favorites.
  }
  return new Set()
}

function writeFavoriteIds(userId: number, ids: Set<number>) {
  try {
    if (ids.size === 0) {
      window.localStorage.removeItem(storageKey(userId))
    } else {
      window.localStorage.setItem(
        storageKey(userId),
        JSON.stringify(Array.from(ids))
      )
    }
    window.localStorage.removeItem(legacyStorageKey(userId))
  } catch {
    // Storage can be unavailable (private mode); the in-memory choice still
    // applies for this session.
  }
}

/**
 * Accounts the current user starred, used by the accounts table's
 * "Favorites only" filter. Any number can be starred. It is a personal UI
 * preference, not an archive-wide fact, so it is remembered per user id and
 * never sent to the server.
 */
export function FavoriteAccountProvider({
  children,
}: {
  children: React.ReactNode
}) {
  const { user } = useCurrentUser()
  const userId = user?.id ?? null
  const [favoriteAccountIds, setState] = React.useState<ReadonlySet<number>>(
    EMPTY
  )
  // Used by the toggle so persisting never has to run inside a state updater
  // (which React may call twice).
  const stateRef = React.useRef<ReadonlySet<number>>(EMPTY)

  React.useEffect(() => {
    if (userId == null) {
      stateRef.current = EMPTY
      setState(EMPTY)
      return
    }
    const ids = readFavoriteIds(userId)
    stateRef.current = ids
    setState(ids)
  }, [userId])

  const toggleFavoriteAccount = React.useCallback(
    (accountId: number) => {
      const next = new Set(stateRef.current)
      if (next.has(accountId)) {
        next.delete(accountId)
      } else {
        next.add(accountId)
      }
      stateRef.current = next
      setState(next)
      if (userId != null) writeFavoriteIds(userId, next)
    },
    [userId]
  )

  const value = React.useMemo(
    () => ({ favoriteAccountIds, toggleFavoriteAccount }),
    [favoriteAccountIds, toggleFavoriteAccount]
  )

  return (
    <FavoriteAccountContext.Provider value={value}>
      {children}
    </FavoriteAccountContext.Provider>
  )
}

export function useFavoriteAccount() {
  return React.useContext(FavoriteAccountContext)
}
