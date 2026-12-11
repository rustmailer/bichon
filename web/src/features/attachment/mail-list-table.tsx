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


import { dateFnsLocaleMap, formatBytes, formatSender } from "@/lib/utils"
import { format, formatDistanceToNow } from "date-fns"
import { Skeleton } from "@/components/ui/skeleton"
import { useAttachmentContext } from "./context"
import { useTranslation } from 'react-i18next'
import { enUS } from "date-fns/locale"
import { ColumnDef } from "@tanstack/react-table"
import LongText from "@/components/long-text"
import { DataTableColumnHeader } from "./table/data-table-column-header"
import { SearchTable } from "./table/table"
import { DataTableRowActions } from "./table/data-table-row-actions"
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { DataTableToolbar } from "./table/toolbar"
import { AttachmentModel } from "@/api/attachment/api"
import { useSearchAttachments } from "@/hooks/use-search-attachments"
import { AttachmentIcon } from "./attachment-icon"

interface MailListProps {
  items: AttachmentModel[]
  isLoading: boolean
  setSortBy: (sortBy: "DATE" | "SIZE" | "RELEVANCE") => void
  setSortOrder: (value: "desc" | "asc") => void
}

export function AttachmentListTable({
  items,
  isLoading,
  setSortBy,
  setSortOrder
}: MailListProps) {
  const { t, i18n } = useTranslation()

  const locale = dateFnsLocaleMap[i18n.language.toLowerCase()] ?? enUS
  const { setOpen, setCurrentAttachment, dateDisplay } = useAttachmentContext()

  const columns: ColumnDef<AttachmentModel>[] = [
    {
      accessorKey: "source",
      header: t('attachment.source'),
      cell: ({ row }) => {
        const { from, from_name, wire_from, account_email, mailbox_name, account_id, mailbox_id } = row.original;
        const { setFilter } = useSearchAttachments();
        const accountPrefix = account_email.split('@')[0];

        return (
          <div className="flex flex-col min-w-0 w-full group">
            <div
              className="cursor-pointer hover:text-primary transition-colors flex items-center gap-1.5 w-full min-w-0"
              title={wire_from ? `via ${wire_from}` : undefined}
              onClick={(e) => {
                e.stopPropagation();
                setFilter((prev: any) => ({ ...prev, from: from }));
              }}
            >
              <LongText className="text-xs min-w-0">
                {formatSender(from_name, from)}
              </LongText>
            </div>

            <div className="flex items-center gap-1 mt-0.5 text-[10px] leading-none text-muted-foreground/70 w-full min-w-0">
              <span
                className="truncate max-w-[90px] min-w-0 hover:text-primary cursor-pointer transition-colors"
                title={account_email}
                onClick={(e) => {
                  e.stopPropagation();
                  setFilter((prev: any) => ({ ...prev, account_ids: [account_id], mailbox_ids: undefined }));
                }}
              >
                {accountPrefix}
              </span>

              <span className="shrink-0 opacity-40">/</span>
              <LongText
                className="max-w-[70px] min-w-0 hover:text-primary cursor-pointer transition-colors"
                content={mailbox_name}
              >
                <span
                  onClick={(e) => {
                    e.stopPropagation();
                    setFilter((prev: any) => ({ ...prev, account_ids: [account_id], mailbox_ids: [mailbox_id] }));
                  }}
                >
                  {mailbox_name}
                </span>
              </LongText>
            </div>
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 2.2 }
    },
    {
      accessorKey: "subject",
      header: t('attachment.subject'),
      cell: ({ row }) => {
        const subject = row.original.subject || t('mail.noSubject');
        return (
          <div className="group relative flex items-center w-full min-w-0 h-full px-2 py-0.5 overflow-hidden">
            <div className="absolute left-0 top-0 bottom-0 w-[2px] bg-primary opacity-0 group-hover:opacity-100 transition-opacity" />
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                // Open by the row's account + envelope id, never by the
                // rendered subject (a message may have none).
                setCurrentAttachment(row.original);
                setOpen("display");
              }}
              className="w-full min-w-0 text-left text-xs hover:text-primary hover:underline transition-colors"
            >
              {/* LongText truncates with an ellipsis and shows the full
                  subject in a tooltip when the column is too narrow. */}
              <LongText contentClassName="max-w-sm whitespace-normal break-words">
                {subject}
              </LongText>
            </button>
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 3.0 },
    },
    {
      accessorKey: "name",
      header: t('attachment.name'),
      cell: ({ row }) => {
        const { name, content_type, is_message } = row.original;
        const safeName = name ?? "n/a";

        return (
          <div className="flex flex-col min-w-0 w-full py-0.5">
            <div className="flex items-center gap-2.5 w-full min-w-0">
              <AttachmentIcon
                contentType={content_type ?? ""}
                className="h-4 w-4 mt-0.5 shrink-0"
              />

              {is_message && <div className="group relative flex flex-1 items-center min-w-0 h-full px-2 py-0.5 overflow-hidden">
                <div className="absolute left-0 top-0 bottom-0 w-[2px] bg-primary opacity-0 group-hover:opacity-100 transition-opacity" />

                <div className="text-xs flex flex-wrap gap-x-1 min-w-0 flex-1">
                  <span className="flex items-center">
                    <button
                      type="button"
                      title={t('attachment.viewEmbeddedEmail')}
                      onClick={(e) => {
                        e.stopPropagation();
                        setCurrentAttachment(row.original);
                        setOpen("nested-eml");
                      }}
                      className="hover:text-primary hover:underline transition-colors truncate min-w-0 max-w-full"
                    >
                      <LongText>{safeName}</LongText>
                    </button>
                  </span>
                </div>
              </div>}
              {!is_message && <LongText className='min-w-0 flex-1 text-xs font-medium max-w-[320px] text-foreground/90'>
                {safeName}
              </LongText>}
            </div>
          </div>
        );
      },
      meta: { className: 'text-left text-xs', weight: 2.8 },
    },
    {
      accessorKey: 'content_type',
      header: t('attachment.type'),
      cell: ({ row }) => {
        const contentType = row.original.content_type;
        const shortContentType = contentType
          ? contentType.split('/').pop()?.toUpperCase().replace('X-', '')
          : 'UNK';
        return (
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="inline-block max-w-full truncate align-middle text-[10px] text-muted-foreground font-mono bg-muted px-1 py-0.5 rounded-sm">
                {shortContentType}
              </span>
            </TooltipTrigger>
            <TooltipContent>{contentType ?? 'UNK'}</TooltipContent>
          </Tooltip>
        );
      },
      meta: { className: 'text-left text-xs', weight: 0.8 },
    },
    {
      accessorKey: 'size',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('attachment.size')} />
      ),
      cell: ({ row }) => <span className='text-xs max-w-[40px]'>{formatBytes(row.original.size)}</span>,
      meta: { className: 'text-left text-xs', weight: 0.9 },
    },
    {
      accessorKey: 'date',
      header: ({ column }) => (
        <DataTableColumnHeader column={column} title={t('attachment.date')} />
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
      meta: { className: 'text-left text-xs', weight: 1.5 },
    },
    {
      id: 'actions',
      header: t('users.columns.actions'),
      cell: DataTableRowActions,
      meta: { className: 'text-left text-xs', weight: 0.65 },
    },
  ]

  if (isLoading) {
    return (
      <div className="divide-y divide-border">
        {Array.from({ length: 30 }).map((_, i) => (
          <div key={i} className="flex items-center gap-2 px-2 py-1.5">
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
          // Interactive elements handle their own clicks.
          if (target.closest('button, a, input, [role="menuitem"]')) return
          setCurrentAttachment(row.original)
          setOpen('display')
        }}
        setSortBy={setSortBy}
        setSortOrder={setSortOrder}
      >
        {(table) => {
          return <DataTableToolbar table={table} />
        }}

      </SearchTable>
    </>
  )
}
