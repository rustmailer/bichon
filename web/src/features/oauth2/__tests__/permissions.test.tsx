import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Row } from '@tanstack/react-table'
import userEvent from '@testing-library/user-event'

import { render, screen } from '@/test/test-utils'
import i18n from '@/i18n'
import { EnableAction } from '../components/enable-action'
import { DataTableRowActions } from '../components/data-table-row-actions'
import { AuthorizeDialog } from '../components/authorize-dialog'
import { ImportTokensDialog } from '../components/import-tokens-dialog'
import { can_access_oauth2_account } from '../permissions'
import { OAuth2Entity } from '../data/schema'
import OAuth2 from '../index'
import { useSidebarData } from '@/components/layout/data/sidebar-data'

const userState = vi.hoisted(() => ({
  permissions: [] as string[],
  accountPermissions: {} as Record<number, string[]>,
}))
const accountsState = vi.hoisted(() => ({
  minimalList: [] as { id: number; email: string; auth_type?: string | null }[],
}))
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
    require_any_permission: (permissions: string[], accountId?: number) => {
      const matches = (granted: string[]) =>
        permissions.some(p => granted.includes(p))
      if (matches(userState.permissions)) return true
      if (accountId !== undefined) {
        return matches(userState.accountPermissions[accountId] ?? [])
      }
      return Object.values(userState.accountPermissions).some(matches)
    },
    canGlobal: (p: string) => userState.permissions.includes(p),
    canAccount: (accountId: number, p: string) =>
      (userState.accountPermissions[accountId] ?? []).includes(p),
  }),
}))

vi.mock('@/hooks/use-minimal-account-list', () => ({
  default: () => ({
    minimalList: accountsState.minimalList,
    accountsOptions: accountsState.minimalList.map(a => ({
      label: a.email,
      value: `${a.id}`,
    })),
    getEmailById: () => null,
    isLoading: false,
  }),
}))

