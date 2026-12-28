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
//
// Shared building blocks for the document library UI: formatting helpers,
// status/tag chips and the tag picker popover (find, toggle, create a tag in
// place). Used by the ledger page, the detail sheet, the add dialog and the
// manage-library dialog so every surface speaks the same visual language.
import { getApiErrorMessage } from '@/lib/api-error'
import { useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Check, Loader2, Plus, Tag as TagIcon, X } from 'lucide-react'
import {
  add_document_tag,
  create_document_tag,
  remove_document_tag,
  type DocumentEntry,
  type DocumentTag,
} from '@/api/documents/api'
import { toast } from '@/hooks/use-toast'
import { cn } from '@/lib/utils'
import { Input } from '@/components/ui/input'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'

/** Preset colors offered when a tag is created (readable in light and dark). */
export const TAG_PALETTE = [
  '#ef4444',
  '#f97316',
  '#f59e0b',
  '#84cc16',
  '#22c55e',
  '#14b8a6',
  '#06b6d4',
  '#3b82f6',
  '#6366f1',
  '#a855f7',
  '#ec4899',
  '#64748b',
]

export function currencyDigits(currency?: string | null): number {
  if (!currency) return 2
  try {
    return (
      new Intl.NumberFormat('en', {
        style: 'currency',
        currency: currency.toUpperCase(),
      }).resolvedOptions().maximumFractionDigits ?? 2
    )
  } catch {
    return 2
  }
}

export function formatMoney(
  minor?: number | null,
  currency?: string | null
): string {
  if (minor === null || minor === undefined) return '—'
  const digits = currencyDigits(currency)
  const value = minor / 10 ** digits
  if (currency) {
    try {
      return new Intl.NumberFormat(undefined, {
        style: 'currency',
        currency: currency.toUpperCase(),
      }).format(value)
    } catch {
      // unknown currency code: fall through to the plain number
    }
  }
  return value.toFixed(digits)
}

/** Bare formatted number without the currency symbol, for the invoice slip. */
export function formatAmountNumber(
  minor?: number | null,
  currency?: string | null
): string {
  if (minor === null || minor === undefined) return '—'
  const digits = currencyDigits(currency)
  const value = minor / 10 ** digits
  try {
    return new Intl.NumberFormat(undefined, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(value)
  } catch {
    return value.toFixed(digits)
  }
}

export function formatDateTime(ts?: number | null): string {
  if (!ts) return '—'
  return new Date(ts).toLocaleString()
}

export function formatBytes(bytes?: number | null): string {
  if (bytes === null || bytes === undefined) return '—'
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i += 1
  }
  return `${value >= 10 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`
}

export function subtypeLabel(subtype?: string | null): string {
  switch (subtype) {
    case 'ubl':
      return 'UBL 2.1'
    case 'cii':
      return 'CII'
    case 'zugferd_pdf':
      return 'ZUGFeRD PDF'
    case 'nfe':
      return 'NF-e'
    case 'nfce':
      return 'NFC-e'
    default:
      return subtype ? subtype.toUpperCase() : '—'
  }
}

export function effectiveTitle(entry: DocumentEntry): string {
  return (
    entry.effective?.title ??
    entry.title ??
    entry.invoice?.document_number ??
    entry.content_hash
  )
}

export function shortHash(hash?: string | null): string {
  if (!hash) return '—'
  return hash.length > 12 ? `${hash.slice(0, 12)}…` : hash
}

// ── tags ───────────────────────────────────────────────────────────────────

export function TagDot({
  color,
  className,
}: {
  color?: string | null
  className?: string
}) {
  return (
    <span
      aria-hidden='true'
      className={cn(
        'inline-block h-2 w-2 shrink-0 rounded-full',
        !color && 'bg-muted-foreground/40',
        className
      )}
      style={color ? { backgroundColor: color } : undefined}
    />
  )
}

