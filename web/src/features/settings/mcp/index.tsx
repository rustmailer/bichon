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
//
import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { format } from 'date-fns'
import { useTranslation } from 'react-i18next'
import {
  Bot,
  Copy,
  History,
  Loader2,
  Plus,
  Trash2,
} from 'lucide-react'
import {
  createMcpConnection,
  deleteMcpConnection,
  getMcpConfig,
  getMcpRecentAccess,
  listMcpConnections,
  updateMcpConfig,
  type McpConnection,
  type McpConfigView,
  type McpPolicy,
} from '@/api/mcp/api'
import { minimal_account_list } from '@/api/account/api'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Skeleton } from '@/components/ui/skeleton'
import { Switch } from '@/components/ui/switch'
import { useCurrentUser } from '@/hooks/use-current-user'
import { useEdition } from '@/hooks/use-edition'
import { useToast } from '@/hooks/use-toast'
import { copyToClipboard } from '@/lib/clipboard'
import { DesktopMcpSettings } from './desktop-mcp'

function errorMessage(err: unknown): string | undefined {
  const e = err as {
    response?: { data?: { message?: string } }
    message?: string
  }
  return e?.response?.data?.message || e?.message
}

const isExpired = (expireAt: number | null | undefined): boolean => {
  if (!expireAt) return false
  return new Date(expireAt) < new Date()
}

/** The server sends the path (`/mcp`, or the base path + `/mcp`). The
 *  address users actually paste into an AI client needs scheme and host, so
 *  resolve a relative path against the current origin. */
