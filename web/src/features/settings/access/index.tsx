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

import { useMemo, useState } from 'react'
import { Users } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import useMinimalAccountList from '@/hooks/use-minimal-account-list'
import { useCurrentUser } from '@/hooks/use-current-user'
import { TableSkeleton } from '@/components/table-skeleton'
import { PermissionsDialog } from './permissions-dialog'
import { AccessTable, type AccessRow } from './access-table'

export function AccountAccessList() {
  const { t } = useTranslation()
  const { data: user, isLoading: userLoading } = useCurrentUser()
  const { minimalList, isLoading: accountsLoading } = useMinimalAccountList()

  const [permissionsOpen, setPermissionsOpen] = useState(false)
  const [permissionsAccountId, setPermissionsAccountId] = useState<
    number | undefined
  >(undefined)

  const rows = useMemo<AccessRow[]>(() => {
    if (!user) return []

    const access = user.account_access_map
    const accessibleAccountIds =
      access instanceof Map
        ? Array.from(access.keys())
        : Object.keys(access || {}).map(Number)

    const emailById = new Map(
      (minimalList ?? []).map((account) => [account.id, account.email] as const)
    )
    const roleSummary = user.account_roles_summary || {}

    return accessibleAccountIds.flatMap((accountId) => {
      const email = emailById.get(accountId)
      return email
        ? [{ accountId, email, role: roleSummary[accountId] }]
        : []
    })
  }, [user, minimalList])

  if (userLoading || accountsLoading) {
    return <TableSkeleton columns={3} rows={8} showPagination={false} />
  }

  if (!user) return null

  if (rows.length === 0) {
    return (
      <div className='flex flex-col items-center justify-center rounded-lg border border-dashed px-6 py-16 text-center'>
        <Users className='size-8 text-muted-foreground/60' />
        <h2 className='mt-4 text-base font-semibold'>
          {t('settings.access.empty.title')}
        </h2>
        <p className='mt-2 max-w-sm text-sm text-muted-foreground'>
          {t('settings.access.empty.description')}
        </p>
      </div>
    )
  }

  return (
    <>
      <AccessTable
        rows={rows}
        onPermissions={(accountId) => {
          setPermissionsAccountId(accountId)
          setPermissionsOpen(true)
        }}
      />

      <PermissionsDialog
        currentRow={user}
        open={permissionsOpen}
        onOpenChange={setPermissionsOpen}
        mode='account'
        accountId={permissionsAccountId}
      />
    </>
  )
}
