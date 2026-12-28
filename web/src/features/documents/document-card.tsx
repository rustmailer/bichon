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
// Small grid card, modelled on Paperless-ngx's small-card display mode
// (document-card-small): a 180px thumbnail area on top, a tinted body line
// "Correspondent: Title", a footer with icon metadata rows (type / date /
// status) and a full-width group of outline icon buttons (open, preview,
// download). Tags sit top-right inside the thumbnail in normal flow (not an
// overlay) so they can never cover the invoice facts on the left.
import { getApiErrorMessage } from '@/lib/api-error'
import { useState } from 'react'
import type { MouseEvent } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import {
  Calendar,
  Download,
  Eye,
  EyeOff,
  File,
  FileText,
  Plus,
} from 'lucide-react'
import {
  get_document,
  type DocumentEntry,
  type DocumentOccurrence,
  type DocumentTag,
  type InvoiceFields,
} from '@/api/documents/api'
import { download_attachment } from '@/api/mailbox/envelope/api'
import AttachmentPreview from '@/features/attachment/attachment-preview'
import { toast } from '@/hooks/use-toast'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  StatusPill,
  TagChip,
  TagPicker,
  effectiveTitle,
  formatAmountNumber,
  formatMoney,
  subtypeLabel,
} from './shared'

function formatCardDate(iso?: string | null): string {
  if (!iso) return ''
  const date = new Date(`${iso}T00:00:00`)
  if (Number.isNaN(date.getTime())) return iso
  return date.toLocaleDateString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  })
}

/** Up to 3 tags stacked right-aligned, then "+N" (Paperless small card). */
function CardTags({
  tags,
  onTagClick,
}: {
  tags: DocumentTag[]
  onTagClick?: (tagId: number) => void
}) {
  if (tags.length === 0) return null
  return (
    <div className='flex max-w-[44%] shrink-0 flex-col items-end gap-0.5 text-right'>
      {tags.slice(0, 3).map((tag) => (
        <button
          key={tag.id}
          type='button'
          title={tag.name}
          onClick={(e) => {
            e.stopPropagation()
            onTagClick?.(tag.id)
          }}
          className='max-w-full rounded-full focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring'>
          <TagChip tag={tag} className='px-1.5 py-0 text-[10px] leading-4' />
        </button>
      ))}
      {tags.length > 3 && (
        <span className='rounded-full border bg-card/90 px-1.5 text-[10px] leading-4 text-muted-foreground'>
          +{tags.length - 3}
        </span>
      )}
    </div>
  )
}

/**
 * Thumbnail content for an invoice. Tags live in the same flex row as the
 * seller block, so the left facts and the right tags each get their own
 * column instead of overlapping.
 */
function InvoiceThumb({
  invoice,
  vat,
  tags,
  onTagClick,
}: {
  invoice: InvoiceFields
  /** Effective counterparty VAT (correspondent override wins). */
  vat?: string | null
  tags: DocumentTag[]
  onTagClick?: (tagId: number) => void
}) {
  const { t } = useTranslation()
  const currency = invoice.currency ?? null
  return (
    <div className='flex h-full flex-col justify-between p-2.5'>
      <div className='flex items-start justify-between gap-2'>
        <div className='min-w-0 flex-1'>
          <p className='truncate text-[11px] font-semibold leading-tight'>
            {invoice.counterparty_name ?? '—'}
          </p>
          <p className='mt-0.5 truncate font-mono text-[10px] leading-tight text-muted-foreground'>
            {invoice.document_number ?? ''}
          </p>
          {vat && (
            <p className='mt-0.5 truncate font-mono text-[10px] leading-tight text-muted-foreground'>
              {vat}
            </p>
          )}
          <p className='mt-0.5 truncate text-[10px] leading-tight text-muted-foreground'>
            {subtypeLabel(invoice.subtype)}
            {invoice.country_code ? ` · ${invoice.country_code}` : ''}
          </p>
        </div>
        <CardTags tags={tags} onTagClick={onTagClick} />
      </div>

      <div className='flex items-end justify-between gap-2'>
        <div className='min-w-0'>
          <p className='text-[10px] leading-none text-muted-foreground'>
            {t('documents.amountGross', 'Gross')}
          </p>
          <p className='mt-1 flex items-baseline gap-1 text-lg font-semibold leading-none tracking-tight tabular-nums'>
            <span className='truncate'>
              {formatAmountNumber(invoice.amount_gross_minor, currency)}
            </span>
            {currency && (
              <span className='text-[10px] font-medium text-muted-foreground'>
                {currency}
              </span>
            )}
          </p>
        </div>
        <div className='shrink-0 text-right text-[10px] leading-tight text-muted-foreground'>
          <p className='tabular-nums'>
            {t('documents.amountNet', 'Net')}{' '}
            {formatMoney(invoice.amount_net_minor, currency)}
          </p>
          <p className='tabular-nums'>
            {t('documents.amountTax', 'Tax')}{' '}
            {formatMoney(invoice.amount_tax_minor, currency)}
          </p>
        </div>
      </div>

      <div className='flex items-center justify-between gap-2 border-t border-dashed pt-1.5 text-[10px] leading-none text-muted-foreground'>
        <span className='truncate'>{invoice.buyer_name ?? ''}</span>
        <span className='shrink-0 tabular-nums'>
          {invoice.document_date ?? ''}
        </span>
      </div>
    </div>
  )
}