function absoluteServerUrl(raw: string): string {
  if (/^https?:\/\//i.test(raw)) return raw
  const path = raw.startsWith('/') ? raw : `/${raw}`
  return `${window.location.origin}${path}`
}

function PolicyBadges({
  policy,
  accountLabel,
}: {
  policy: McpPolicy | null | undefined
  accountLabel: (policy: McpPolicy) => string
}) {
  const { t } = useTranslation()
  if (!policy) return null
  const flag = (on: boolean) => (on ? '✓' : '—')
  return (
    <div className='flex flex-wrap items-center gap-1.5'>
      <Badge variant='secondary' className='text-xs font-normal'>
        {accountLabel(policy)}
      </Badge>
      <Badge variant={policy.allow_body ? 'secondary' : 'outline'} className='text-xs font-normal'>
        {t('settings.mcp.shareBody', 'Bodies')}: {flag(policy.allow_body)}
      </Badge>
      <Badge
        variant={policy.allow_attachment_text ? 'secondary' : 'outline'}
        className='text-xs font-normal'
      >
        {t('settings.mcp.shareAttachmentText', 'Attachment text')}:{' '}
        {flag(policy.allow_attachment_text)}
      </Badge>
      <Badge
        variant={policy.allow_analytics ? 'secondary' : 'outline'}
        className='text-xs font-normal'
      >
        {t('settings.mcp.shareAnalytics', 'Analytics')}: {flag(policy.allow_analytics)}
      </Badge>
    </div>
  )
}

/** AI access (MCP): global enable/remote switches plus scoped connection tokens.
 *
 *  A child of the `/settings` layout, so it renders neither `FixedHeader` nor
 *  `Main` — those come from `@/features/settings`. */
export function McpSettings() {
  const { isDesktop } = useEdition()
  return isDesktop ? <DesktopMcpSettings /> : <ServerMcpSettings />
}

function ServerMcpSettings() {
  const { t } = useTranslation()
  const { toast } = useToast()
  const queryClient = useQueryClient()
  const { isPro } = useEdition()
  const { canGlobal } = useCurrentUser()

  const canManage =
    isPro && (canGlobal('system:root') || canGlobal('user:manage'))

  const [createOpen, setCreateOpen] = useState(false)
  const [name, setName] = useState('')
  const [shareAll, setShareAll] = useState(true)
  const [selectedAccounts, setSelectedAccounts] = useState<number[]>([])
  const [allowBody, setAllowBody] = useState(true)
  const [allowAttachmentText, setAllowAttachmentText] = useState(false)
  const [allowAnalytics, setAllowAnalytics] = useState(false)
  const [expireHours, setExpireHours] = useState('')
  const [createdToken, setCreatedToken] = useState<string | null>(null)
  const [revokeTarget, setRevokeTarget] = useState<McpConnection | null>(null)
  const [recentId, setRecentId] = useState<string | null>(null)
  const [rateLimit, setRateLimit] = useState('')

  const configQuery = useQuery({
    queryKey: ['mcp-config'],
    queryFn: getMcpConfig,
    enabled: canManage,
  })

  useEffect(() => {
    if (configQuery.data) {
      setRateLimit(String(configQuery.data.rate_limit_per_min))
    }
  }, [configQuery.data])
  const connectionsQuery = useQuery({
    queryKey: ['mcp-connections'],
    queryFn: listMcpConnections,
    enabled: canManage,
  })
  const accountsQuery = useQuery({
    queryKey: ['minimal-accounts'],
    queryFn: minimal_account_list,
    enabled: canManage && createOpen,
  })
  const recentQuery = useQuery({
    queryKey: ['mcp-recent', recentId],
    queryFn: () => getMcpRecentAccess(recentId as string, 50),
    enabled: canManage && !!recentId,
  })

  const accounts = accountsQuery.data ?? []
  const policyAccountLabel = (policy: McpPolicy) => {
    if (policy.account_ids === null) {
      return t('settings.mcp.accountsAll', 'All accessible accounts')
    }
    return t('settings.mcp.accountsSelected', {
      defaultValue: 'Shared accounts: {{count}}',
      count: policy.account_ids.length,
    })
  }

  const configMutation = useMutation({
    mutationFn: updateMcpConfig,
    onSuccess: (config: McpConfigView) => {
      queryClient.setQueryData(['mcp-config'], config)
      toast({ title: t('settings.mcp.saved', 'AI access settings saved') })
    },
    onError: (err) => {
      toast({
        variant: 'destructive',
        title: t('common.op_failed', 'Operation failed'),
        description: errorMessage(err),
      })
    },
  })

  const createMutation = useMutation({
    mutationFn: createMcpConnection,
    onSuccess: (data) => {
      setCreateOpen(false)
      setCreatedToken(data.token)
      setRecentId(null)
      queryClient.invalidateQueries({ queryKey: ['mcp-connections'] })
      setName('')
      setShareAll(true)
      setSelectedAccounts([])
      setAllowBody(true)
      setAllowAttachmentText(false)
      setAllowAnalytics(false)
      setExpireHours('')
    },
    onError: (err) => {
      toast({
        variant: 'destructive',
        title: t('common.op_failed', 'Operation failed'),
        description: errorMessage(err),
      })
    },
  })

  const revokeMutation = useMutation({
    mutationFn: (tokenId: string) => deleteMcpConnection(tokenId),
    onSuccess: () => {
      setRevokeTarget(null)
      if (recentId === revokeTarget?.token_id) setRecentId(null)
      queryClient.invalidateQueries({ queryKey: ['mcp-connections'] })
      toast({ title: t('settings.mcp.revoked', 'Connection revoked') })
    },
    onError: (err) => {
      toast({
        variant: 'destructive',
        title: t('common.op_failed', 'Operation failed'),
        description: errorMessage(err),
      })
    },
  })

  const copy = async (text: string, label: string) => {
    try {
      await copyToClipboard(text)
      toast({ title: label })
    } catch {
      toast({
        variant: 'destructive',
        title: t('settings.failedToCopyText', 'Failed to copy text'),
      })
    }
  }

  if (!canManage) {
    return (
      <div className='w-full p-6 text-muted-foreground'>
        {t(
          'settings.mcp.forbidden',
          'AI access settings require the Pro or Enterprise edition and system:root or user:manage.'
        )}
      </div>
    )
  }

  const config = configQuery.data
  const serverUrl = config ? absoluteServerUrl(config.server_url) : ''
  const connections = connectionsQuery.data ?? []
  const expireValue = Number(expireHours)
  const canSubmit =
    !createMutation.isPending &&
    (shareAll || selectedAccounts.length > 0) &&
    (expireHours.trim() === '' ||
      (Number.isInteger(expireValue) && expireValue > 0))

  return (
    <div className='w-full space-y-6'>
      <Card>
        <CardHeader className='flex flex-row items-center gap-3 border-b bg-muted/20 px-5 py-4'>
          <div className='rounded-md bg-primary/10 p-1.5'>
            <Bot className='h-3.5 w-3.5 text-primary' />
          </div>
          <div className='space-y-0.5'>
            <CardTitle className='text-sm font-semibold'>
              {t('settings.mcp.title', 'AI access (MCP)')}
            </CardTitle>
            <CardDescription className='text-[11px]'>
              {t(
                'settings.mcp.description',
                'Let AI assistants search and read your archive through the Model Context Protocol. Access is read-only and limited by each connection’s sharing policy.'
              )}
            </CardDescription>
          </div>
        </CardHeader>
        <CardContent className='space-y-5 px-5 py-4'>
          {configQuery.isLoading ? (
            <div className='space-y-2'>
              <Skeleton className='h-4 w-56' />
              <Skeleton className='h-3 w-full' />
            </div>
          ) : configQuery.isError || !config ? (
            <p className='text-xs text-destructive'>
              {t('common.error', 'Error')}
            </p>
          ) : (
            <>
              <div className='flex items-start justify-between gap-6'>
                <div className='space-y-1'>
                  <Label htmlFor='mcp-enabled'>
                    {t('settings.mcp.enableLabel', 'Enable MCP server')}
                  </Label>
                  <p className='text-xs text-muted-foreground'>
                    {t(
                      'settings.mcp.enableHint',
                      'Turn on the /mcp endpoint. Takes effect immediately without a restart.'
                    )}
                  </p>
                </div>
                <Switch
                  id='mcp-enabled'
                  checked={config.enabled}
                  disabled={configMutation.isPending}
                  onCheckedChange={(checked) =>
                    configMutation.mutate({
                      enabled: checked,
                      allow_remote: config.allow_remote,
                      rate_limit_per_min: config.rate_limit_per_min,
                    })
                  }
                />
              </div>

              <div className='space-y-2'>
                <Label>{t('settings.mcp.serverUrl', 'Server URL')}</Label>
                <div className='flex items-center gap-2'>
                  <code className='block min-w-0 flex-1 truncate rounded-md border bg-background px-3 py-2 font-mono text-xs'>
                    {serverUrl}
                  </code>
                  <Button
                    type='button'
                    variant='outline'
                    size='sm'
                    onClick={() =>
                      copy(serverUrl, t('settings.mcp.copied', 'Copied'))
                    }
                  >
                    <Copy className='mr-1.5 h-3.5 w-3.5' />
                    {t('settings.mcp.copyUrl', 'Copy')}
                  </Button>
                </div>
              </div>

              <div className='flex items-start justify-between gap-6'>
                <div className='space-y-1'>
                  <Label htmlFor='mcp-remote'>
                    {t('settings.mcp.remoteLabel', 'Allow remote access')}
                  </Label>
                  <p className='text-xs text-muted-foreground'>
                    {t(
                      'settings.mcp.remoteHint',
                      'Off by default: only local (loopback) clients may connect. Enable only when the server is reachable over HTTPS.'
                    )}
                  </p>
                </div>
                <Switch
                  id='mcp-remote'
                  checked={config.allow_remote}
                  disabled={configMutation.isPending}
                  onCheckedChange={(checked) =>
                    configMutation.mutate({
                      enabled: config.enabled,
                      allow_remote: checked,
                      rate_limit_per_min: config.rate_limit_per_min,
                    })
                  }
                />
              </div>

              <div className='space-y-2'>
                <Label htmlFor='mcp-rate'>
                  {t('settings.mcp.rateLimitLabel', 'Requests per minute')}
                </Label>
                <div className='flex items-center gap-2'>
                  <Input
                    id='mcp-rate'
                    type='number'
                    min={1}
                    max={6000}
                    value={rateLimit}
                    onChange={(e) => setRateLimit(e.target.value)}
                    className='w-32'
                  />
                  <Button
                    type='button'
                    variant='outline'
                    size='sm'
                    disabled={
                      configMutation.isPending ||
                      rateLimit.trim() === '' ||
                      !Number.isInteger(Number(rateLimit)) ||
                      Number(rateLimit) < 1 ||
                      Number(rateLimit) > 6000
                    }
                    onClick={() =>
                      configMutation.mutate({
                        enabled: config.enabled,
                        allow_remote: config.allow_remote,
                        rate_limit_per_min: Number(rateLimit),
                      })
                    }
                  >
                    {t('common.save', 'Save')}
                  </Button>
                </div>
                <p className='text-xs text-muted-foreground'>
                  {t(
                    'settings.mcp.rateLimitHint',
                    'Per-connection limit on MCP HTTP requests; requests over the limit receive 429 and are not audited.'
                  )}
                </p>
              </div>
            </>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader className='flex flex-row items-center justify-between gap-3 border-b bg-muted/20 px-5 py-4'>
          <div className='space-y-0.5'>
            <CardTitle className='text-sm font-semibold'>
              {t('settings.mcp.connectionsTitle', 'MCP connections')}
            </CardTitle>
            <CardDescription className='text-[11px]'>
              {t(
                'settings.mcp.connectionsDesc',
                'Each connection is a scoped, revocable credential. The AI client only sees the accounts and content you share here.'
              )}
            </CardDescription>
          </div>
          <Button type='button' size='sm' onClick={() => setCreateOpen(true)}>
            <Plus className='mr-1.5 h-3.5 w-3.5' />
            {t('settings.mcp.newConnection', 'New connection')}
          </Button>
        </CardHeader>
        <CardContent className='space-y-3 px-5 py-4'>
          {connectionsQuery.isLoading ? (
            <div className='space-y-2'>
              <Skeleton className='h-14 w-full' />
              <Skeleton className='h-14 w-full' />
            </div>
          ) : connectionsQuery.isError ? (
            <p className='text-xs text-destructive'>
              {t('common.error', 'Error')}
            </p>
          ) : connections.length === 0 ? (
            <p className='py-4 text-center text-xs text-muted-foreground'>
              {t('settings.mcp.empty', 'No MCP connections yet')}
            </p>
          ) : (
            connections.map((connection) => {
              const expired = isExpired(connection.expire_at)
              const recentOpen = recentId === connection.token_id
              return (
                <div
                  key={connection.token_id}
                  className='rounded-md border border-border/70'
                >
                  <div className='flex flex-wrap items-start justify-between gap-3 p-3'>
                    <div className='min-w-0 space-y-1.5'>
                      <div className='flex flex-wrap items-center gap-2'>
                        <span className='truncate text-sm font-medium'>
                          {connection.name ||
                            t('settings.mcp.unnamed', 'Unnamed connection')}
                        </span>
                        <Badge
                          variant={expired ? 'destructive' : 'secondary'}
                          className='text-xs'
                        >
                          {expired
                            ? t('settings.mcp.expired', 'Expired')
                            : t('settings.mcp.active', 'Active')}
                        </Badge>
                        <code className='font-mono text-[11px] text-muted-foreground'>
                          {connection.token_prefix}…
                        </code>
                      </div>
                      <PolicyBadges
                        policy={connection.mcp_policy}
                        accountLabel={policyAccountLabel}
                      />
                      <div className='flex flex-wrap gap-x-4 gap-y-1 text-[11px] text-muted-foreground'>
                        <span>
                          {t('settings.mcp.lastUsed', 'Last used')}:{' '}
                          {connection.last_access_at > 0
                            ? format(
                                new Date(connection.last_access_at),
                                'yyyy-MM-dd HH:mm'
                              )
                            : t('settings.mcp.neverUsed', 'Never used')}
                        </span>
                      </div>
                    </div>
                    <div className='flex items-center gap-2'>
                      <Button
                        type='button'
                        variant='outline'
                        size='sm'
                        onClick={() =>
                          setRecentId(recentOpen ? null : connection.token_id)
                        }
                      >
                        <History className='mr-1.5 h-3.5 w-3.5' />
                        {recentOpen
                          ? t('settings.mcp.hideRecent', 'Hide recent access')
                          : t('settings.mcp.recent', 'Recent access')}
                      </Button>
                      <Button
                        type='button'
                        variant='destructive'
                        size='sm'
                        onClick={() => setRevokeTarget(connection)}
                      >
                        <Trash2 className='mr-1.5 h-3.5 w-3.5' />
                        {t('settings.mcp.revoke', 'Revoke')}
                      </Button>
                    </div>
                  </div>
                  {recentOpen && (
                    <div className='border-t bg-muted/20 px-3 py-3'>
                      {recentQuery.isLoading ? (
                        <div className='flex items-center gap-2 text-xs text-muted-foreground'>
                          <Loader2 className='h-3.5 w-3.5 animate-spin' />
                          {t('common.loading', 'Loading...')}
                        </div>
                      ) : recentQuery.isError ? (
                        <p className='text-xs text-destructive'>
                          {t('common.error', 'Error')}
                        </p>
                      ) : (recentQuery.data ?? []).length === 0 ? (
                        <p className='text-xs text-muted-foreground'>
                          {t(
                            'settings.mcp.recentEmpty',
                            'No tool calls recorded yet'
                          )}
                        </p>
                      ) : (
                        <div className='space-y-1.5'>
                          {(recentQuery.data ?? []).map((item, index) => (
                            <div
                              key={`${item.ts_ms}-${index}`}
                              className='flex flex-wrap items-baseline gap-x-3 gap-y-0.5 rounded bg-background px-2.5 py-1.5 text-[11px]'
                            >
                              <span className='font-mono text-muted-foreground'>
                                {format(
                                  new Date(item.ts_ms),
                                  'yyyy-MM-dd HH:mm:ss'
                                )}
                              </span>
                              <span className='font-medium'>
                                {item.tool || '—'}
                              </span>
                              {item.outcome === 'denied' && (
                                <Badge
                                  variant='destructive'
                                  className='text-[10px] font-normal'
                                >
                                  {t('settings.mcp.denied', 'Denied')}
                                </Badge>
                              )}
                              {item.outcome === 'denied' && item.reason && (
                                <span className='truncate text-destructive'>
                                  {item.reason}
                                </span>
                              )}
                              {item.detail &&
                                Object.keys(item.detail).length > 0 && (
                                  <span className='truncate text-muted-foreground'>
                                    {JSON.stringify(item.detail)}
                                  </span>
                                )}
                              {item.ip && (
                                <span className='ml-auto font-mono text-muted-foreground'>
                                  {item.ip}
                                </span>
                              )}
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              )
            })
          )}
        </CardContent>
      </Card>

      <Dialog open={createOpen} onOpenChange={setCreateOpen}>
        <DialogContent className='max-h-[85vh] max-w-lg overflow-y-auto'>
          <DialogHeader>
            <DialogTitle>
              {t('settings.mcp.createTitle', 'New MCP connection')}
            </DialogTitle>
            <DialogDescription>
              {t(
                'settings.mcp.createDesc',
                'The token is shown once after creation. The AI connection can only read what you share.'
              )}
            </DialogDescription>
          </DialogHeader>
          <div className='space-y-4 py-2'>
            <div className='space-y-1.5'>
              <Label htmlFor='mcp-name'>
                {t('settings.mcp.nameLabel', 'Name')}
              </Label>
              <Input
                id='mcp-name'
                value={name}
                maxLength={64}
                onChange={(e) => setName(e.target.value)}
              />
            </div>

            <div className='space-y-2'>
              <Label>{t('settings.mcp.accountsLabel', 'Shared accounts')}</Label>
              <label className='flex items-center gap-2 text-sm'>
                <Checkbox
                  checked={shareAll}
                  onCheckedChange={(checked) => setShareAll(checked === true)}
                />
                {t(
                  'settings.mcp.allAccounts',
                  'Share all accounts this user can read'
                )}
              </label>
              {!shareAll && (
                <div className='max-h-44 space-y-1.5 overflow-y-auto rounded-md border p-2'>
                  {accountsQuery.isLoading ? (
                    <div className='flex items-center gap-2 text-xs text-muted-foreground'>
                      <Loader2 className='h-3.5 w-3.5 animate-spin' />
                      {t('common.loading', 'Loading...')}
                    </div>
                  ) : accounts.length === 0 ? (
                    <p className='text-xs text-muted-foreground'>
                      {t('settings.mcp.selectAccounts', 'Select at least one account')}
                    </p>
                  ) : (
                    accounts.map((account) => {
                      const checked = selectedAccounts.includes(account.id)
                      return (
                        <label
                          key={account.id}
                          className='flex items-center gap-2 text-xs'
                        >
                          <Checkbox
                            checked={checked}
                            onCheckedChange={(value) => {
                              if (value === true) {
                                setSelectedAccounts((prev) => [
                                  ...prev,
                                  account.id,
                                ])
                              } else {
                                setSelectedAccounts((prev) =>
                                  prev.filter((id) => id !== account.id)
                                )
                              }
                            }}
                          />
                          <span className='truncate'>
                            {account.name
                              ? `${account.name} <${account.email}>`
                              : account.email}
                          </span>
                        </label>
                      )
                    })
                  )}
                </div>
              )}
              {!shareAll && selectedAccounts.length === 0 && (
                <p className='text-[11px] text-muted-foreground'>
                  {t('settings.mcp.selectAccounts', 'Select at least one account')}
                </p>
              )}
            </div>

            <div className='space-y-3 rounded-md border p-3'>
              <div className='flex items-start justify-between gap-4'>
                <div className='space-y-0.5'>
                  <Label htmlFor='mcp-allow-body'>
                    {t('settings.mcp.shareBody', 'Bodies')}
                  </Label>
                  <p className='text-[11px] text-muted-foreground'>
                    {t(
                      'settings.mcp.shareBodyHint',
                      'When off, only envelope metadata is available and preview snippets are hidden.'
                    )}
                  </p>
                </div>
                <Switch
                  id='mcp-allow-body'
                  checked={allowBody}
                  onCheckedChange={setAllowBody}
                />
              </div>
              <div className='flex items-start justify-between gap-4'>
                <div className='space-y-0.5'>
                  <Label htmlFor='mcp-allow-att'>
                    {t(
                      'settings.mcp.shareAttachmentText',
                      'Attachment text'
                    )}
                  </Label>
                  <p className='text-[11px] text-muted-foreground'>
                    {t(
                      'settings.mcp.shareAttachmentTextHint',
                      'When off, attachment text is hidden and content search is refused.'
                    )}
                  </p>
                </div>
                <Switch
                  id='mcp-allow-att'
                  checked={allowAttachmentText}
                  onCheckedChange={setAllowAttachmentText}
                />
              </div>
              <div className='flex items-start justify-between gap-4'>
                <div className='space-y-0.5'>
                  <Label htmlFor='mcp-allow-analytics'>
                    {t('settings.mcp.shareAnalytics', 'Analytics')}
                  </Label>
                  <p className='text-[11px] text-muted-foreground'>
                    {t(
                      'settings.mcp.shareAnalyticsHint',
                      'Allow run_analytics_query over the shared accounts (counts, senders, time series).'
                    )}
                  </p>
                </div>
                <Switch
                  id='mcp-allow-analytics'
                  checked={allowAnalytics}
                  onCheckedChange={setAllowAnalytics}
                />
              </div>
            </div>

            <div className='space-y-1.5'>
              <Label htmlFor='mcp-expire'>
                {t('settings.mcp.expireLabel', 'Expires in (hours)')}
              </Label>
              <Input
                id='mcp-expire'
                type='number'
                min={1}
                value={expireHours}
                onChange={(e) => setExpireHours(e.target.value)}
              />
            </div>
          </div>
          <DialogFooter>
            <Button
              type='button'
              variant='outline'
              onClick={() => setCreateOpen(false)}
            >
              {t('common.cancel', 'Cancel')}
            </Button>
            <Button
              type='button'
              disabled={!canSubmit}
              onClick={() => {
                const policy: McpPolicy = {
                  account_ids: shareAll ? null : selectedAccounts,
                  allow_body: allowBody,
                  allow_attachment_text: allowAttachmentText,
                  allow_analytics: allowAnalytics,
                }
                createMutation.mutate({
                  name: name.trim() || undefined,
                  expire_in:
                    expireHours.trim() === '' ? undefined : expireValue,
                  policy,
                })
              }}
            >
              {createMutation.isPending && (
                <Loader2 className='mr-1.5 h-3.5 w-3.5 animate-spin' />
              )}
              {t('settings.mcp.create', 'Create connection')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={!!createdToken}
        onOpenChange={(open) => !open && setCreatedToken(null)}
      >
        <DialogContent className='max-w-lg'>
          <DialogHeader>
            <DialogTitle>
              {t('settings.mcp.tokenOnceTitle', 'Connection token')}
            </DialogTitle>
            <DialogDescription>
              {t(
                'settings.mcp.tokenOnceHint',
                'Copy this token now — it is not shown again. Use it as Authorization: Bearer <token> against the MCP server URL.'
              )}
            </DialogDescription>
          </DialogHeader>
          <div className='space-y-2 py-2'>
            <code className='block break-all rounded-md border bg-muted px-3 py-2 font-mono text-xs'>
              {createdToken}
            </code>
          </div>
          <DialogFooter>
            <Button
              type='button'
              variant='outline'
              onClick={() =>
                createdToken &&
                copy(createdToken, t('settings.mcp.copied', 'Copied'))
              }
            >
              <Copy className='mr-1.5 h-3.5 w-3.5' />
              {t('settings.mcp.copyToken', 'Copy token')}
            </Button>
            <Button type='button' onClick={() => setCreatedToken(null)}>
              {t('common.close', 'Close')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={!!revokeTarget}
        onOpenChange={(open) => !open && setRevokeTarget(null)}
      >
        <DialogContent aria-describedby={undefined} className='max-w-sm'>
          <DialogHeader>
            <DialogTitle>
              {t('settings.mcp.revoke', 'Revoke')}
            </DialogTitle>
          </DialogHeader>
          <p className='text-sm text-muted-foreground'>
            {t(
              'settings.mcp.revokeDesc',
              'The AI client using this token loses access immediately. This cannot be undone.'
            )}
          </p>
          <DialogFooter className='mt-4'>
            <Button
              type='button'
              variant='outline'
              onClick={() => setRevokeTarget(null)}
            >
              {t('common.cancel', 'Cancel')}
            </Button>
            <Button
              type='button'
              variant='destructive'
              disabled={revokeMutation.isPending}
              onClick={() => {
                if (!revokeTarget) return
                revokeMutation.mutate(revokeTarget.token_id)
              }}
            >
              {revokeMutation.isPending
                ? t('common.deleting', 'Deleting...')
                : t('settings.mcp.revoke', 'Revoke')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
