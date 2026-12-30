import { useEffect, useState } from 'react'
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

const WELCOME_KEY = 'bichon_desktop_welcome_v2'
const OPEN_PLAN_EVENT = 'bichon:open-desktop-plan'

/** Open the Desktop Pro plan / licence dialog from anywhere in the UI. */
export function openDesktopPlanDialog(options?: { confirmTrial?: boolean }) {
  window.dispatchEvent(
    new CustomEvent(OPEN_PLAN_EVENT, { detail: options ?? {} })
  )
}

const FREE_FEATURES = [
  'Add accounts and sync/back up all mail (IMAP, Gmail, Outlook)',
  'Search mail by sender, recipient, subject, body, date and tags',
  'Read, download and export mail and attachments',
  'Import existing mail (EML / MBOX / PST)',
  'Tags, conversations, contacts, backup and restore',
]

const PRO_FEATURES = [
  {
    name: 'AI assistant connections',
    what: 'Let Claude Desktop, Cursor and other local AI tools read this archive.',
    after: 'Connections pause; saved settings and tokens stay and work again after activation.',
  },
  {
    name: 'Attachment text search (PDF / Word)',
    what: 'Search inside the text of PDF and Word attachments.',
    after: 'Text already extracted stays searchable. New attachments are not extracted; they can still be searched by file name and mail content.',
  },
  {
    name: 'Document library and e-invoices',
    what: 'Collect e-invoices automatically from your mail. Other files (like PDFs) can be added yourself from the attachment view.',
    after: 'Existing documents stay viewable, searchable, downloadable and exportable. New scanning and edits are paused.',
  },
  {
    name: 'Integrity checks',
    what: 'Check that archived mail and attachments are complete and undamaged.',
    after: 'Existing reports stay viewable and exportable. New checks cannot be started.',
  },
]