function FileThumb({
  label,
  tags,
  onTagClick,
}: {
  label: string
  tags: DocumentTag[]
  onTagClick?: (tagId: number) => void
}) {
  return (
    <div className='flex h-full flex-col p-2.5'>
      {tags.length > 0 && (
        <div className='flex justify-end'>
          <CardTags tags={tags} onTagClick={onTagClick} />
        </div>
      )}
      <div className='flex flex-1 flex-col items-center justify-center gap-1.5 text-center text-muted-foreground'>
        <FileText className='h-7 w-7' />
        <p className='max-w-full truncate text-[11px] font-medium text-foreground'>
          {label}
        </p>
      </div>
    </div>
  )
}

/** "Correspondent: Title" — the bold lead mirrors Paperless-ngx. */
function splitCardText(entry: DocumentEntry): { lead?: string; rest: string } {
  const corr = entry.effective?.correspondent_name ?? null
  const title = effectiveTitle(entry)
  if (!corr) return { rest: title }
  if (title.toLowerCase().startsWith(corr.toLowerCase())) {
    const rest = title.slice(corr.length).replace(/^[\s·:\-–—]+/, '')
    return { lead: corr, rest: rest ? `: ${rest}` : '' }
  }
  return { lead: corr, rest: `: ${title}` }
}

