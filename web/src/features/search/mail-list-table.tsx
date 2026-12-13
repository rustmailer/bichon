//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.


import { cn, dateFnsLocaleMap, formatBytes, formatSender } from "@/lib/utils"
import { format, formatDistanceToNow } from "date-fns"
import { MessageSquareText, Paperclip } from "lucide-react"
import { Skeleton } from "@/components/ui/skeleton"
import { Checkbox } from "@/components/ui/checkbox"
import { EmailEnvelope } from "@/api"
import { useSearchContext } from "./context"
import { MailBulkActions } from "./bulk-actions"
import { useTranslation } from 'react-i18next'
import { enUS } from "date-fns/locale"
import { ColumnDef } from "@tanstack/react-table"
import LongText from "@/components/long-text"
import { DataTableColumnHeader } from "./table/data-table-column-header"
import { SearchTable } from "./table/table"
import { DataTableRowActions } from "./table/data-table-row-actions"
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { DataTableToolbar } from "./table/toolbar"
import { HoverCard, HoverCardContent, HoverCardTrigger } from "@/components/ui/hover-card"
import { useSearchMessages } from "@/hooks/use-search-messages"
import { nextSelectAllAction } from './select-all'
import useMinimalAccountList from "@/hooks/use-minimal-account-list"

interface MailListProps {
  items: EmailEnvelope[]
  /// Total matching messages across all pages (not just the page in `items`).
  /// Needed to decide whether a second click on the header checkbox can mean
  /// "all matching results".
  total: number
  isLoading: boolean
  onEnvelopeChanged: (envelope: EmailEnvelope) => void
  setSortBy: (sortBy: "DATE" | "SIZE" | "RELEVANCE") => void
  setSortOrder: (value: "desc" | "asc") => void
}