/** Desktop-only plan button + trial start / licence activation dialog. */
export function DesktopLicenseStatus() {
  const {
    isDesktop,
    desktopLicense,
    desktopTrialAvailable,
    desktopTrialExpired,
  } = useEdition()
  const [open, setOpen] = useState(false)
  const [confirmingTrial, setConfirmingTrial] = useState(false)
  const [welcomeOpen, setWelcomeOpen] = useState(false)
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

  useEffect(() => {
    const listener = (event: Event) => {
      const detail = (event as CustomEvent<{ confirmTrial?: boolean }>).detail
      setConfirmingTrial(Boolean(detail?.confirmTrial))
      setOpen(true)
    }
    window.addEventListener(OPEN_PLAN_EVENT, listener)
    return () => window.removeEventListener(OPEN_PLAN_EVENT, listener)
  }, [])

  // First launch on the Free plan: explain what is free forever and that the
  // Pro features trial only starts when the user asks for it.
  useEffect(() => {
    if (!isDesktop || !desktopLicense || !desktopTrialAvailable) return
    if (localStorage.getItem(WELCOME_KEY)) return
    setWelcomeOpen(true)
  }, [isDesktop, desktopLicense, desktopTrialAvailable])

  if (!isDesktop) return null

  const info = desktopLicense
  const proActive = info?.pro_active ?? false
  const trialLeft = info?.trial_days_remaining ?? 0
  const trialAvailable = desktopTrialAvailable
  const trialExpired = desktopTrialExpired

  const label = !info
    ? 'Desktop Free'
    : info.plan === 'pro'
      ? 'Desktop Pro'
      : info.plan === 'trial'
        ? `Pro features trial · ${trialLeft}d left`
        : trialAvailable
          ? 'Desktop Free · Start Pro trial'
          : 'Desktop Free · Activate Pro'

  const dismissWelcome = (openTrialConfirm = false) => {
    localStorage.setItem(WELCOME_KEY, '1')
    setWelcomeOpen(false)
    if (openTrialConfirm) {
      setConfirmingTrial(true)
      setOpen(true)
    }
  }

  const planSummary = !info
    ? 'You are using Bichon Desktop Free.'
    : info.plan === 'pro'
      ? 'Desktop Pro is active. All Pro features are unlocked and updates are included.'
      : info.plan === 'trial'
        ? `Desktop Pro features trial: ${trialLeft} day(s) left. Your base archive is free forever. When the trial ends, Pro features stop creating new data; existing Pro data stays readable and exportable.`
        : trialAvailable
          ? 'You are using Bichon Desktop Free. The core features are free forever. Start a 14-day trial to try all Pro features together.'
          : trialExpired
            ? 'The 14-day Desktop Pro features trial has ended. Bichon Desktop Free keeps working. Existing Pro data stays readable and exportable.'
            : info.message ||
              'Bichon Desktop Free is active. Some Pro features are unavailable.'

  async function submit() {
    setBusy(true)
    setError(null)
    try {
      await axiosInstance.post('api/v1/desktop/license/activate', { license: key })
      window.location.reload()
    } catch (e: unknown) {
      const err = e as { response?: { data?: { message?: string } }; message?: string }
      setError(err?.response?.data?.message || err?.message || 'Activation failed')
    } finally {
      setBusy(false)
    }
  }

  async function startTrial() {
    setBusy(true)
    setError(null)
    try {
      await axiosInstance.post('api/v1/desktop/license/start-trial')
      window.location.reload()
    } catch (e: unknown) {
      const err = e as { response?: { data?: { message?: string } }; message?: string }
      setError(err?.response?.data?.message || err?.message || 'Could not start the trial')
      setBusy(false)
    }
  }

  return (
    <>
      <Button
        variant={proActive ? 'outline' : trialAvailable ? 'default' : 'outline'}
        size='sm'
        className='h-8 text-xs'
        onClick={() => {
          setConfirmingTrial(false)
          setOpen(true)
        }}
      >
        {label}
      </Button>

      {/* First-run explanation: free forever vs opt-in Pro trial */}
      <Dialog
        open={welcomeOpen}
        onOpenChange={(next) => {
          if (!next) dismissWelcome(false)
        }}
      >
        <DialogContent className='max-h-[90vh] overflow-y-auto sm:max-w-xl'>
          <DialogHeader>
            <DialogTitle>Welcome to Bichon Desktop</DialogTitle>
            <DialogDescription>
              Email archiving with Bichon Desktop is free, forever.
            </DialogDescription>
          </DialogHeader>
          <div className='space-y-4 text-sm'>
            <div className='rounded-md border bg-muted/40 p-3'>
              <div className='mb-1 font-medium'>Free forever — no licence needed</div>
              <ul className='list-disc space-y-0.5 pl-5 text-xs text-muted-foreground'>
                {FREE_FEATURES.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </div>
            <div className='rounded-md border p-3'>
              <div className='mb-1 font-medium'>
                Optional: 14-day Desktop Pro features trial
              </div>
              <p className='mb-2 text-xs text-muted-foreground'>
                The trial starts only when you click the button below. All four
                features unlock together for 14 days:
              </p>
              <ul className='space-y-2 text-xs'>
                {PRO_FEATURES.map((feature) => (
                  <li key={feature.name}>
                    <span className='font-medium'>{feature.name}</span>
                    <div className='text-muted-foreground'>{feature.what}</div>
                  </li>
                ))}
              </ul>
              <p className='mt-2 text-xs text-muted-foreground'>
                When the trial ends nothing is deleted: existing documents,
                extracted attachment text and reports stay viewable and
                exportable. Free features are never affected. You can enter a
                licence at any time.
              </p>
            </div>
          </div>
          <DialogFooter>
            <Button variant='outline' onClick={() => dismissWelcome(false)}>
              Continue with Free
            </Button>
            <Button onClick={() => dismissWelcome(true)}>
              Start 14-day Pro trial
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog
        open={open}
        onOpenChange={(next) => {
          setOpen(next)
          if (!next) {
            setConfirmingTrial(false)
            setError(null)
          }
        }}
      >
        <DialogContent className='max-h-[90vh] overflow-y-auto sm:max-w-xl'>
          <DialogHeader>
            <DialogTitle>Desktop Pro &amp; licence</DialogTitle>
            <DialogDescription>{planSummary}</DialogDescription>
          </DialogHeader>

          {confirmingTrial ? (
            <div className='space-y-3 text-sm'>
              <p>
                This starts your one-time <strong>14-day Desktop Pro features
                trial</strong> immediately. It unlocks all of the following
                together:
              </p>
              <ul className='list-disc space-y-1 pl-5 text-xs'>
                {PRO_FEATURES.map((feature) => (
                  <li key={feature.name}>
                    <span className='font-medium'>{feature.name}</span> —{' '}
                    {feature.what}
                  </li>
                ))}
              </ul>
              <p className='text-xs text-muted-foreground'>
                When the 14 days end, Bichon Desktop returns to Free
                automatically. Mail syncing, search, reading, exports, imports
                and backup keep working. Existing Pro data (documents,
                extracted attachment text, integrity reports) stays viewable and
                exportable; only new Pro data stops. You cannot start the trial
                again on this computer.
              </p>
              {error && <p className='text-xs text-destructive'>{error}</p>}
              <DialogFooter>
                <Button
                  variant='outline'
                  disabled={busy}
                  onClick={() => setConfirmingTrial(false)}
                >
                  Cancel
                </Button>
                <Button disabled={busy} onClick={startTrial}>
                  {busy ? 'Starting...' : 'Start 14-day trial'}
                </Button>
              </DialogFooter>
            </div>
          ) : (
            <div className='space-y-4 text-sm'>
              {info?.message && !proActive && (
                <p className='text-muted-foreground'>{info.message}</p>
              )}

              <div className='rounded-md border p-3 text-xs'>
                <div className='mb-1.5 font-medium'>Free forever</div>
                <p className='text-muted-foreground'>
                  Account sync and backup, search, reading, downloads and
                  exports, imports, tags, backup and restore always work without
                  a licence.
                </p>
              </div>

              <div className='rounded-md border p-3 text-xs'>
                <div className='mb-2 font-medium'>
                  Desktop Pro features{' '}
                  {proActive ? '(unlocked)' : '(locked)'}
                </div>
                <ul className='space-y-2'>
                  {PRO_FEATURES.map((feature) => (
                    <li key={feature.name}>
                      <div className='font-medium'>{feature.name}</div>
                      <div className='text-muted-foreground'>{feature.what}</div>
                      {!proActive && (
                        <div className='mt-0.5 text-muted-foreground'>
                          After trial / without Pro: {feature.after}
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
              </div>

              {trialAvailable && !proActive && (
                <div className='rounded-md border border-primary/30 bg-primary/5 p-3'>
                  <div className='text-xs text-muted-foreground'>
                    The 14-day trial unlocks all four Pro features together.
                    When it ends, Free keeps working and existing Pro data stays
                    readable and exportable.
                  </div>
                  <Button
                    className='mt-2'
                    size='sm'
                    onClick={() => {
                      setConfirmingTrial(true)
                      setError(null)
                    }}
                  >
                    Start 14-day Pro trial
                  </Button>
                </div>
              )}

              {info && (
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
                      onClick={() =>
                        navigator.clipboard?.writeText(info.machine_code || '')
                      }
                    >
                      Copy
                    </Button>
                  </div>
                </div>
              )}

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
                          Updates are included — installing the new version keeps
                          your archive and your plan.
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
                          Automatic updates are not available yet; download and
                          install the new version manually.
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
                  rows={5}
                  placeholder='Paste the Bichon Desktop Pro licence here'
                />
              </div>
              {error && <p className='text-xs text-destructive'>{error}</p>}

              <DialogFooter>
                <Button variant='outline' onClick={() => setOpen(false)}>
                  Close
                </Button>
                <Button onClick={submit} disabled={busy || !key.trim()}>
                  {busy ? 'Activating...' : 'Activate licence'}
                </Button>
              </DialogFooter>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  )
}
