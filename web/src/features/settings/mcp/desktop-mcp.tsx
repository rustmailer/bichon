import { useEffect, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import { useToast } from '@/hooks/use-toast'
import { useEdition } from '@/hooks/use-edition'
import { DesktopProNotice } from '@/components/desktop-pro-notice'
import {
  createMcpConnection,
  getMcpConfig,
  listMcpConnections,
  updateMcpConfig,
} from '@/api/mcp/api'

function errorMessage(e: unknown): string | undefined {
  const err = e as { response?: { data?: { message?: string } }; message?: string }
  return err?.response?.data?.message || err?.message
}

/** Single-user desktop MCP settings: one local toggle + one connection token
 *  and a ready-to-paste client configuration snippet (read-only tools). */
export function DesktopMcpSettings() {
  const { toast } = useToast()
  const queryClient = useQueryClient()
  const { isDesktopPro } = useEdition()
  const { data: cfg } = useQuery({
    queryKey: ['mcp-config'],
    queryFn: getMcpConfig,
    enabled: isDesktopPro,
  })
  const { data: connections } = useQuery({
    queryKey: ['mcp-connections'],
    queryFn: listMcpConnections,
    enabled: isDesktopPro,
  })
  const [token, setToken] = useState<string | null>(null)

  useEffect(() => {
    if (!connections) return
    // Nothing to do; token plaintext is only known right after creation.
  }, [connections])

  const toggle = useMutation({
    mutationFn: (enabled: boolean) =>
      updateMcpConfig({
        enabled,
        allow_remote: false,
        rate_limit_per_min: cfg?.rate_limit_per_min ?? 120,
      }),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ['mcp-config'] }),
    onError: (e: unknown) =>
      toast({
        variant: 'destructive',
        description: errorMessage(e) || 'Failed to update MCP settings',
      }),
  })

  const create = useMutation({
    mutationFn: () =>
      createMcpConnection({
        name: 'desktop',
        policy: {
          account_ids: null,
          allow_body: true,
          allow_attachment_text: true,
          allow_analytics: false,
        },
      }),
    onSuccess: (r) => {
      setToken(r.token)
      queryClient.invalidateQueries({ queryKey: ['mcp-connections'] })
    },
    onError: (e: unknown) =>
      toast({
        variant: 'destructive',
        description: errorMessage(e) || 'Failed to create connection',
      }),
  })

  const proNotice = (
    <DesktopProNotice
      title='AI assistant connections (MCP)'
      summary='Connect Claude Desktop, Cursor and other local AI tools so they can read and search this archive (read-only).'
      trialNote='AI assistant connections are enabled during the trial. When the trial ends, connections pause; saved settings and tokens stay and work again after activation.'
      lockedNote='Saved settings and tokens are kept and work again after activation. Syncing, mail search, reads, exports, imports and backup are not affected.'
    />
  )

  if (!isDesktopPro) {
    return proNotice
  }

  const serverUrl = cfg?.server_url
    ? /^https?:\/\//i.test(cfg.server_url)
      ? cfg.server_url
      : `${window.location.origin}${cfg.server_url.startsWith('/') ? '' : '/'}${cfg.server_url}`
    : `${window.location.origin}/mcp`

  const configSnippet = JSON.stringify(
    {
      mcpServers: {
        bichon: {
          type: 'http',
          url: serverUrl,
          headers: token ? { Authorization: `Bearer ${token}` } : { Authorization: 'Bearer <YOUR_TOKEN>' },
        },
      },
    },
    null,
    2
  )

  return (
    <div className='space-y-4'>
      {proNotice}
      <Card>
        <CardHeader>
          <CardTitle className='text-base'>AI access (MCP) — local only</CardTitle>
          <CardDescription>
            Let a local AI client (Claude Desktop, Cursor, ...) read and search this archive.
            The endpoint is bound to 127.0.0.1 and only available while Bichon Desktop is
            running. Tools are read-only (search and read mail; no writes).
          </CardDescription>
        </CardHeader>
        <CardContent className='space-y-4'>
          <div className='flex items-center justify-between'>
            <div>
              <div className='text-sm font-medium'>Enable local MCP endpoint</div>
              <div className='text-xs text-muted-foreground'>Takes effect immediately.</div>
            </div>
            <Switch
              checked={cfg?.enabled ?? false}
              onCheckedChange={(v) => toggle.mutate(v)}
            />
          </div>
          <div className='text-xs text-muted-foreground'>
            Endpoint: <code>{serverUrl}</code>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle className='text-base'>Connection token</CardTitle>
          <CardDescription>
            A single local token is used by your AI client. Create one, copy the JSON below
            into your client's MCP configuration. If a token is lost, create a new one and
            remove the old one.
          </CardDescription>
        </CardHeader>
        <CardContent className='space-y-3'>
          <div className='flex items-center gap-3'>
            <Button onClick={() => create.mutate()} disabled={create.isPending}>
              {create.isPending ? 'Creating...' : 'Create token'}
            </Button>
            {connections && connections.length > 0 && (
              <span className='text-xs text-muted-foreground'>
                {connections.length} existing token(s)
              </span>
            )}
          </div>
          {token && (
            <div className='text-xs text-amber-600'>
              Copy this token now — it is shown only once.
            </div>
          )}
          <Textarea readOnly value={configSnippet} rows={14} className='font-mono text-xs' />
          <Button
            variant='outline'
            size='sm'
            onClick={() => navigator.clipboard?.writeText(configSnippet)}
          >
            Copy client configuration
          </Button>
        </CardContent>
      </Card>
    </div>
  )
}
