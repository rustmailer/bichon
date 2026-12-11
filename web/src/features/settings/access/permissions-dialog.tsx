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
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { getPermissions, User } from '@/api/users/api'
import { CheckCircle, XCircle } from 'lucide-react'
import { cn } from '@/lib/utils'
import { getPermissionCategories } from '@/lib/permission-categories'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { useTranslation } from 'react-i18next'
import { useEdition } from '@/hooks/use-edition'
import useMinimalAccountList from '@/hooks/use-minimal-account-list'

interface Props {
  currentRow?: User
  open: boolean
  onOpenChange: (open: boolean) => void
  mode: 'global' | 'account'
  accountId?: number
}


export function PermissionsDialog({
  currentRow,
  open,
  onOpenChange,
  mode,
  accountId,
}: Props) {
  const { t } = useTranslation()
  const { isEnterprise } = useEdition()

  const { getEmailById } = useMinimalAccountList();

  const ownedPermissions = React.useMemo<string[]>(() => {
    if (!currentRow) return []

    if (mode === 'global') {
      return currentRow.global_permissions ?? []
    }

    if (mode === 'account' && accountId != null) {
      return currentRow.account_permissions?.[accountId] ?? []
    }

    return []
  }, [currentRow, mode, accountId])


  const permissions = React.useMemo(() => {
    const list = getPermissions(t, { isEnterprise })
    return new Map(list.map((p) => [p.value, p]))
  }, [t, isEnterprise])

  const categories = getPermissionCategories(
    mode === 'global' ? 'Global' : 'Account',
    isEnterprise,
  )

  const title =
    mode === 'global'
      ? t('permission.dialog.global_title')
      : t('permission.dialog.account_title')

  const description =
    mode === 'global'
      ? t('permission.dialog.global_description')
      : t('permission.dialog.account_description')

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-4xl w-[90vw] overflow-hidden flex flex-col max-h-[90vh]">
        <DialogHeader className="pb-4 border-b">
          <div className="flex items-center gap-3">
            <DialogTitle>{title}</DialogTitle>
            <Badge variant="outline" className="text-[10px]">
              {mode === 'global'
                ? t('permission.scope.global')
                : t('permission.scope.account', { id: getEmailById(accountId!) })}
            </Badge>
          </div>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>

        <div className="flex-1 overflow-y-auto py-4">
          <div className="flex flex-col gap-6 px-1">
            {categories.map((cat) => (
              <div key={cat.titleKey} className="flex flex-col">
                <h3 className="text-[11px] font-bold text-muted-foreground border-l-2 border-primary pl-2 mb-3 uppercase tracking-widest">
                  {t(cat.titleKey)}
                </h3>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-1.5">
                  {cat.keys.map((key) => {
                    const item = permissions.get(key)
                    if (!item) return null

                    const hasPermission = ownedPermissions.includes(item.value)

                    return (
                      <div
                        key={item.value}
                        className={cn(
                          'flex items-center gap-2.5 p-2.5 rounded-md border text-xs transition-all',
                          hasPermission
                            ? 'bg-primary/5 border-primary/20'
                            : 'bg-muted/30 border-border opacity-50',
                        )}
                      >
                        {hasPermission ? (
                          <CheckCircle className="w-4 h-4 text-primary shrink-0" />
                        ) : (
                          <XCircle className="w-4 h-4 text-muted-foreground/40 shrink-0" />
                        )}

                        <div className="flex flex-col min-w-0 flex-1">
                          <span className={cn(
                            'font-medium text-xs leading-none truncate',
                            hasPermission ? 'text-foreground' : 'text-muted-foreground',
                          )}>
                            {item.label}
                          </span>
                          <span className="text-[10px] text-muted-foreground font-mono mt-1 truncate">
                            {item.value}
                          </span>
                        </div>
                      </div>
                    )
                  })}
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="flex justify-end pt-4 border-t mt-auto">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => onOpenChange(false)}
          >
            {t('common.close')}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}