export function TagChip({
  tag,
  onRemove,
  className,
}: {
  tag: DocumentTag
  onRemove?: () => void
  className?: string
}) {
  const { t } = useTranslation()
  return (
    <span
      className={cn(
        'inline-flex max-w-full items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs leading-5',
        !tag.color && 'border-border bg-muted/50 text-foreground',
        className
      )}
      style={
        tag.color
          ? {
              borderColor: `${tag.color}66`,
              backgroundColor: `${tag.color}14`,
            }
          : undefined
      }>
      <TagDot color={tag.color} />
      <span className='truncate'>{tag.name}</span>
      {onRemove && (
        <button
          type='button'
          aria-label={`${t('common.remove')} ${tag.name}`}
          onClick={(e) => {
            e.stopPropagation()
            onRemove()
          }}
          className='-mr-0.5 rounded-full p-0.5 opacity-60 transition-opacity hover:opacity-100 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring'>
          <X className='h-3 w-3' />
        </button>
      )}
    </span>
  )
}

export function TagColorPicker({
  value,
  onChange,
  className,
}: {
  value: string
  onChange: (color: string) => void
  className?: string
}) {
  const { t } = useTranslation()
  return (
    <div
      role='radiogroup'
      aria-label={t('documents.tagColor', 'Color')}
      className={cn('flex flex-wrap items-center gap-1.5', className)}>
      {TAG_PALETTE.map((color) => (
        <button
          key={color}
          type='button'
          role='radio'
          aria-checked={value === color}
          aria-label={color}
          onClick={() => onChange(color)}
          className={cn(
            'h-4 w-4 rounded-full ring-offset-2 ring-offset-background transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
            value === color && 'ring-2 ring-foreground/70'
          )}
          style={{ backgroundColor: color }}
        />
      ))}
    </div>
  )
}

/**
 * Popover for attaching / detaching tags on one document, with inline tag
 * creation: typing a name that does not exist yet offers "Create …" with a
 * color choice, then creates the tag and attaches it in one step.
 */
