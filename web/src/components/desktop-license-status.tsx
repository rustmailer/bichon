import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import axiosInstance from '@/api/axiosInstance'
import { useEdition } from '@/hooks/use-edition'

interface DesktopUpdateInfo {
  current_version: string
  latest_version: string | null
  latest_published_at: string | null
  latest_notes: string | null
  latest_url: string | null
  is_newer: boolean
  update_entitlement_active: boolean
  auto_update: boolean
  error_message: string | null
}

/** Desktop-only licence badge + offline activation dialog. */
export function DesktopLicenseStatus() {
  const { isDesktop, desktopLicense } = useEdition()
  const [open, setOpen] = useState(false)
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const { data: update } = useQuery({
    queryKey: ['desktop-update'],
    queryFn: async () => {
      const { data } = await axiosInstance.get<DesktopUpdateInfo>(
        'api/v1/desktop/update'
      )
      return data
    },
    enabled: isDesktop,
    staleTime: 1000 * 60 * 30,
    retry: 1,
  })

  if (!isDesktop) return null

  const info = desktopLicense
  const readOnly = info?.read_only ?? false
  const label = !info
    ? 'Licence'
    : info.licensed
      ? 'Licensed'
      : info.status === 'trial'
        ? `Trial · ${info.trial_days_remaining ?? 0}d left`
        : readOnly
          ? 'Read-only · Activate'
          : 'Licence'

  async function submit() {
    setBusy(true)
    setError(null)
    try {
      await axiosInstance.post('api/v1/desktop/license/activate', { license: key })
      window.location.reload()
    } catch (e: any) {
      setError(e?.response?.data?.message || e?.message || 'Activation failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <Button
        variant={readOnly ? 'destructive' : 'outline'}
        size='sm'
        className='h-8 text-xs'
        onClick={() => setOpen(true)}
      >
        {label}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className='sm:max-w-xl'>
          <DialogHeader>
            <DialogTitle>Bichon Desktop licence</DialogTitle>
            <DialogDescription>
              {readOnly
                ? 'Read-only mode: existing mail stays readable and exportable. Activate a licence to add accounts, sync and import again.'
                : 'Trial or activate a perpetual Bichon Desktop licence offline.'}
            </DialogDescription>
          </DialogHeader>
          {info && (
            <div className='space-y-4 text-sm'>
              {info.message && (
                <p className={readOnly ? 'text-destructive' : 'text-muted-foreground'}>
                  {info.message}
                </p>
              )}
              <div>
                <div className='mb-1 text-xs font-medium text-muted-foreground'>
                  Machine code (send this when ordering a licence)
                </div>
                <div className='flex items-center gap-2'>
                  <code className='flex-1 break-all rounded border bg-muted px-2 py-1.5 text-xs'>
                    {info.machine_code || 'unavailable'}
                  </code>
                  <Button
                    type='button'
                    variant='outline'
                    size='sm'
                    onClick={() => navigator.clipboard?.writeText(info.machine_code || '')}
                  >
                    Copy
                  </Button>
                </div>
              </div>
              {update && (
                <div>
                  <div className='mb-1 text-xs font-medium text-muted-foreground'>
                    Updates
                  </div>
                  <div className='space-y-2 rounded border p-2.5 text-xs'>
                    <div className='text-muted-foreground'>
                      Current version {update.current_version}
                    </div>
                    {update.is_newer ? (
                      <>
                        <div className='font-medium'>
                          Version {update.latest_version} is available
                        </div>
                        {update.latest_notes && (
                          <p className='whitespace-pre-line text-muted-foreground'>
                            {update.latest_notes}
                          </p>
                        )}
                        <p className='text-muted-foreground'>
                          {update.update_entitlement_active
                            ? 'Included in your update coverage.'
                            : 'Your trial or update coverage has ended. Renew to install this update; your current version keeps working and will not be replaced automatically.'}
                        </p>
                        {update.latest_url && (
                          <a
                            className='text-primary underline underline-offset-2'
                            href={update.latest_url}
                            target='_blank'
                            rel='noreferrer'
                          >
                            Download / release notes
                          </a>
                        )}
                        <p className='text-muted-foreground'>
                          Automatic updates are not available yet; download and install the new version manually.
                        </p>
                      </>
                    ) : (
                      <div className='text-muted-foreground'>
                        {update.error_message
                          ? 'Could not check for updates right now.'
                          : 'You are running the latest version.'}
                      </div>
                    )}
                  </div>
                </div>
              )}
              <div>
                <div className='mb-1 text-xs font-medium text-muted-foreground'>
                  Licence key / file contents
                </div>
                <Textarea
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                  rows={6}
                  placeholder='Paste the Bichon Desktop licence here'
                />
              </div>
              {error && <p className='text-xs text-destructive'>{error}</p>}
            </div>
          )}
          <DialogFooter>
            <Button variant='outline' onClick={() => setOpen(false)}>
              Close
            </Button>
            <Button onClick={submit} disabled={busy || !key.trim()}>
              {busy ? 'Activating...' : 'Activate'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