export function DocumentCard({
  entry,
  tags,
  canManage,
  selected,
  onToggleSelect,
  onOpen,
  onTagClick,
  onTypeClick,
}: {
  entry: DocumentEntry
  tags: DocumentTag[]
  canManage: boolean
  selected?: boolean
  onToggleSelect?: () => void
  onOpen: () => void
  onTagClick?: (tagId: number) => void
  onTypeClick?: (typeId: number) => void
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [previewOcc, setPreviewOcc] = useState<DocumentOccurrence | null>(null)

  const invoice = entry.invoice
  const type = entry.effective?.type
  const ownTags = entry.tags ?? []
  const attachedIds = ownTags.map((tag) => tag.id)
  const text = splitCardText(entry)
  const date = entry.effective?.document_date

  const loadDetail = () =>
    queryClient.fetchQuery({
      queryKey: ['document-detail', entry.account_id, entry.content_hash],
      queryFn: () => get_document(entry.account_id, entry.content_hash),
    })

  const handlePreview = async (e: MouseEvent) => {
    e.stopPropagation()
    try {
      const detail = await loadDetail()
      const occ = detail.occurrences?.[0]
      if (!occ) return
      setPreviewOcc(occ)
    } catch (error) {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    }
  }

  const handleDownload = async (e: MouseEvent) => {
    e.stopPropagation()
    try {
      const detail = await loadDetail()
      const occ = detail.occurrences?.[0]
      if (!occ) return
      await download_attachment(
        entry.account_id,
        occ.envelope_id,
        occ.content_hash,
        occ.filename ?? entry.content_hash
      )
    } catch (error) {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    }
  }

  return (
    <>
      <article
        onClick={onOpen}
        className='group flex h-full cursor-pointer flex-col overflow-hidden rounded-md border border-border bg-card shadow-sm transition-shadow hover:shadow-md'>
        {/* 180px thumbnail area; tags are laid out in-flow top-right */}
        <div className='relative h-[180px] shrink-0 overflow-hidden border-b bg-card'>
          {invoice ? (
            <InvoiceThumb
              invoice={invoice}
              vat={entry.effective?.correspondent_vat}
              tags={ownTags}
              onTagClick={onTagClick}
            />
          ) : (
            <FileThumb
              label={type?.name ?? t('documents.originManual', 'Manual')}
              tags={ownTags}
              onTagClick={onTagClick}
            />
          )}

          {/* Top-left tag control: revealed on hover / keyboard focus so it
              does not cover the thumbnail content at rest. */}
          {canManage && (
            <div
              className='pointer-events-none absolute left-0 top-0 z-10 rounded-br-md border-b border-r bg-card/95 p-1.5 opacity-0 transition-opacity focus-within:pointer-events-auto focus-within:opacity-100 group-hover:pointer-events-auto group-hover:opacity-100'
              onClick={(e) => e.stopPropagation()}>
              <TagPicker
                accountId={entry.account_id}
                contentHash={entry.content_hash}
                tags={tags}
                attachedIds={attachedIds}
                onChanged={() => undefined}
                trigger={
                  <Button
                    type='button'
                    variant='ghost'
                    size='icon'
                    aria-label={t('documents.addTag', 'Add tag')}
                    title={t('documents.addTag', 'Add tag')}
                    className='h-6 w-6'>
                    <Plus className='h-4 w-4' />
                  </Button>
                }
              />
            </div>
          )}
        </div>

        {/* card-body bg-light */}
        <div className='flex items-start gap-2 bg-muted/50 px-2.5 py-2'>
          {canManage && onToggleSelect && (
            <Checkbox
              checked={selected ?? false}
              onCheckedChange={() => onToggleSelect()}
              onClick={(e) => e.stopPropagation()}
              aria-label={t('documents.selectDocument', 'Select document')}
              className='mt-0.5'
            />
          )}
          <p className='break-words text-[13px] leading-snug'>
            {text.lead && (
              <span className='font-semibold text-primary'>{text.lead}</span>
            )}
            {text.rest}
          </p>
        </div>

        {/* card-footer: icon metadata rows + full-width outline button group */}
        <div className='flex flex-1 flex-col border-t border-border/60 bg-muted/30 px-2 pb-2 pt-1.5'>
          <div className='space-y-0.5 text-[11px] leading-tight text-muted-foreground'>
            {type && (
              <button
                type='button'
                title={t('accounts.type')}
                onClick={(e) => {
                  e.stopPropagation()
                  onTypeClick?.(type.id)
                }}
                className='flex w-full items-start gap-2 rounded-sm p-1 text-left transition-colors hover:text-primary focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring'>
                <File className='mt-px h-3 w-3 shrink-0' />
                <span className='min-w-0 break-words'>{type.name}</span>
              </button>
            )}
            {date && (
              <div className='flex items-start gap-2 p-1'>
                <Calendar className='mt-px h-3 w-3 shrink-0' />
                <span className='min-w-0'>{formatCardDate(date)}</span>
              </div>
            )}
            <div className='flex items-center gap-2 p-1'>
              <StatusPill status={entry.status} className='text-[11px]' />
            </div>
            {entry.hidden && (
              <div className='flex items-center gap-2 p-1 text-destructive'>
                <EyeOff className='h-3 w-3 shrink-0' />
                <span>{t('documents.hidden', 'Hidden')}</span>
              </div>
            )}
          </div>

          <div className='mt-auto flex w-full items-center gap-1.5 pt-2'>
            <Button
              type='button'
              variant='outline'
              size='sm'
              className='h-7 flex-1 px-0'
              aria-label={t('documents.openDetails', 'Open details')}
              title={t('documents.openDetails', 'Open details')}
              onClick={(e) => {
                e.stopPropagation()
                onOpen()
              }}>
              <FileText className='h-3.5 w-3.5' />
            </Button>
            <Button
              type='button'
              variant='outline'
              size='sm'
              className='h-7 flex-1 px-0'
              aria-label={t('attachment.preview')}
              title={t('attachment.preview')}
              onClick={handlePreview}>
              <Eye className='h-3.5 w-3.5' />
            </Button>
            <Button
              type='button'
              variant='outline'
              size='sm'
              className='h-7 flex-1 px-0'
              aria-label={t('attachment.download')}
              title={t('attachment.download')}
              onClick={handleDownload}>
              <Download className='h-3.5 w-3.5' />
            </Button>
          </div>
        </div>
      </article>

      {previewOcc && (
        <AttachmentPreview
          open
          onOpenChange={(open) => !open && setPreviewOcc(null)}
          accountId={entry.account_id}
          envelopeId={previewOcc.envelope_id}
          contentHash={entry.content_hash}
          contentType={previewOcc.content_type}
          fileName={previewOcc.filename ?? previewOcc.attachment_id}
        />
      )}
    </>
  )
}
