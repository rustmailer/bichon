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
import { FileText } from 'lucide-react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  get_documents_settings,
  update_documents_settings,
} from '@/api/documents/api'
import { OP_DOCUMENTS_SETTINGS } from '@/api/approvals/api'
import { is_queued, useGatedOp } from '@/features/approvals/use-gated-op'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Label } from '@/components/ui/label'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { useCurrentUser } from '@/hooks/use-current-user'
import { useEdition } from '@/hooks/use-edition'
import { useToast } from '@/hooks/use-toast'

/**
 * Site-wide document library switch (Pro/Enterprise/Desktop).
 *
 * Turning it off hides the Documents entry in the sidebar, makes the document
 * REST surface answer 403 and pauses the background worker. The existing
 * documents database is kept and comes back when the switch is turned on
 * again.
 */
export function DocumentsSettings() {
  const { t } = useTranslation()
  const { toast } = useToast()
  const queryClient = useQueryClient()
  const { announceIfQueued } = useGatedOp(OP_DOCUMENTS_SETTINGS)
  const { isPro, isDesktop } = useEdition()
  const { canGlobal } = useCurrentUser()
  const canManage =
    (isPro || isDesktop) &&
    (isDesktop || canGlobal('system:root') || canGlobal('user:manage'))

  const { data, isLoading } = useQuery({
    queryKey: ['documents-settings'],
    queryFn: get_documents_settings,
    enabled: canManage,
  })

  const mutation = useMutation({
    mutationFn: update_documents_settings,
    onSuccess: async (settings) => {
      if (is_queued(settings)) {
        // Dual control queued the change: nothing was applied, so the switch
        // keeps showing the stored value until an approver decides.
        announceIfQueued(settings)
        return
      }
      queryClient.setQueryData(['documents-settings'], settings)
      // `/features` carries `documents`; refresh it so the sidebar and the
      // Documents route react immediately.
      await queryClient.invalidateQueries({ queryKey: ['edition'] })
      toast({ title: t('settings.documents.saved', 'Saved') })
    },
    onError: () => {
      toast({
        variant: 'destructive',
        title: t('common.op_failed'),
      })
    },
  })

  if (!canManage) return null

  return (
    <div className="w-full max-w-3xl">
      <Card>
        <CardHeader className="flex flex-row items-center gap-3 py-4 px-5 border-b bg-muted/20">
          <div className="p-1.5 rounded-md bg-primary/10">
            <FileText className="h-3.5 w-3.5 text-primary" />
          </div>
          <div className="space-y-0.5">
            <CardTitle className="text-sm font-semibold">
              {t('settings.documents.title', 'Document library')}
            </CardTitle>
            <CardDescription className="text-[11px]">
              {t(
                'settings.documents.description',
                'Show the Documents library and its invoice extraction worker.'
              )}
            </CardDescription>
          </div>
        </CardHeader>
        <CardContent className="px-5 py-4">
          {isLoading ? (
            <div className="space-y-2">
              <Skeleton className="h-4 w-56" />
              <Skeleton className="h-3 w-full" />
            </div>
          ) : (
            <div className="flex items-start justify-between gap-6">
              <div className="space-y-1">
                <Label htmlFor="documents-enabled">
                  {t(
                    'settings.documents.enabledLabel',
                    'Enable the document library'
                  )}
                </Label>
                <p className="text-xs text-muted-foreground">
                  {t(
                    'settings.documents.enabledHint',
                    'When off, the Documents page is hidden, the document API is disabled and background invoice scanning pauses. Existing documents are kept and return when enabled again.'
                  )}
                </p>
              </div>
              <Switch
                id="documents-enabled"
                checked={data?.enabled ?? true}
                disabled={mutation.isPending}
                onCheckedChange={(checked) => mutation.mutate(checked)}
              />
            </div>
          )}
          {!isLoading && data?.enabled === false && (
            <p className="mt-4 rounded-md border border-border/60 bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
              {t(
                'settings.documents.offHint',
                'The document library is off. Existing documents are untouched and will reappear when you turn it back on.'
              )}
            </p>
          )}
        </CardContent>
      </Card>
    </div>
  )
}