vi.mock('@tanstack/react-router', () => ({
  useNavigate: () => vi.fn(),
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
    userState.accountPermissions = {}
    accountsState.minimalList = [{ id: 7, email: 'managed@example.com' }]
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

  it('keeps Authorize disabled for global account:create without account-level manage', async () => {
    const user = userEvent.setup()
    userState.permissions = ['account:create']
    accountsState.minimalList = [
      { id: 7, email: 'managed@example.com' },
      { id: 8, email: 'readonly@example.com' },
    ]
    // Assigned to accounts, but without manage on any of them.
    userState.accountPermissions = { 7: ['data:read'], 8: ['data:read'] }
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /authorize/i })).toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('keeps Authorize disabled when manage is global but data:read is not held', async () => {
    const user = userEvent.setup()
    userState.permissions = ['account:manage']
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /authorize/i })).toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('enables Authorize for an admin with mail read access', async () => {
    const user = userEvent.setup()
    userState.permissions = ['system:root', 'data:read:all']
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /authorize/i })).not.toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('enables Authorize when the user manages an account (implies data:read there)', async () => {
    const user = userEvent.setup()
    accountsState.minimalList = [
      { id: 7, email: 'managed@example.com' },
      { id: 8, email: 'readonly@example.com' },
    ]
    userState.accountPermissions = { 7: ['account:manage'], 8: ['data:read'] }
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /authorize/i })).not.toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('mirrors the backend authorize gate per account', () => {
    const check = (globals: string[], accountPerms: Record<number, string[]>, id: number) =>
      can_access_oauth2_account(
        {
          canGlobal: p => globals.includes(p),
          canAccount: (accountId, p) => (accountPerms[accountId] ?? []).includes(p),
        },
        id,
      )

    // system:root satisfies account:manage but not data:read.
    expect(check(['system:root'], {}, 7)).toBe(false)
    expect(check(['system:root', 'data:read:all'], {}, 7)).toBe(true)
    // account:create alone authorizes nothing.
    expect(check(['account:create'], {}, 7)).toBe(false)
    // Global account:manage (either spelling) still needs data:read.
    expect(check(['account:manage'], {}, 7)).toBe(false)
    expect(check(['account:manage:all'], {}, 7)).toBe(false)
    expect(check(['account:manage', 'data:read'], {}, 7)).toBe(true)
    // Account-level manage implies data:read on that account only.
    expect(check([], { 7: ['account:manage'] }, 7)).toBe(true)
    expect(check([], { 7: ['account:manage'] }, 8)).toBe(false)
    expect(check([], { 8: ['data:read'] }, 8)).toBe(false)
  })

  it('shows the forbidden state in the authorize dialog when no account is eligible', () => {
    accountsState.minimalList = [
      { id: 7, email: 'managed@example.com' },
      { id: 8, email: 'readonly@example.com' },
    ]
    userState.accountPermissions = { 7: ['data:read'], 8: ['data:read'] }
    render(<AuthorizeDialog currentRow={entity} open onOpenChange={() => {}} />)

    expect(screen.getByText(i18n.t('errors.forbiddenDesc'))).toBeInTheDocument()
  })

  it('shows the account picker in the authorize dialog when an account is eligible', () => {
    accountsState.minimalList = [
      { id: 7, email: 'managed@example.com' },
      { id: 8, email: 'readonly@example.com' },
    ]
    userState.accountPermissions = { 7: ['account:manage'], 8: ['data:read'] }
    render(<AuthorizeDialog currentRow={entity} open onOpenChange={() => {}} />)

    expect(screen.queryByText(i18n.t('errors.forbiddenDesc'))).not.toBeInTheDocument()
    expect(screen.getByText(i18n.t('oauth2.selectAnAccount'))).toBeInTheDocument()
  })

  it('keeps Import Tokens disabled unless a manageable OAuth2 account exists', async () => {
    const user = userEvent.setup()

    // Manageable account, but it does not authenticate over OAuth2.
    accountsState.minimalList = [
      { id: 7, email: 'managed@example.com', auth_type: 'Password' },
    ]
    userState.accountPermissions = { 7: ['account:manage'] }
    const { unmount } = render(<DataTableRowActions row={rowFor()} />)
    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /import tokens/i })).toHaveAttribute(
      'aria-disabled',
      'true',
    )
    unmount()

    // OAuth2 account, but the user only has read access to it.
    accountsState.minimalList = [
      { id: 7, email: 'oauth2@example.com', auth_type: 'OAuth2' },
    ]
    userState.accountPermissions = { 7: ['data:read'] }
    render(<DataTableRowActions row={rowFor()} />)
    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /import tokens/i })).toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('enables Import Tokens for a manageable OAuth2 account', async () => {
    const user = userEvent.setup()
    accountsState.minimalList = [
      { id: 7, email: 'oauth2@example.com', auth_type: 'OAuth2' },
    ]
    userState.accountPermissions = { 7: ['account:manage'] }
    render(<DataTableRowActions row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: /open menu/i }))
    expect(await screen.findByRole('menuitem', { name: /import tokens/i })).not.toHaveAttribute(
      'aria-disabled',
      'true',
    )
  })

  it('distinguishes empty, non-OAuth2 and unauthorized states in the import dialog', () => {
    accountsState.minimalList = []
    const { rerender } = render(
      <ImportTokensDialog currentRow={entity} open onOpenChange={() => {}} />,
    )
    expect(screen.getByText(i18n.t('oauth2.noEmailAccountsRegistered'))).toBeInTheDocument()

    accountsState.minimalList = [
      { id: 8, email: 'plain@example.com', auth_type: 'Password' },
    ]
    rerender(<ImportTokensDialog currentRow={entity} open onOpenChange={() => {}} />)
    expect(screen.getByText(i18n.t('oauth2.noOAuth2Accounts'))).toBeInTheDocument()

    accountsState.minimalList = [
      { id: 8, email: 'oauth2@example.com', auth_type: 'OAuth2' },
    ]
    userState.accountPermissions = { 8: ['data:read'] }
    rerender(<ImportTokensDialog currentRow={entity} open onOpenChange={() => {}} />)
    expect(screen.getByText(i18n.t('errors.forbiddenDesc'))).toBeInTheDocument()
  })

  it('offers only manageable OAuth2 accounts in the import dialog', () => {
    accountsState.minimalList = [
      { id: 7, email: 'managed-oauth2@example.com', auth_type: 'OAuth2' },
      { id: 8, email: 'viewer-oauth2@example.com', auth_type: 'OAuth2' },
    ]
    userState.accountPermissions = { 7: ['account:manage'], 8: ['data:read'] }
    render(<ImportTokensDialog currentRow={entity} open onOpenChange={() => {}} />)

    expect(screen.queryByText(i18n.t('errors.forbiddenDesc'))).not.toBeInTheDocument()
    expect(screen.getByRole('combobox')).toBeInTheDocument()
  })

  it('renders the forbidden state and skips fetching for a member on /oauth2', () => {
    userState.permissions = []
    render(<OAuth2 />)
    expect(screen.getByText(i18n.t('errors.forbiddenDesc'))).toBeInTheDocument()
    expect(apiMocks.get_oauth2_list).not.toHaveBeenCalled()
  })
})
