import { beforeEach, describe, expect, it, vi } from 'vitest'

import { render, screen, waitFor, within } from '@/test/test-utils'
import userEvent from '@testing-library/user-event'
import i18n from '@/i18n'

const getNotificationsMock = vi.hoisted(() => vi.fn())
const currentUser = vi.hoisted(() => ({
  id: 7 as number | undefined,
  pending: false,
}))

vi.mock('@/api/system/api', () => ({
  get_notifications: getNotificationsMock,
}))
vi.mock('@/hooks/use-current-user', () => ({
  useCurrentUser: () => ({
    user: currentUser.id === undefined ? undefined : { id: currentUser.id },
    isPending: currentUser.pending,
  }),
}))

import { NotificationPopover } from '../layout/notification'
import { TooltipProvider } from '@/components/ui/tooltip'

const RELEASE = {
  tag_name: '9.9.9',
  published_at: '2026-12-01T00:00:00Z',
  body: 'Release notes',
  html_url: 'https://example.invalid/release',
}

function dismissInStorage(userId: number, tagName: string) {
  localStorage.setItem(
    'bichon_dismissed_releases',
    JSON.stringify({ [String(userId)]: tagName })
  )
}

function mockNotifications() {
  getNotificationsMock.mockResolvedValue({
    release: { latest: RELEASE, is_newer: true, error_message: null },
    alerts: [],
  })
}

/** Render the bell and wait for the notifications query to settle. */
async function renderBell() {
  render(
    <TooltipProvider>
      <NotificationPopover />
    </TooltipProvider>
  )
  const bell = screen.getByRole('button', {
    name: i18n.t('system.notifications'),
  })
  await waitFor(() => expect(bell).toBeEnabled())
  return bell
}

describe('notification popover', () => {
  beforeEach(() => {
    localStorage.clear()
    currentUser.id = 7
    currentUser.pending = false
    getNotificationsMock.mockReset()
    mockNotifications()
  })

  it('clears the release badge when the notification is dismissed', async () => {
    const bell = await renderBell()
    await waitFor(() =>
      expect(within(bell).getByText('1')).toBeInTheDocument()
    )

    await userEvent.click(bell)
    await userEvent.click(
      await screen.findByRole('button', {
        name: i18n.t('system.dismissNotification'),
      })
    )

    expect(localStorage.getItem('bichon_dismissed_releases')).toBe(
      JSON.stringify({ '7': RELEASE.tag_name })
    )
    await waitFor(() =>
      expect(within(bell).queryByText('1')).not.toBeInTheDocument()
    )
    expect(await screen.findByText('No new notifications')).toBeInTheDocument()
  })

  it('hides a release the same account dismissed in an earlier session', async () => {
    dismissInStorage(7, RELEASE.tag_name)

    const bell = await renderBell()
    await userEvent.click(bell)

    expect(await screen.findByText('No new notifications')).toBeInTheDocument()
    expect(within(bell).queryByText('1')).not.toBeInTheDocument()
  })

  it("does not inherit another account's dismissal", async () => {
    dismissInStorage(8, RELEASE.tag_name)

    const bell = await renderBell()
    await waitFor(() =>
      expect(within(bell).getByText('1')).toBeInTheDocument()
    )
  })

  it('does not flash the release before the current user resolves', async () => {
    currentUser.id = undefined
    currentUser.pending = true

    // The bell becomes enabled once the notifications query settles; the
    // release must still be held back while /current-user is pending.
    const bell = await renderBell()

    expect(within(bell).queryByText('1')).not.toBeInTheDocument()
  })

  it('shows a later release again after an earlier one was dismissed', async () => {
    dismissInStorage(7, '9.9.8')

    const bell = await renderBell()
    await waitFor(() =>
      expect(within(bell).getByText('1')).toBeInTheDocument()
    )
  })
})
