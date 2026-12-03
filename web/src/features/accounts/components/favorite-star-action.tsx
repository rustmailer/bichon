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

import { Star } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { useFavoriteAccount } from '@/context/favorite-account-context'
import { cn } from '@/lib/utils'

/** Stars an account for the "Favorites only" filter. A second click clears it. */
export function FavoriteStarAction({ accountId }: { accountId: number }) {
  const { t } = useTranslation()
  const { favoriteAccountIds, toggleFavoriteAccount } = useFavoriteAccount()
  const active = favoriteAccountIds.has(accountId)

  return (
    <Button
      variant='ghost'
      size='icon'
      className='h-7 w-7 shrink-0'
      aria-pressed={active}
      aria-label={t('accounts.favorite', 'Favorite')}
      title={t('accounts.favorite', 'Favorite')}
      onClick={() => toggleFavoriteAccount(accountId)}
    >
      <Star
        className={cn(
          'h-4 w-4 transition-colors',
          active
            ? 'fill-amber-400 text-amber-500'
            : 'text-muted-foreground/50 hover:text-foreground'
        )}
      />
    </Button>
  )
}
