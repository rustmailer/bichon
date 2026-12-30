import { Button } from '@/components/ui/button'
import { useEdition } from '@/hooks/use-edition'
import { openDesktopPlanDialog } from '@/components/desktop-license-status'

interface DesktopProNoticeProps {
  /** Feature name shown as the heading. */
  title: string
  /** What the feature does, shown in every non-Pro state. */
  summary: string
  /** Shown while the 14-day Pro features trial is running. */
  trialNote: string
  /** Shown on Free (trial not started or already ended). */
  lockedNote: string
}

/**
 * Status strip for a Desktop Pro feature page. Always makes it clear the page
 * is part of Desktop Pro (never silently free), shows the trial countdown
 * while it runs, and explains what remains usable after the trial ends.
 */
export function DesktopProNotice({
  title,
  summary,
  trialNote,
  lockedNote,
}: DesktopProNoticeProps) {
  const {
    isDesktop,
    isDesktopPro,
    desktopLicense,
    desktopTrialAvailable,
    desktopTrialExpired,
  } = useEdition()

  if (!isDesktop) return null
  const plan = desktopLicense?.plan
  // Paid licence: nothing to explain.
  if (isDesktopPro && plan === 'pro') return null

  const trialActive = isDesktopPro
  const trialLeft = desktopLicense?.trial_days_remaining ?? 0

  return (
    <div className='space-y-2 rounded-md border border-primary/30 bg-primary/5 px-3 py-2 text-xs text-muted-foreground'>
      <div>
        <div className='flex flex-wrap items-center gap-2 text-foreground'>
          <span className='font-medium'>{title}</span>
          <span className='rounded-full border border-primary/40 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-primary'>
            Desktop Pro
          </span>
          {trialActive && (
            <span className='text-[11px] font-medium text-primary'>
              Pro features trial · {trialLeft} day(s) left
            </span>
          )}
        </div>
        <p className='mt-1'>{summary}</p>
        <p className='mt-1'>
          {trialActive
            ? trialNote
            : `${
                desktopTrialExpired
                  ? 'Your 14-day Desktop Pro features trial has ended.'
                  : 'This is a Desktop Pro feature and is not included in Bichon Desktop Free.'
              } ${lockedNote}`}
        </p>
      </div>
      <div className='flex flex-wrap gap-2'>
        {trialActive ? (
          <Button
            size='sm'
            variant='outline'
            onClick={() => openDesktopPlanDialog()}
          >
            View plan &amp; licence
          </Button>
        ) : (
          <>
            {desktopTrialAvailable && (
              <Button
                size='sm'
                onClick={() => openDesktopPlanDialog({ confirmTrial: true })}
              >
                Start 14-day Pro trial
              </Button>
            )}
            <Button
              size='sm'
              variant='outline'
              onClick={() => openDesktopPlanDialog()}
            >
              Enter licence / view plans
            </Button>
          </>
        )}
      </div>
    </div>
  )
}
