import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Row } from '@tanstack/react-table'
import userEvent from '@testing-library/user-event'

import { render, screen } from '@/test/test-utils'
import i18n from '@/i18n'
import { EnableAction } from '../components/enable-action'
import { DataTableRowActions } from '../components/data-table-row-actions'
import { OAuth2Entity } from '../data/schema'
import OAuth2 from '../index'
import { useSidebarData } from '@/components/layout/data/sidebar-data'

const userState = vi.hoisted(() => ({ permissions: [] as string[] }))
const apiMocks = vi.hoisted(() => ({
  get_oauth2_list: vi.fn(),
  update_oauth2: vi.fn(),
}))
const contextMocks = vi.hoisted(() => ({
  setOpen: vi.fn(),
  setCurrentRow: vi.fn(),
}))

vi.mock('@/hooks/use-current-user', () => ({
  useCurrentUser: () => ({
    require_any_permission: (permissions: string[]) =>
      permissions.some(p => userState.permissions.includes(p)),
    canGlobal: (p: string) => userState.permissions.includes(p),
    canAccount: () => false,
  }),
}))

vi.mock('@/hooks/use-edition', () => ({
  useEdition: () => ({ isPro: false, isEnterprise: false }),
}))

vi.mock('@/api/oauth2/api', () => ({
  get_oauth2_list: apiMocks.get_oauth2_list,
  update_oauth2: apiMocks.update_oauth2,
  delete_oauth2: vi.fn(),
  create_oauth2: vi.fn(),
  get_authorize_url: vi.fn(),
  get_oauth2_tokens: vi.fn(),
  store_external_oauth2_token: vi.fn(),
}))

vi.mock('@/features/oauth2/context', () => ({
  useOAuth2Context: () => contextMocks,
}))

vi.mock('@/components/layout/fixed-header', () => ({
  FixedHeader: () => null,
}))

vi.mock('@/components/layout/main', () => ({
  Main: ({ children }: { children: React.ReactNode }) => <main>{children}</main>,
}))

vi.mock('@/hooks/use-brand-logo', () => ({
  useBrandLogo: () => '/logo.png',
}))

const entity: OAuth2Entity = {
  id: 1,
  name: 'google',
  enabled: true,
  use_proxy: false,
  auth_url: 'https://accounts.example.invalid/auth',
  token_url: 'https://accounts.example.invalid/token',
  description: 'demo',
  created_at: 1_700_000_000_000,
  updated_at: 1_700_000_000_000,
} as unknown as OAuth2Entity

function rowFor(): Row<OAuth2Entity> {
  return { original: entity } as Row<OAuth2Entity>
}

function permissionProbe() {
  function Probe() {
    const data = useSidebarData()
    const item = data.navGroups
      .flatMap(group => group.items)
      .find(item => item.url === '/oauth2')
    return <div data-testid='oauth2-visible'>{String(item?.visible)}</div>
  }
  return <Probe />
}

describe('OAuth2 permission gating (#476)', () => {
  beforeEach(() => {
    userState.permissions = []
    apiMocks.get_oauth2_list.mockReset()
    apiMocks.get_oauth2_list.mockResolvedValue({ items: [entity] })
    apiMocks.update_oauth2.mockReset()
    contextMocks.setOpen.mockReset()
    contextMocks.setCurrentRow.mockReset()
  })

  it('hides the OAuth2 navigation item for a member without OAuth2 permissions', () => {
    const { rerender } = render(permissionProbe())
    expect(screen.getByTestId('oauth2-visible')).toHaveTextContent('false')

    userState.permissions = ['system:root']
    rerender(permissionProbe())
    expect(screen.getByTestId('oauth2-visible')).toHaveTextContent('true')

    userState.permissions = ['account:create']
    rerender(permissionProbe())
    expect(screen.getByTestId('oauth2-visible')).toHaveTextContent('true')

    userState.permissions = ['account:manage']
    rerender(permissionProbe())
    expect(screen.getByTestId('oauth2-visible')).toHaveTextContent('true')
  })

  it('disables the enabled toggle unless the user holds system:root', () => {
    const { rerender } = render(<EnableAction row={rowFor()} />)
    expect(screen.getByRole('switch')).toBeDisabled()

    userState.permissions = ['account:manage']
    rerender(<EnableAction row={rowFor()} />)
    expect(screen.getByRole('switch')).toBeDisabled()

    userState.permissions = ['system:root']
    rerender(<EnableAction row={rowFor()} />)
    expect(screen.getByRole('switch')).toBeEnabled()
  })

  it('disables Authorize without account authorization permissions', async () => {
    const user = userEvent.setup()
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /authorize/i })).toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('enables Authorize with account:create or account:manage', async () => {
    const user = userEvent.setup()
    userState.permissions = ['account:create']
    const { unmount } = render(<DataTableRowActions row={rowFor()} />)
    await user.click(screen.getByRole('button', { name: /open menu/i }))
    const authorize = await screen.findByRole('menuitem', { name: /authorize/i })
    expect(authorize).not.toHaveAttribute('aria-disabled', 'true')
    unmount()

    userState.permissions = ['account:manage']
    render(<DataTableRowActions row={rowFor()} />)
    await user.click(screen.getByRole('button', { name: /open menu/i }))
    const managed = await screen.findByRole('menuitem', { name: /authorize/i })
    expect(managed).not.toHaveAttribute('aria-disabled', 'true')
  })

  it('renders the forbidden state and skips fetching for a member on /oauth2', () => {
    userState.permissions = []
    render(<OAuth2 />)
    expect(screen.getByText(i18n.t('errors.forbiddenDesc'))).toBeInTheDocument()
    expect(apiMocks.get_oauth2_list).not.toHaveBeenCalled()
  })
})
