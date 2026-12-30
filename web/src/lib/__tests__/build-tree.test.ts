import { describe, expect, it } from 'vitest'
import type { MailboxData } from '@/api/mailbox/api'
import { buildTree, type ExtendedTreeItemProps } from '@/lib/build-tree'
import type { TreeViewBaseItem } from '@mui/x-tree-view/models'

const mailbox = (id: number, name: string): MailboxData => ({
  account_id: 1,
  attributes: [],
  delimiter: '/',
  exists: 0,
  id,
  name,
  uid_next: 0,
  uid_validity: 0,
  unseen: 0,
})

const find = (
  nodes: TreeViewBaseItem<ExtendedTreeItemProps>[],
  label: string
): TreeViewBaseItem<ExtendedTreeItemProps> | undefined => {
  for (const node of nodes) {
    if (node.label === label) return node
    const hit = node.children ? find(node.children, label) : undefined
    if (hit) return hit
  }
  return undefined
}

describe('buildTree', () => {
  it('leaves the synthetic INBOX parent without a mailboxId', () => {
    // Only INBOX/Archive was downloaded: INBOX itself has no index record.
    const tree = buildTree([mailbox(5, 'INBOX/Archive'), mailbox(6, 'INBOX/Sent')])

    const inbox = find(tree, 'INBOX')!
    expect(inbox.id).toBe('INBOX')
    expect(inbox.mailboxId).toBeUndefined()

    const archive = find(tree, 'Archive')!
    expect(archive.id).toBe('5')
    expect(archive.mailboxId).toBe(5)

    const sent = find(tree, 'Sent')!
    expect(sent.id).toBe('6')
    expect(sent.mailboxId).toBe(6)
  })

  it('marks a parent that is itself a real mailbox with its index id', () => {
    const tree = buildTree([
      mailbox(1, 'INBOX'),
      mailbox(5, 'INBOX/Archive'),
    ])

    const inbox = find(tree, 'INBOX')!
    expect(inbox.mailboxId).toBe(1)
  })

  it('does not mistake a purely numeric path for a mailbox id', () => {
    const tree = buildTree([mailbox(7, '2024/Reports')])

    const parent = find(tree, '2024')!
    expect(parent.id).toBe('2024')
    expect(parent.mailboxId).toBeUndefined()
  })
})
