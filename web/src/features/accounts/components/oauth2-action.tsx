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


import { Row } from '@tanstack/react-table'
import { Button } from '@/components/ui/button'
import { useAccountContext } from '../context'
import { useTranslation } from 'react-i18next'
import { useCurrentUser } from '@/hooks/use-current-user'
import { toast } from '@/hooks/use-toast'
import { ToastAction } from '@/components/ui/toast'
import { AccountModel } from '@/api/account/api'
import { can_access_oauth2_account } from '@/features/oauth2/permissions'

interface DataTableRowActionsProps {
  row: Row<AccountModel>
}
export function OAuth2Action({ row }: DataTableRowActionsProps) {
  const { t } = useTranslation()
  const { setOpen, setCurrentRow } = useAccountContext()
  const { canGlobal, canAccount } = useCurrentUser()
  const mailer = row.original
  const account_type = mailer.account_type;
  // Viewing tokens requires account:manage + data:read on this account, same
  // gate as GET /oauth2-tokens/:account_id.
  const hasPermission = can_access_oauth2_account({ canGlobal, canAccount }, row.original.id)

  // NoSync, password and View accounts have no auth action to offer. A view
  // stores nothing and has no credentials at all, so rendering "Password"
  // (the fall-through for an unset IMAP auth) is misleading. These are status
  // labels, so they must not render as buttons: a hoverable control that does
  // nothing reads as a broken link (issue #431).
  if (account_type === "NoSync" || account_type === "View") {
    return <span className="text-xs text-muted-foreground">n/a</span>
  }

  const isOAuth2 = mailer.imap?.auth.auth_type === "OAuth2"

  if (isOAuth2) {
    return (
      <Button
        variant="ghost"
        size="sm"
        className="text-xs text-blue-500 hover:text-blue-700 underline"
        onClick={() => {
          if (hasPermission) {
            setCurrentRow(mailer)
            setOpen("oauth2")
          } else {
            toast({
              variant: 'destructive',
              title: 'Forbidden',
              description: 'You do not have permission to view oauth2 tokens.',
              action: (
                <ToastAction altText="Close">
                  Close
                </ToastAction>
              ),
            })
          }
        }}
      >
        OAuth2
      </Button>
    )
  }

  return <span className="text-xs text-muted-foreground">{t('settings.password')}</span>
}
