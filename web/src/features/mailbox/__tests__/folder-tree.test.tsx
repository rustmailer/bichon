import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen } from '@/test/test-utils'
import type { MinimalAccount } from '@/api/account/api'
import type { MailboxData } from '@/api/mailbox/api'
import { FolderTree } from '../folder-tree'

vi.mock('@/features/approvals/use-pending-approvals', () => ({
  usePendingApprovals: () => ({ hasPending: () => false }),
}))

const account: MinimalAccount = {
  id: 1,
  email: 'user@example.com',
  account_type: 'IMAP',
} as MinimalAccount

const mailbox = (id: number, name: string): MailboxData => ({
  account_id: 1,
  attributes: [],
  delimiter: '/',
  exists: 3,
  id,
  name,
  uid_next: 1,
  uid_validity: 1,
  unseen: 0,
})

// Only the children were downloaded, so INBOX exists solely as a synthetic
// grouping node (issue #487).
const mailboxes = [mailbox(5, 'INBOX/Archive'), mailbox(6, 'INBOX/Sent')]

function renderTree(overrides: Partial<Parameters<typeof FolderTree>[0]> = {}) {
  const props = {
    accounts: [account],
    accountId: 1,
    mailboxes,
    mailboxesLoading: false,
    mailboxesError: false,
    mailboxId: undefined,
    onSelectAccount: vi.fn(),
    onSelectMailbox: vi.fn(),
    onDeleteMailbox: vi.fn(),
    ...overrides,
  }
  render(<FolderTree {...props} />)
  return props
}

const treeItemFor = (label: string) =>
  screen.getByText(label).closest('[role="treeitem"]') as HTMLElement

describe('FolderTree', () => {
  it('toggles a synthetic parent instead of selecting it', () => {
    const props = renderTree()

    expect(screen.queryByText('Archive')).toBeNull()
    fireEvent.click(screen.getByText('INBOX'))
    expect(treeItemFor('INBOX')).not.toHaveAttribute('aria-selected', 'true')
    expect(props.onSelectMailbox).not.toHaveBeenCalled()
    expect(screen.getByText('Archive')).toBeInTheDocument()
  })

  it('selects a real mailbox nested under a synthetic parent', () => {
    const props = renderTree()

    const expander = treeItemFor('INBOX').querySelector(
      '[class*="MuiTreeItem-iconContainer"]'
    ) as HTMLElement
    fireEvent.click(expander)

    fireEvent.click(screen.getByText('Archive'))
    expect(props.onSelectMailbox).toHaveBeenCalledWith(5)
  })
})
