import { beforeEach, describe, expect, it, vi } from 'vitest'
import { Row } from '@tanstack/react-table'
import userEvent from '@testing-library/user-event'

import { render, screen } from '@/test/test-utils'
import { OAuth2Action } from '../oauth2-action'
import { AccountModel } from '@/api/account/api'

const userState = vi.hoisted(() => ({
  permissions: [] as string[],
  accountPermissions: {} as Record<number, string[]>,
}))
const contextMocks = vi.hoisted(() => ({
  setOpen: vi.fn(),
  setCurrentRow: vi.fn(),
}))

vi.mock('@/hooks/use-current-user', () => ({
  useCurrentUser: () => ({
    canGlobal: (p: string) => userState.permissions.includes(p),
    canAccount: (accountId: number, p: string) =>
      (userState.accountPermissions[accountId] ?? []).includes(p),
  }),
}))

vi.mock('../../context', () => ({
  useAccountContext: () => contextMocks,
}))

const account = {
  id: 7,
  email: 'oauth2@example.com',
  account_type: 'IMAP',
  imap: { auth: { auth_type: 'OAuth2' } },
} as unknown as AccountModel

function rowFor(): Row<AccountModel> {
  return { original: account } as Row<AccountModel>
}

describe('Accounts OAuth2Action permission gating', () => {
  beforeEach(() => {
    userState.permissions = []
    userState.accountPermissions = {}
    contextMocks.setOpen.mockReset()
    contextMocks.setCurrentRow.mockReset()
  })

  it('opens the token dialog for an account manager (manage implies data:read)', async () => {
    const user = userEvent.setup()
    userState.accountPermissions = { 7: ['account:manage'] }
    render(<OAuth2Action row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: 'OAuth2' }))
    expect(contextMocks.setOpen).toHaveBeenCalledWith('oauth2')
    expect(contextMocks.setCurrentRow).toHaveBeenCalledWith(account)
  })

  it('refuses a global system:root user without data:read (backend requires both)', async () => {
    const user = userEvent.setup()
    userState.permissions = ['system:root']
    render(<OAuth2Action row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: 'OAuth2' }))
    expect(contextMocks.setOpen).not.toHaveBeenCalled()
  })

  it('opens for an admin holding system:root and data:read:all', async () => {
    const user = userEvent.setup()
    userState.permissions = ['system:root', 'data:read:all']
    render(<OAuth2Action row={rowFor()} />)

    await user.click(screen.getByRole('button', { name: 'OAuth2' }))
    expect(contextMocks.setOpen).toHaveBeenCalledWith('oauth2')
  })
})
