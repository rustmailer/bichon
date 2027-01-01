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

import { AlertTriangle } from 'lucide-react'
import { Link, useLocation } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { editionBrandName, useEdition } from '@/hooks/use-edition'
import { useCurrentUser } from '@/hooks/use-current-user'

/**
 * Admin-only banner shown on every page once a Pro/Enterprise server trial has
 * ended. Without it the server silently drops to the community feature set —
 * paid pages just disappear and nothing says why. Only users who can open the
 * License page (system:root or user:manage) see it, and it is hidden on the
 * License page itself.
 */
export function TrialExpiredBanner() {
  const { t } = useTranslation()
  const { canManageLicense, serverTrialExpired, serverEdition } = useEdition()
  const { canGlobal } = useCurrentUser()
  const { pathname } = useLocation()

  if (!canManageLicense || !serverTrialExpired) return null
  if (!canGlobal('system:root') && !canGlobal('user:manage')) return null
  if (pathname.endsWith('/settings/license')) return null

  const product = editionBrandName(
    serverEdition === 'enterprise' ? 'enterprise' : 'pro',
  )

  return (
    <div
      role='alert'
      className='mb-4 flex flex-col gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-stone-700 dark:text-stone-200 sm:flex-row sm:items-center sm:justify-between'
    >
      <div className='flex items-start gap-2.5'>
        <AlertTriangle
          className='mt-0.5 h-4 w-4 shrink-0 text-amber-600 dark:text-amber-400'
          aria-hidden='true'
        />
        <p>{t('license.trialExpiredBanner', { product })}</p>
      </div>
      <Button
        asChild
        size='sm'
        variant='outline'
        className='shrink-0 self-start sm:self-auto'
      >
        <Link to='/settings/license'>{t('navigation.license')}</Link>
      </Button>
    </div>
  )
}
