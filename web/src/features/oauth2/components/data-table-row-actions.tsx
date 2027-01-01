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


import { DotsHorizontalIcon } from '@radix-ui/react-icons'
import { Row } from '@tanstack/react-table'
import { IconEdit, IconKey, IconTrash } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { useOAuth2Context } from '../context'
import { OAuth2Entity } from '../data/schema'
import { WorkflowIcon } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { useCurrentUser } from '@/hooks/use-current-user'
import useMinimalAccountList from '@/hooks/use-minimal-account-list'
import { can_access_oauth2_account } from '../permissions'


interface DataTableRowActionsProps {
  row: Row<OAuth2Entity>
}

export function DataTableRowActions({ row }: DataTableRowActionsProps) {
  const { t } = useTranslation()
  const { setOpen, setCurrentRow } = useOAuth2Context()
  const { require_any_permission, canGlobal, canAccount } = useCurrentUser()
  const { minimalList } = useMinimalAccountList()
  // Authorize is only useful if there is at least one account the backend
  // would accept from this caller (account:manage + data:read on it).
  const canAuthorize = (minimalList ?? []).some(account =>
    can_access_oauth2_account({ canGlobal, canAccount }, account.id),
  )
  // Importing tokens is only offered for OAuth2 accounts the backend would
  // accept from this caller (same per-account gate as authorize).
  const canImportTokens = (minimalList ?? []).some(
    account =>
      account.auth_type === 'OAuth2' &&
      can_access_oauth2_account({ canGlobal, canAccount }, account.id),
  )


  return (
    <>
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger asChild>
          <Button
            variant='ghost'
            className='flex h-8 w-8 p-0 data-[state=open]:bg-muted'
          >
            <DotsHorizontalIcon className='h-4 w-4' />
            <span className='sr-only'>{t('oauth2.actions.openMenu')}</span>
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align='end' className='w-[160px]'>
          <DropdownMenuItem
            disabled={!require_any_permission(['system:root'])}
            onClick={() => {
              setCurrentRow(row.original)
              setOpen('edit')
            }}
          >
            {t('oauth2.actions.edit')}
            <DropdownMenuShortcut>
              <IconEdit size={16} />
            </DropdownMenuShortcut>
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            disabled={!canAuthorize}
            onClick={() => {
              if (!canAuthorize) return
              setCurrentRow(row.original)
              setOpen('authorize')
            }}
          >
            {t('oauth2.actions.authorize')}
            <DropdownMenuShortcut>
              <WorkflowIcon size={16} />
            </DropdownMenuShortcut>
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            disabled={!canImportTokens}
            onClick={() => {
              if (!canImportTokens) return
              setCurrentRow(row.original)
              setOpen('import-tokens')
            }}
          >
            {t('oauth2.actions.importTokens')}
            <DropdownMenuShortcut>
              <IconKey size={16} />
            </DropdownMenuShortcut>
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            disabled={!require_any_permission(['system:root'])}
            onClick={() => {
              setCurrentRow(row.original)
              setOpen('delete')
            }}
            className='!text-red-500'
          >
            {t('oauth2.actions.delete')}
            <DropdownMenuShortcut>
              <IconTrash size={16} />
            </DropdownMenuShortcut>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </>
  )
}
