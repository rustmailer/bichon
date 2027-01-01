import { beforeEach, describe, expect, it, vi } from 'vitest'
import { render, screen } from '@/test/test-utils'
import i18n from '@/i18n'
import { TrialExpiredBanner } from '../trial-expired-banner'

const editionState = vi.hoisted(() => ({
  canManageLicense: true,
  serverTrialExpired: true,
  serverEdition: 'pro' as 'pro' | 'enterprise' | 'community',
}))
const userState = vi.hoisted(() => ({
  globalPermissions: [] as string[],
  pathname: '/dashboard',
}))

vi.mock('@/hooks/use-edition', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/hooks/use-edition')>()
  return {
    ...actual,
    useEdition: () => ({
      ...editionState,
      isLoading: false,
    }),
  }
})

vi.mock('@/hooks/use-current-user', () => ({
  useCurrentUser: () => ({
    canGlobal: (p: string) => userState.globalPermissions.includes(p),
  }),
}))

vi.mock('@tanstack/react-router', () => ({
  Link: ({ children, to }: { children: React.ReactNode; to: string }) => (
    <a href={to}>{children}</a>
  ),
  useLocation: () => ({ pathname: userState.pathname }),
}))

describe('TrialExpiredBanner', () => {
  beforeEach(() => {
    editionState.canManageLicense = true
    editionState.serverTrialExpired = true
    editionState.serverEdition = 'pro'
    userState.globalPermissions = ['system:root']
    userState.pathname = '/dashboard'
  })

  it('shows the ended-trial message with a link to the license page for admins', () => {
    render(<TrialExpiredBanner />)
    expect(screen.getByRole('alert')).toHaveTextContent(
      i18n.t('license.trialExpiredBanner', { product: 'Bichon Pro' }),
    )
    expect(screen.getByRole('link')).toHaveAttribute('href', '/settings/license')
  })

  it('names the Enterprise product for the enterprise binary', () => {
    editionState.serverEdition = 'enterprise'
    render(<TrialExpiredBanner />)
    expect(screen.getByRole('alert')).toHaveTextContent('Bichon Enterprise')
  })

  it('stays hidden while the trial is still active or on community builds', () => {
    editionState.serverTrialExpired = false
    const { rerender } = render(<TrialExpiredBanner />)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()

    editionState.serverTrialExpired = true
    editionState.canManageLicense = false
    editionState.serverEdition = 'community'
    rerender(<TrialExpiredBanner />)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('stays hidden for users who cannot manage the license', () => {
    userState.globalPermissions = ['user:view']
    render(<TrialExpiredBanner />)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })

  it('is hidden on the License page itself', () => {
    userState.pathname = '/settings/license'
    render(<TrialExpiredBanner />)
    expect(screen.queryByRole('alert')).not.toBeInTheDocument()
  })
})
