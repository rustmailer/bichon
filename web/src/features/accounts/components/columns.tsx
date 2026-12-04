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


import { ColumnDef } from '@tanstack/react-table'
import LongText from '@/components/long-text'
import { DataTableColumnHeader } from './data-table-column-header'
import { DataTableRowActions } from './data-table-row-actions'
import { format } from 'date-fns'
import { OAuth2Action } from './oauth2-action'
import { RunningStateCellAction } from './running-state-action'
import { EnableAction } from './enable-action'
import { useTranslation } from 'react-i18next'
import { Lock } from 'lucide-react'
import { AccountModel } from '@/api/account/api'
import { Badge } from '@/components/ui/badge'
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip'
import { useFavoriteAccount } from '@/context/favorite-account-context'
import { FavoriteStarAction } from './favorite-star-action'

export function useColumns(): ColumnDef<AccountModel>[] {
  const { t } = useTranslation()
  const { favoriteAccountIds } = useFavoriteAccount()

  return [
    {
      id: 'favorite_star',
      header: () => null,
      cell: ({ row }) => <FavoriteStarAction accountId={row.original.id} />,
      enableSorting: false,
      enableHiding: false,
      meta: { className: 'w-10 text-center' },
    },
    {
      // Never shown: the toolbar's "Favorites only" toggle filters on it.
      id: 'favorite',
      accessorFn: (row) => (favoriteAccountIds.has(row.id) ? 0 : 1),
      header: () => null,
      cell: () => null,
      enableHiding: false,
      enableSorting: false,
      // Never match the toolbar's text filter with the synthetic 0/1 values.
      enableGlobalFilter: false,
      filterFn: 'equals',
    },
    {
      accessorKey: "id",
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.id')} />
      ),
      cell: ({ row }) => {
        return <LongText className='text-xs'>{row.original.id}</LongText>
      },
      enableSorting: false,
      enableHiding: false,
      meta: { className: 'max-w-[100px]' },
    },
    {
      accessorKey: "account_name",
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.name')} className="justify-center" />
      ),
      cell: ({ row }) => {
        return <LongText className='text-xs'>{row.original.account_name ?? "n/a"}</LongText>
      },
      meta: { className: 'max-w-[90px] text-center' },
    },
    {
      accessorKey: "email",
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.email')} className="justify-center" />
      ),
      cell: ({ row }) => {
        const { email, legal_hold, hold_reason } = row.original
        return (
          <div className='flex items-center gap-1.5'>
            {legal_hold && (
              <TooltipProvider delayDuration={0}>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className='inline-flex shrink-0'>
                      <Badge
                        variant='outline'
                        className='border-amber-500/40 bg-amber-500/10 px-1 py-0 text-amber-600'
                      >
                        <Lock className='h-3 w-3' />
                      </Badge>
                    </span>
                  </TooltipTrigger>
                  <TooltipContent>
                    <p>
                      {hold_reason
                        ? `${t('accounts.legalHoldBadge', 'Legal hold')}: ${hold_reason}`
                        : t('accounts.legalHoldBadge', 'Legal hold')}
                    </p>
                  </TooltipContent>
                </Tooltip>
              </TooltipProvider>
            )}
            <LongText className='text-xs'>{email}</LongText>
          </div>
        )
      },
      enableHiding: false,
      meta: { className: 'max-w-[220px]' },
    },
    {
      accessorKey: "enabled",
      header: ({ column }) => (
        <DataTableColumnHeader className="justify-center" column={column} title={t('accounts.enabled')} />
      ),
      cell: EnableAction,
      // No width cap: the toggle is tiny, so this column is sized by its
      // header. Capping it at 86px left no room for a title plus the sort
      // caret ("Aktiviert" was ellipsized although the table had space).
      meta: { className: 'text-center' },
      enableHiding: false,
    },
    {
      id: 'auth_type',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.auth')} />
      ),
      cell: OAuth2Action,
      meta: { className: 'text-center max-w-[86px]' },
      enableHiding: false,
      enableSorting: false
    },
    {
      id: 'account_type',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.type')} />
      ),
      cell: ({ row }) => {
        // The type column stays in English for every type (IMAP / NoSync /
        // View) — the storage type is a protocol term, not UI copy. Only the
        // journal *role* is badged, because it is not visible in the type.
        if (row.original.kind?.role === 'journal') {
          return (
            <Badge className='border-sky-200 bg-sky-100 text-sky-800'>
              {t('accounts.journalBadge', 'Journal')}
            </Badge>
          )
        }
        return <LongText className='text-xs'>{row.original.account_type}</LongText>
      },
      meta: { className: 'text-center max-w-[60px]' },
      enableHiding: false,
      enableSorting: false
    },
    {
      accessorKey: "sync_interval_sec",
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.incSync')} className="justify-center" />
      ),
      cell: ({ row }) => {
        // Only IMAP accounts have a sync interval; local and view accounts
        // show "n/a" like NoSync always has.
        if (row.original.account_type !== 'IMAP') {
          return <LongText className="text-center text-xs">n/a</LongText>
        }
        if (row.original.download_schedule) {
          return <LongText className="text-center  text-xs">{row.original.download_schedule}</LongText>
        }
        return <LongText className="text-center  text-xs">{row.original.download_interval_min} min</LongText>
      },
      meta: { className: 'text-center max-w-[160px]' },
      enableHiding: false,
    },
    {
      id: 'running_state',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.state')} />
      ),
      cell: RunningStateCellAction,
      meta: { className: 'text-center' },
      enableHiding: false,
    },
    {
      accessorKey: 'created_by',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.owner')} className="justify-center" />
      ),
      cell: ({ row }) => {
        const { created_user_name, created_user_email } = row.original;
        return (
          <div className="flex flex-col items-center leading-[1.1]">
            <TooltipProvider delayDuration={0}>
              <Tooltip>
                <TooltipTrigger asChild>
                  <span className="text-xs font-medium text-foreground leading-none cursor-default">
                    {created_user_name}
                  </span>
                </TooltipTrigger>
                <TooltipContent>
                  <p>{created_user_email}</p>
                </TooltipContent>
              </Tooltip>
            </TooltipProvider>
          </div>
        );
      },
      meta: { className: 'w-60 text-center' },
      enableHiding: false,
    },
    {
      accessorKey: 'created_at',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.createdAt')} />
      ),
      cell: ({ row }) => {
        const created_at = row.original.created_at;
        const date = format(new Date(created_at), 'yyyy-MM-dd HH:mm:ss');
        return <LongText className='max-w-36 text-xs'>{date}</LongText>;
      },
      meta: { className: 'w-36' },
      enableHiding: false,
    },
    {
      accessorKey: 'updated_at',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('accounts.updatedAt')} />
      ),
      cell: ({ row }) => {
        const updated_at = row.original.updated_at;
        const date = format(new Date(updated_at), 'yyyy-MM-dd HH:mm:ss');
        return <LongText className='max-w-36 text-xs'>{date}</LongText>;
      },
      meta: { className: 'w-36' },
      enableHiding: false,
    },
    {
      id: 'actions',
      cell: DataTableRowActions,
    },
  ]
}