export function MailListTable({
  items,
  total,
  isLoading,
  onEnvelopeChanged,
  setSortBy,
  setSortOrder
}: MailListProps) {
  const { t, i18n } = useTranslation()

  const locale = dateFnsLocaleMap[i18n.language.toLowerCase()] ?? enUS
  const {
    selected,
    setSelected,
    selectAllScope,
    setSelectAllScope,
    dateDisplay,
  } = useSearchContext()
  const { minimalList = [] } = useMinimalAccountList()

  // Which accounts this user may name in a filter. A view is not one of them:
  // the `account_id` on a result row is the *source* account (the row is the
  // source's message), and a viewer holds no grant on it — the server drops an
  // account the caller cannot read, so clicking through would empty the list
  // instead of narrowing it. Only accounts the account picker offers are
  // clickable.
  const filterableAccounts = new Set(minimalList.map((account) => account.id))

  const totalSelected = Array.from(selected.values()).reduce(
    (sum, set) => sum + set.size,
    0
  )
  const hasSelected = (accountId: number, mailId: string) =>
    selected.get(accountId)?.has(mailId) ?? false
  const pageAllSelected =
    items.length > 0 &&
    items.every((item) => selected.get(item.account_id)?.has(item.id))

  /// The header checkbox acts on the page only. Widening to "every matching
  /// result" is the banner's job, where the action and its count are visible
  /// before it is clicked.
  const handleToggleAll = () => {
    switch (
      nextSelectAllAction({
        scopeActive: !!selectAllScope,
        pageAllSelected,
      })
    ) {
      case 'clear':
        setSelectAllScope(null)
        setSelected(new Map())
        return
      case 'deselect-page':
        setSelected((prev) => {
          const next = new Map(prev)
          for (const item of items) {
            const set = next.get(item.account_id)
            set?.delete(item.id)
            if (set && set.size === 0) next.delete(item.account_id)
          }
          return next
        })
        return
      case 'select-page':
        setSelected((prev) => {
          const next = new Map(prev)
          for (const item of items) {
            const set = new Set(next.get(item.account_id) || [])
            set.add(item.id)
            next.set(item.account_id, set)
          }
          return next
        })
    }
  }

  const columns: ColumnDef<EmailEnvelope>[] = [
    {
      accessorKey: "id",
      header: () => (
        <Checkbox
          checked={
            selectAllScope || pageAllSelected
              ? true
              : totalSelected > 0
                ? "indeterminate"
                : false
          }
          onCheckedChange={handleToggleAll}
          className="h-4 w-4"
          title={
            selectAllScope
              ? t('search.batchDelete.clearScope', 'Clear the selection')
              : undefined
          }
        />
      ),
      cell: ({ row }) => (
        <Checkbox
          checked={hasSelected(row.original.account_id, row.original.id)}
          onCheckedChange={() => toggleSelected(row.original.account_id, row.original.id)}
          onClick={(e) => e.stopPropagation()}
          className="h-4 w-4 shrink-0"
        />
      ),
      meta: { className: 'text-left text-sm', weight: 0.35 },
    },
    {
      accessorKey: "source",
      header: t('search.source'),
      cell: ({ row }) => {
        const { from, from_name, wire_from, account_email, account_name, mailbox_name, account_id, mailbox_id } = row.original;
        const { setFilter } = useSearchMessages();
        const accountPrefix = account_name || account_email.split('@')[0];//https://github.com/rustmailer/bichon/issues/306
        // A view's rows name the source account, which the viewer cannot filter
        // by — see `filterableAccounts`. The labels still show it (that is
        // where the message came from), they just stop being links.
        const canFilterAccount = filterableAccounts.has(account_id);

        return (
          <div className="flex flex-col min-w-0 group">
            <div
              className="cursor-pointer hover:text-primary transition-colors flex items-center gap-1.5"
              title={wire_from ? `via ${wire_from}` : undefined}
              onClick={(e) => {
                e.stopPropagation();
                setFilter((prev: any) => ({ ...prev, from: from }));
              }}
            >
              <LongText className="text-xs truncate">
                {formatSender(from_name, from)}
              </LongText>
            </div>

            <div className="flex items-center gap-1 mt-0.5 text-[10px] leading-none text-muted-foreground/70">
              <span
                className={cn(
                  "min-w-0 transition-colors",
                  canFilterAccount && "hover:text-primary cursor-pointer"
                )}
                onClick={canFilterAccount ? (e) => {
                  e.stopPropagation();
                  setFilter((prev: any) => ({ ...prev, account_ids: [account_id], mailbox_ids: undefined }));
                } : undefined}
              >
                <LongText
                  className="max-w-[90px]"
                  content={
                    account_name
                      ? `${account_name} — ${account_email}`
                      : account_email
                  }
                >
                  {accountPrefix}
                </LongText>
              </span>

              <span className="shrink-0 opacity-40">/</span>
              <span
                className={cn(
                  "min-w-0 transition-colors",
                  canFilterAccount && "hover:text-primary cursor-pointer"
                )}
                onClick={canFilterAccount ? (e) => {
                  e.stopPropagation();
                  setFilter((prev: any) => ({ ...prev, account_ids: [account_id], mailbox_ids: [mailbox_id] }));
                } : undefined}
              >
                <LongText className="max-w-[70px]">{mailbox_name}</LongText>
              </span>
            </div>
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 2.1 },
    },
    {
      accessorKey: "to",
      header: t('search.to'),
      cell: ({ row }) => {
        const recipients: string[] = row.original.to || [];
        const { setFilter } = useSearchMessages();
        const MAX_VISIBLE = 2;
        const visible = recipients.slice(0, MAX_VISIBLE);
        const hidden = recipients.slice(MAX_VISIBLE);

        const handleClick = (e: React.MouseEvent, email: string) => {
          e.stopPropagation();
          setFilter((prev: Record<string, any>) => ({ ...prev, to: email }));
        };

        return (
          <div className="group relative flex items-center w-full min-w-0 px-2 py-0.5 overflow-hidden">
            <div className="absolute left-0 top-0 bottom-0 w-[2px] bg-primary opacity-0 group-hover:opacity-100 transition-opacity" />
            <div className="text-xs flex items-center gap-x-1 min-w-0 flex-1 overflow-hidden">
              {visible.map((email, index) => (
                <span key={index} className="flex min-w-0 flex-1 items-center">
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <button
                        type="button"
                        onClick={(e) => handleClick(e, email)}
                        className="min-w-0 flex-1 truncate text-left hover:text-primary hover:underline transition-colors"
                      >
                        {email}
                      </button>
                    </TooltipTrigger>
                    <TooltipContent className="max-w-[320px] break-all">
                      {email}
                    </TooltipContent>
                  </Tooltip>
                  {index < visible.length - 1 && (
                    <span className="shrink-0 text-muted-foreground ml-0.5">,</span>
                  )}
                </span>
              ))}

              {hidden.length > 0 && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span
                      onClick={(e) => e.stopPropagation()}
                      className="inline-flex items-center justify-center rounded-full bg-muted text-muted-foreground px-1.5 py-0.5 text-[10px] leading-none cursor-default hover:bg-accent hover:text-accent-foreground transition-colors shrink-0"
                    >
                      +{hidden.length}
                    </span>
                  </TooltipTrigger>
                  <TooltipContent className="max-w-[480px] bg-popover text-popover-foreground border">
                    <div className="flex flex-col gap-1">
                      {hidden.map((email, idx) => (
                        <button
                          key={idx}
                          type="button"
                          onClick={(e) => handleClick(e, email)}
                          className="text-left text-xs px-1 py-0.5 rounded-sm hover:bg-accent hover:text-accent-foreground hover:underline transition-colors"
                        >
                          {email}
                        </button>
                      ))}
                    </div>
                  </TooltipContent>
                </Tooltip>
              )}
            </div>
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 1.3 }
    },
    {
      accessorKey: "subject",
      header: t('search.subject'),
      cell: ({ row }) => {
        const tags = row.original.tags ?? [];
        return (
          <div className="flex flex-col gap-1 py-0.5 min-w-0">
            <LongText className='text-xs font-medium truncate'>
              {row.original.subject}
            </LongText>
            {tags.length > 0 && (
              <LongText
                content={tags.join(', ')}
                className="flex items-center gap-1 overflow-hidden"
              >
                {tags.map((tag) => (
                  <span
                    key={tag}
                    className="inline-flex max-w-[140px] shrink-0 items-center truncate rounded-md bg-primary/15 px-2 py-0.5 text-[10px] font-semibold text-primary ring-1 ring-inset ring-primary/20"
                  >
                    {tag}
                  </span>
                ))}
              </LongText>
            )}
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 3.2 },
    },
    {
      id: "text_preview",
      header: t('search.preview'),
      cell: ({ row }) => {
        const preview = row.original.preview

        if (!preview) return null

        return (
          <HoverCard openDelay={200} closeDelay={150}>
            <HoverCardTrigger asChild>
              <button
                type="button"
                className="text-muted-foreground hover:text-primary transition"
                onClick={(e) => e.stopPropagation()}
              >
                <MessageSquareText size={16} />
              </button>
            </HoverCardTrigger>

            <HoverCardContent
              side="right"
              align="start"
              className="max-w-[520px] max-h-[420px] overflow-auto whitespace-pre-wrap text-xs leading-relaxed"
            >
              {preview}
            </HoverCardContent>
          </HoverCard>
        )
      },
      meta: { className: "text-center text-xs", weight: 0.8 },
      enableSorting: false,
    },
    {
      id: "attachment_count",
      header: () => <Paperclip size={16} />,
      cell: ({ row }) => <span className='text-xs'>{row.original.regular_attachment_count}</span>,
      meta: { className: 'text-left text-xs', weight: 0.6 },
    },
    {
      accessorKey: 'size',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('search.size')} />
      ),
      cell: ({ row }) => <span className='text-xs max-w-[40px]'>{formatBytes(row.original.size)}</span>,
      meta: { className: 'text-left text-xs', weight: 0.9 },
    },
    {
      accessorKey: 'date',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('search.date')} />
      ),
      cell: ({ row }) => {
        const date = new Date(row.original.date)
        const absolute = format(date, 'yyyy-MM-dd HH:mm')
        const relative = formatDistanceToNow(date, { addSuffix: true, locale })
        return (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className='block truncate text-xs'>
                {dateDisplay === 'absolute' ? absolute : relative}
              </span>
            </TooltipTrigger>
            <TooltipContent>
              {dateDisplay === 'absolute' ? relative : format(date, 'yyyy-MM-dd HH:mm:ss')}
            </TooltipContent>
          </Tooltip>
        )
      },
      meta: { className: 'text-left text-xs', weight: 1.4 },
    },
    {
      id: 'actions',
      header: t('users.columns.actions'),
      cell: DataTableRowActions,
      meta: { className: 'text-center text-xs', weight: 0.6 },
    },
  ]

  const toggleSelected = (accountId: number, mailId: string) => {
    // A row click while "all matching" is active is a deliberate narrowing:
    // drop the scope and start an explicit selection instead of silently
    // mixing the two models.
    if (selectAllScope) {
      setSelectAllScope(null)
      setSelected(new Map([[accountId, new Set([mailId])]]))
      return
    }
    setSelected(prev => {
      const next = new Map(prev)
      const set = new Set(next.get(accountId) || [])

      if (set.has(mailId)) {
        set.delete(mailId)
        if (set.size === 0) next.delete(accountId)
        else next.set(accountId, set)
      } else {
        set.add(mailId)
        next.set(accountId, set)
      }
      return next
    })
  }

  if (isLoading) {
    return (
      <div className="divide-y divide-border max-h-[calc(100vh-18rem)] overflow-hidden">
        {Array.from({ length: 30 }).map((_, i) => (
          <div key={i} className="flex items-center gap-2 px-2 py-1.5">
            <Skeleton className="h-3 w-3" />
            <Skeleton className="h-3 w-3 rounded-full" />
            <Skeleton className="h-3 flex-1" />
            <Skeleton className="h-2.5 w-16" />
          </div>
        ))}
      </div>
    )
  }

  return (
    <>
      <SearchTable
        data={items}
        columns={columns}
        onRowClick={(e, row) => {
          const target = e.target as HTMLElement
          if (target.closest('input[type="checkbox"], button')) return
          onEnvelopeChanged(row.original)
        }}
        setSortBy={setSortBy}
        setSortOrder={setSortOrder}
      >
        {(table) => {
          return <DataTableToolbar table={table} />
        }}

      </SearchTable>
      {(totalSelected > 0 || selectAllScope) && (
        <MailBulkActions
          selectAllMatchingCount={
            !selectAllScope && pageAllSelected && total > items.length
              ? total
              : undefined
          }
        />
      )}
    </>
  )
}
