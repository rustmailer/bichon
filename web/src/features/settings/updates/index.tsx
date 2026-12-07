import { RefreshCw } from 'lucide-react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  get_updates_config,
  update_updates_config,
} from '@/api/updates/api'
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
import { useEdition } from '@/hooks/use-edition'
import { useToast } from '@/hooks/use-toast'

/**
 * Pro/Enterprise update-check switch.
 *
 * Community has no setting and always checks: the shared core default is
 * enabled, and only the commercial server exposes this route. The value also
 * gates the WebUI's GitHub star fetch, because that request reads the same
 * flag from `/features`.
 */
export function UpdateChecksSettings() {
  const { t } = useTranslation()
  const { toast } = useToast()
  const queryClient = useQueryClient()
  const { isPro } = useEdition()

  // The route is hidden from the Community sidebar, but a direct URL must not
  // call a Pro-only endpoint. `enabled` also waits for `/features` to answer,
  // so a Community server never receives the request.
  const { data, isLoading } = useQuery({
    queryKey: ['updates-config'],
    queryFn: get_updates_config,
    enabled: isPro,
  })

  const mutation = useMutation({
    mutationFn: update_updates_config,
    onSuccess: async (config) => {
      queryClient.setQueryData(['updates-config'], config)
      // `GithubLinkButton` caches `/features` for the session; refresh it so
      // the star count reacts to the new switch immediately.
      await queryClient.invalidateQueries({ queryKey: ['edition'] })
      toast({ title: t('settings.updates.saved') })
    },
    onError: () => {
      toast({
        variant: 'destructive',
        title: t('common.op_failed'),
      })
    },
  })

  if (!isPro) return null

  return (
    <div className="w-full max-w-3xl">
      <Card>
        <CardHeader className="flex flex-row items-center gap-3 py-4 px-5 border-b bg-muted/20">
          <div className="p-1.5 rounded-md bg-primary/10">
            <RefreshCw className="h-3.5 w-3.5 text-primary" />
          </div>
          <div className="space-y-0.5">
            <CardTitle className="text-sm font-semibold">
              {t('settings.updates.title', 'Update checks')}
            </CardTitle>
            <CardDescription className="text-[11px]">
              {t(
                'settings.updates.description',
                'Control whether Bichon contacts GitHub for release information.'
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
                <Label htmlFor="update-checks">
                  {t(
                    'settings.updates.enabledLabel',
                    'Check GitHub for new releases'
                  )}
                </Label>
                <p className="text-xs text-muted-foreground">
                  {t(
                    'settings.updates.enabledHint',
                    'Requests go to api.github.com and carry no account, mail or installation data. Turning this off also stops the GitHub star count in the header.'
                  )}
                </p>
              </div>
              <Switch
                id="update-checks"
                checked={data?.enabled ?? true}
                disabled={mutation.isPending}
                onCheckedChange={(checked) => mutation.mutate(checked)}
              />
            </div>
          )}
          {!isLoading && data?.enabled === false && (
            <p className="mt-4 rounded-md border border-border/60 bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
              {t(
                'settings.updates.offHint',
                'Update checks are off. Bichon makes no requests to api.github.com; upgrade by downloading a release manually.'
              )}
            </p>
          )}
        </CardContent>
      </Card>
    </div>
  )
}