export function TagPicker({
  accountId,
  contentHash,
  tags,
  attachedIds,
  trigger,
  align = 'end',
  side = 'bottom',
  onChanged,
  onToggle,
  onCreate,
}: {
  accountId: number
  contentHash: string
  tags: DocumentTag[]
  attachedIds: number[]
  trigger: ReactNode
  align?: 'start' | 'center' | 'end'
  side?: 'top' | 'bottom' | 'left' | 'right'
  onChanged: () => void
  /** Deferred mode: report the toggle instead of mutating immediately. */
  onToggle?: (tag: DocumentTag) => void
  /** Deferred mode: report a new tag (name, color) instead of creating it. */
  onCreate?: (name: string, color: string) => void
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [open, setOpen] = useState(false)
  const [filter, setFilter] = useState('')
  const [color, setColor] = useState(TAG_PALETTE[0])

  const sortedTags = useMemo(
    () => [...tags].sort((a, b) => a.name.localeCompare(b.name)),
    [tags]
  )
  const needle = filter.trim()
  const needleLower = needle.toLowerCase()
  const visible = sortedTags.filter(
    (tag) => !needleLower || tag.name.toLowerCase().includes(needleLower)
  )
  const exactMatch = sortedTags.some(
    (tag) => tag.name.trim().toLowerCase() === needleLower
  )

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: ['document-tags'] })
    queryClient.invalidateQueries({ queryKey: ['documents'] })
    queryClient.invalidateQueries({ queryKey: ['documents-meta'] })
    queryClient.invalidateQueries({ queryKey: ['document-detail', accountId] })
    onChanged()
  }

  const toggleMutation = useMutation({
    mutationFn: (tag: DocumentTag) =>
      attachedIds.includes(tag.id)
        ? remove_document_tag(accountId, contentHash, tag.id)
        : add_document_tag(accountId, contentHash, tag.id),
    onSuccess: invalidate,
    onError: (error: unknown) => {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    },
  })

  const createMutation = useMutation({
    mutationFn: async () => {
      const created = await create_document_tag(accountId, needle, color)
      await add_document_tag(accountId, contentHash, created.id)
      return created
    },
    onSuccess: () => {
      toast({ title: t('documents.tagCreated', 'Tag created') })
      setFilter('')
      setOpen(false)
      invalidate()
    },
    onError: (error: unknown) => {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    },
  })

  const handleToggle = (tag: DocumentTag) => {
    if (onToggle) {
      onToggle(tag)
      return
    }
    toggleMutation.mutate(tag)
  }

  const handleCreate = () => {
    if (onCreate) {
      onCreate(needle, color)
      setFilter('')
      setOpen(false)
      return
    }
    createMutation.mutate()
  }

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (!next) setFilter('')
      }}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        align={align}
        side={side}
        collisionPadding={8}
        className='w-64 p-0'
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.stopPropagation()}>
        <div className='flex items-center gap-2 border-b px-3'>
          <TagIcon className='h-3.5 w-3.5 shrink-0 text-muted-foreground' />
          <Input
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder={t('documents.searchTags', 'Find or create a tag')}
            className='h-9 border-0 px-0 text-sm shadow-none focus-visible:ring-0'
            aria-label={t('documents.searchTags', 'Find or create a tag')}
          />
        </div>
        <ScrollArea
          className='p-1'
          style={{
            // Radix needs a definite height; cap the list at ~8 rows.
            height: `${Math.min(Math.max(visible.length, 1) * 34 + 8, 224)}px`,
          }}
          viewportClassName='[&>div]:!block [&>div]:!w-full [&>div]:!min-w-0'>
          {visible.length === 0 ? (
            <p className='px-2 py-3 text-xs text-muted-foreground'>
              {t('tag.no_tags_found', 'No tags found')}
            </p>
          ) : (
            visible.map((tag) => {
              const attached = attachedIds.includes(tag.id)
              return (
                <button
                  key={tag.id}
                  type='button'
                  disabled={!onToggle && toggleMutation.isPending}
                  onClick={() => handleToggle(tag)}
                  className='flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm transition-colors hover:bg-accent focus-visible:outline-none focus-visible:bg-accent disabled:opacity-60'>
                  <TagDot color={tag.color} />
                  <span className='min-w-0 flex-1 truncate'>{tag.name}</span>
                  {attached && (
                    <Check className='h-3.5 w-3.5 shrink-0 text-primary' />
                  )}
                </button>
              )
            })
          )}
        </ScrollArea>
        {needle && !exactMatch && (
          <div className='space-y-2 border-t p-2.5'>
            <p className='text-xs text-muted-foreground'>
              {t('documents.newTag', 'New tag')}
            </p>
            <TagColorPicker value={color} onChange={setColor} />
            <button
              type='button'
              disabled={!onCreate && createMutation.isPending}
              onClick={handleCreate}
              className='flex w-full items-center justify-center gap-1.5 rounded-md bg-primary px-2 py-1.5 text-xs font-medium text-primary-foreground transition-colors hover:bg-primary/90 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring disabled:opacity-60'>
              {createMutation.isPending ? (
                <Loader2 className='h-3.5 w-3.5 animate-spin' />
              ) : (
                <Plus className='h-3.5 w-3.5' />
              )}
              {t('documents.createTagNamed', {
                name: needle,
                defaultValue: `Create “${needle}”`,
              })}
            </button>
          </div>
        )}
      </PopoverContent>
    </Popover>
  )
}

// ── status ─────────────────────────────────────────────────────────────────

const STATUS_META: Record<
  DocumentEntry['status'],
  { dot: string; text: string; key: string; fallback: string }
> = {
  pending: {
    dot: 'bg-amber-500',
    text: 'text-muted-foreground',
    key: 'documents.statusPending',
    fallback: 'Pending',
  },
  processed: {
    dot: 'bg-emerald-500',
    text: 'text-foreground',
    key: 'documents.statusProcessed',
    fallback: 'Processed',
  },
  ignored: {
    dot: 'bg-zinc-400',
    text: 'text-muted-foreground',
    key: 'documents.statusIgnored',
    fallback: 'Ignored',
  },
}

export function useStatusLabel() {
  const { t } = useTranslation()
  return (status: string) => {
    const meta = STATUS_META[status as DocumentEntry['status']]
    return meta ? t(meta.key, meta.fallback) : status
  }
}

export function StatusPill({
  status,
  className,
}: {
  status: DocumentEntry['status']
  className?: string
}) {
  const { t } = useTranslation()
  const meta = STATUS_META[status]
  if (!meta) return <span className={className}>{status}</span>
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1.5 whitespace-nowrap text-xs font-medium',
        meta.text,
        className
      )}>
      <span className={cn('h-1.5 w-1.5 rounded-full', meta.dot)} />
      {t(meta.key, meta.fallback)}
    </span>
  )
}
