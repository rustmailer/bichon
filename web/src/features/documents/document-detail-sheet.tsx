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
// Right-side detail sheet for one document entry: invoice slip, editable
// metadata with the tag editor, line items and source emails.
import { getApiErrorMessage } from '@/lib/api-error'
import { useEffect, useRef, useState } from 'react'
import type { ComponentProps, ReactNode } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Eye, Loader2, Mail, Plus, ReceiptText } from 'lucide-react'
import {
  add_document_tag,
  create_document_tag,
  get_document,
  list_correspondents,
  list_document_tags,
  list_document_types,
  remove_document_tag,
  update_document,
  type DocumentEntry,
  type DocumentOccurrence,
  type DocumentTag,
  type InvoiceFields,
  type UpdateDocumentRequest,
} from '@/api/documents/api'
import { useEnvelope } from '@/hooks/use-envelope'
import AttachmentPreview from '@/features/attachment/attachment-preview'
import AttachmentProvider from '@/features/attachment/context'
import { MailMessageView } from '@/features/attachment/mail-message-view'
import { toast } from '@/hooks/use-toast'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { DatePicker } from '@/components/date-picker'
import { formatYmd, parseYmd } from '@/lib/date'
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  Sheet,
  SheetContent,
  SheetFooter,
  SheetHeader,
} from '@/components/ui/sheet'
import { Textarea } from '@/components/ui/textarea'
import { cn } from '@/lib/utils'
import {
  StatusPill,
  TagChip,
  TagPicker,
  effectiveTitle,
  formatAmountNumber,
  formatBytes,
  formatDateTime,
  formatMoney,
  subtypeLabel,
} from './shared'

// Read-only context shim so the shared mail viewer can render inside the
// sheet without wiring the attachment page's dialog state.
const MAIL_VIEWER_CONTEXT = {
  open: null,
  setOpen: () => undefined,
  currentAttachment: undefined,
  setCurrentAttachment: () => undefined,
  toDelete: new Map(),
  setToDelete: () => undefined,
  deleteMailboxId: undefined,
  setDeleteMailboxId: () => undefined,
  selectedAccountId: undefined,
  setSelectedAccountId: () => undefined,
  selectedTags: [],
  sorting: [],
  setSorting: () => undefined,
  filter: {},
  setFilter: () => undefined,
  refetch: async () => undefined,
  isFetching: false,
  effectiveSort: 'DATE',
  handleTagToggle: () => undefined,
  dateDisplay: 'absolute',
  setDateDisplay: () => undefined,
} as unknown as ComponentProps<typeof AttachmentProvider>['value']

function MailDialog({
  accountId,
  envelopeId,
  onClose,
}: {
  accountId: number
  envelopeId: string
  onClose: () => void
}) {
  const { t } = useTranslation()
  const { data, isLoading, error } = useEnvelope(accountId, envelopeId)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent
        aria-describedby={undefined}
        className='w-full md:max-w-5xl max-h-[90vh] p-0'>
        <DialogHeader className='border-b px-5 py-4'>
          <DialogTitle>{t('mail.emailViewer')}</DialogTitle>
        </DialogHeader>
        <ScrollArea className='max-h-[calc(90vh-64px)]'>
          <div className='p-4'>
            {isLoading ? (
              <p className='text-sm text-muted-foreground'>
                {t('common.loading')}...
              </p>
            ) : error || !data ? (
              <p className='text-sm text-destructive'>
                {t('attachment.emailMessageNotFound')}
              </p>
            ) : (
              <AttachmentProvider value={MAIL_VIEWER_CONTEXT}>
                <MailMessageView envelope={data} showActions={false} />
              </AttachmentProvider>
            )}
          </div>
        </ScrollArea>
      </DialogContent>
    </Dialog>
  )
}

function Field({
  label,
  children,
  className,
}: {
  label: string
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn('space-y-1.5', className)}>
      <Label className='text-xs font-medium text-muted-foreground'>
        {label}
      </Label>
      {children}
    </div>
  )
}

/** The "paper slip": the extracted invoice facts laid out like an invoice. */
function InvoiceSlip({
  invoice,
  sellerVat,
}: {
  invoice: InvoiceFields
  /** Effective counterparty VAT (correspondent override wins). */
  sellerVat?: string | null
}) {
  const { t } = useTranslation()
  const currency = invoice.currency ?? null
  const warnings = invoice.payload?.warnings ?? []
  const facts: Array<[string, string]> = []
  if (invoice.document_date) {
    facts.push([t('documents.issueDate', 'Issue date'), invoice.document_date])
  }
  if (invoice.due_date) {
    facts.push([t('documents.dueDate', 'Due date'), invoice.due_date])
  }
  if (invoice.buyer_name) {
    facts.push([t('documents.buyer', 'Buyer'), invoice.buyer_name])
  }
  if (sellerVat) {
    facts.push([t('documents.sellerVat', 'Seller VAT'), sellerVat])
  }
  if (invoice.buyer_vat) {
    facts.push([t('documents.buyerVat', 'Buyer VAT'), invoice.buyer_vat])
  }
  if (invoice.line_count !== null && invoice.line_count !== undefined) {
    facts.push([t('documents.lines', 'Line items'), String(invoice.line_count)])
  }
  if (invoice.profile) {
    facts.push([t('documents.profile', 'Profile'), invoice.profile])
  }

  return (
    <section
      aria-label={t('documents.fields', 'Extracted invoice fields')}
      className='overflow-hidden rounded-lg border bg-card'>
      <div className='flex items-start justify-between gap-4 px-5 pb-3 pt-4'>
        <div className='min-w-0'>
          <p className='truncate text-sm font-semibold leading-tight'>
            {invoice.counterparty_name ?? '—'}
          </p>
          <div className='mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-xs text-muted-foreground'>
            {invoice.subtype && <span>{subtypeLabel(invoice.subtype)}</span>}
            {invoice.country_code && <span>{invoice.country_code}</span>}
          </div>
        </div>
        <div className='shrink-0 text-right'>
          <p className='text-[11px] text-muted-foreground'>
            {t('documents.number', 'Invoice number')}
          </p>
          <p className='mt-0.5 font-mono text-sm font-medium'>
            {invoice.document_number ?? '—'}
          </p>
        </div>
      </div>

      <div className='flex flex-wrap items-end justify-between gap-x-6 gap-y-3 px-5 pb-4'>
        <div className='min-w-0'>
          <p className='text-[11px] text-muted-foreground'>
            {t('documents.amountGross', 'Gross')}
          </p>
          <div className='mt-0.5 flex items-baseline gap-1.5'>
            <span className='text-3xl font-semibold tracking-tight tabular-nums'>
              {formatAmountNumber(invoice.amount_gross_minor, currency)}
            </span>
            {currency && (
              <span className='text-xs font-medium text-muted-foreground'>
                {currency}
              </span>
            )}
          </div>
        </div>
        <div className='flex gap-6 text-right text-xs'>
          <div>
            <p className='text-muted-foreground'>
              {t('documents.amountNet', 'Net')}
            </p>
            <p className='mt-0.5 font-medium tabular-nums'>
              {formatMoney(invoice.amount_net_minor, currency)}
            </p>
          </div>
          <div>
            <p className='text-muted-foreground'>
              {t('documents.amountTax', 'Tax')}
            </p>
            <p className='mt-0.5 font-medium tabular-nums'>
              {formatMoney(invoice.amount_tax_minor, currency)}
            </p>
          </div>
        </div>
      </div>

      {facts.length > 0 && (
        <>
          <div className='border-t border-dashed' />
          <dl className='grid grid-cols-2 gap-x-6 gap-y-3 px-5 py-4 sm:grid-cols-3'>
            {facts.map(([label, value]) => (
              <div key={label} className='min-w-0'>
                <dt className='text-[11px] text-muted-foreground'>{label}</dt>
                <dd
                  className='mt-0.5 truncate text-sm'
                  title={value}>
                  {value}
                </dd>
              </div>
            ))}
          </dl>
        </>
      )}

      {warnings.length > 0 && (
        <div className='border-t bg-amber-500/5 px-5 py-3'>
          <p className='text-xs font-medium text-amber-700 dark:text-amber-400'>
            {t('documents.warnings', 'Parser notes')}
          </p>
          <ul className='mt-1 list-disc space-y-0.5 pl-4 text-xs text-muted-foreground'>
            {warnings.map((warning, index) => (
              <li key={index}>{warning}</li>
            ))}
          </ul>
        </div>
      )}
    </section>
  )
}

function LineItems({ invoice }: { invoice: InvoiceFields }) {
  const { t } = useTranslation()
  const lines = invoice.payload?.lines ?? []
  if (lines.length === 0) return null
  return (
    <section className='space-y-2.5'>
      <h3 className='text-sm font-semibold'>
        {t('documents.lines', 'Line items')}
        <span className='ml-1.5 text-xs font-normal text-muted-foreground'>
          {lines.length}
        </span>
      </h3>
      <div className='overflow-x-auto rounded-lg border'>
        <table className='w-full text-sm'>
          <thead>
            <tr className='border-b bg-muted/30 text-left text-xs text-muted-foreground'>
              <th className='px-3 py-2 font-medium'>
                {t('documents.description', 'Description')}
              </th>
              <th className='px-3 py-2 text-right font-medium'>
                {t('documents.quantity', 'Qty')}
              </th>
              <th className='px-3 py-2 font-medium'>
                {t('documents.unit', 'Unit')}
              </th>
              <th className='px-3 py-2 text-right font-medium'>
                {t('documents.amountNet', 'Net')}
              </th>
            </tr>
          </thead>
          <tbody>
            {lines.map((line, index) => (
              <tr
                key={`${line.id ?? ''}-${index}`}
                className='border-b last:border-b-0'>
                <td className='max-w-[22rem] px-3 py-2'>
                  <span className='line-clamp-2'>
                    {line.description ?? line.id ?? '—'}
                  </span>
                </td>
                <td className='whitespace-nowrap px-3 py-2 text-right tabular-nums'>
                  {line.quantity ?? '—'}
                </td>
                <td className='whitespace-nowrap px-3 py-2 text-muted-foreground'>
                  {line.unit ?? '—'}
                </td>
                <td className='whitespace-nowrap px-3 py-2 text-right tabular-nums'>
                  {line.net_amount ?? '—'}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  )
}

export function DocumentDetailSheet({
  accountId,
  contentHash,
  accountEmail,
  canManage,
  onClose,
}: {
  accountId: number
  contentHash: string
  accountEmail?: string | null
  canManage: boolean
  onClose: () => void
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [note, setNote] = useState('')
  const [title, setTitle] = useState('')
  const [docDate, setDocDate] = useState('')
  const [corrId, setCorrId] = useState('')
  const [typeId, setTypeId] = useState('auto')
  const [status, setStatus] = useState<DocumentEntry['status']>('pending')
  const [hidden, setHidden] = useState(false)
  const [draftTags, setDraftTags] = useState<DocumentTag[]>([])
  const tempTagSeq = useRef(-1)
  const [previewOcc, setPreviewOcc] = useState<DocumentOccurrence | null>(null)
  const [mailOcc, setMailOcc] = useState<DocumentOccurrence | null>(null)

  const detailQuery = useQuery({
    queryKey: ['document-detail', accountId, contentHash],
    queryFn: () => get_document(accountId, contentHash),
  })
  const typesQuery = useQuery({
    queryKey: ['document-types', accountId],
    queryFn: () => list_document_types(accountId),
  })
  const tagsQuery = useQuery({
    queryKey: ['document-tags', accountId],
    queryFn: () => list_document_tags(accountId),
  })
  const correspondentsQuery = useQuery({
    queryKey: ['document-correspondents', accountId],
    queryFn: () => list_correspondents(accountId),
  })

  const detail = detailQuery.data
  const types = typesQuery.data ?? []
  const tags = tagsQuery.data ?? []
  const correspondents = correspondentsQuery.data ?? []

  useEffect(() => {
    if (!detail) return
    setTitle(detail.title ?? '')
    setDocDate(
      detail.document_date ?? detail.effective?.document_date ?? ''
    )
    setCorrId(detail.correspondent_id ? String(detail.correspondent_id) : '')
    setNote(detail.note ?? '')
    setTypeId(detail.type_id ? String(detail.type_id) : 'auto')
    setStatus(detail.status)
    setHidden(detail.hidden)
    setDraftTags((detail.tags ?? []).map((tag) => ({ ...tag })))
  }, [detail])

  const refresh = () => {
    queryClient.invalidateQueries({
      queryKey: ['document-detail', accountId, contentHash],
    })
    queryClient.invalidateQueries({ queryKey: ['document-tags', accountId] })
    queryClient.invalidateQueries({ queryKey: ['documents'] })
    queryClient.invalidateQueries({ queryKey: ['documents-meta'] })
  }

  const toggleDraftTag = (tag: DocumentTag) => {
    setDraftTags((prev) =>
      prev.some((item) => item.id === tag.id)
        ? prev.filter((item) => item.id !== tag.id)
        : [...prev, { ...tag }]
    )
  }

  const createDraftTag = (name: string, color: string) => {
    setDraftTags((prev) => [
      ...prev,
      { id: tempTagSeq.current--, name, color },
    ])
  }

  const saveMutation = useMutation({
    mutationFn: async (payload: {
      patch: UpdateDocumentRequest
      pendingTags: Array<{ name: string; color?: string | null }>
      addTagIds: number[]
      removeTagIds: number[]
    }) => {
      const createdIds: number[] = []
      for (const tag of payload.pendingTags) {
        const created = await create_document_tag(
          accountId,
          tag.name,
          tag.color ?? undefined
        )
        createdIds.push(created.id)
      }
      for (const tagId of [...payload.addTagIds, ...createdIds]) {
        await add_document_tag(accountId, contentHash, tagId)
      }
      for (const tagId of payload.removeTagIds) {
        await remove_document_tag(accountId, contentHash, tagId)
      }
      if (Object.keys(payload.patch).length > 0) {
        return update_document(accountId, contentHash, payload.patch)
      }
      return null
    },
    onSuccess: () => {
      refresh()
      toast({ title: t('documents.updated', 'Updated') })
    },
    onError: (error: unknown) => {
      toast({
        title: t('documents.updateFailed', 'Update failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    },
  })

  const invoice = detail?.invoice
  const occurrences = detail?.occurrences ?? []

  // Everything in the sheet edits a draft; one footer Save sends only the
  // fields that actually differ from the server copy.
  const desiredTitle = title.trim() || null
  const desiredNote = note.trim() || null
  const desiredDate = !docDate
    ? null
    : invoice?.document_date === docDate
      ? null
      : docDate
  const desiredTypeId = typeId === 'auto' ? null : Number(typeId)
  const desiredCorrId = corrId === '' || corrId === 'auto' ? null : Number(corrId)
  const patch: UpdateDocumentRequest = {}
  if (detail) {
    if (desiredTypeId !== (detail.type_id ?? null)) patch.type_id = desiredTypeId
    if (status !== detail.status) patch.status = status
    if (desiredCorrId !== (detail.correspondent_id ?? null)) {
      patch.correspondent_id = desiredCorrId
    }
    if (desiredDate !== (detail.document_date ?? null)) {
      patch.document_date = desiredDate
    }
    if (desiredTitle !== (detail.title ?? null)) patch.title = desiredTitle
    if (desiredNote !== (detail.note ?? null)) patch.note = desiredNote
    if (hidden !== detail.hidden) patch.hidden = hidden
  }
  const originalTagIds = (detail?.tags ?? []).map((tag) => tag.id)
  const draftExistingIds = draftTags
    .filter((tag) => tag.id >= 0)
    .map((tag) => tag.id)
  const addTagIds = draftExistingIds.filter(
    (id) => !originalTagIds.includes(id)
  )
  const removeTagIds = originalTagIds.filter(
    (id) => !draftExistingIds.includes(id)
  )
  const pendingTags = draftTags.filter((tag) => tag.id < 0)
  const saveDirty =
    Object.keys(patch).length > 0 ||
    addTagIds.length > 0 ||
    removeTagIds.length > 0 ||
    pendingTags.length > 0
  const pickerTags = (() => {
    const known = new Map<number, DocumentTag>()
    tags.forEach((tag) => known.set(tag.id, tag))
    draftTags.forEach((tag) => known.set(tag.id, tag))
    return [...known.values()]
  })()
  const headerType =
    typeId === 'auto'
      ? detail?.effective?.type
      : types.find((item) => String(item.id) === typeId)

  return (
    <Sheet open onOpenChange={(open) => !open && onClose()}>
      <SheetContent
        side='right'
        hideFullscreen
        aria-describedby={undefined}
        className='w-full overflow-hidden p-0 sm:max-w-2xl'>
        {detailQuery.isLoading ? (
          <div className='p-6 text-sm text-muted-foreground'>
            {t('common.loading')}...
          </div>
        ) : detailQuery.isError || !detail ? (
          <div className='p-6 text-sm text-destructive'>
            {t('documents.updateFailed', 'Failed to load document')}
          </div>
        ) : (
          <>
            <SheetHeader className='shrink-0 space-y-2.5 border-b px-6 pb-4 pr-20 pt-5 text-left'>
              <div className='flex flex-wrap items-center gap-x-3 gap-y-1.5'>
                <StatusPill status={status} />
                {headerType && (
                  <span className='rounded-md border px-1.5 py-0.5 text-xs font-medium'>
                    {headerType.name}
                  </span>
                )}
                <span className='text-xs text-muted-foreground'>
                  {detail.origin === 'auto'
                    ? t('documents.originAuto', 'Auto')
                    : t('documents.originManual', 'Manual')}
                </span>
                {hidden && (
                  <span className='rounded-md border border-destructive/40 px-1.5 py-0.5 text-xs font-medium text-destructive'>
                    {t('documents.hidden', 'Hidden')}
                  </span>
                )}
              </div>
              <h2 className='text-lg font-semibold leading-snug tracking-tight'>
                {desiredTitle ?? effectiveTitle(detail)}
              </h2>
              <div className='flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground'>
                {detail.effective?.correspondent_name && (
                  <span>{detail.effective.correspondent_name}</span>
                )}
                {detail.effective?.correspondent_vat && (
                  <span className='font-mono'>
                    {detail.effective.correspondent_vat}
                  </span>
                )}
                {accountEmail && <span>{accountEmail}</span>}
              </div>
            </SheetHeader>

            <ScrollArea className='min-h-0 flex-1'>
              <div className='space-y-8 px-6 py-5'>
                {invoice ? (
                  <InvoiceSlip
                    invoice={invoice}
                    sellerVat={detail.effective?.correspondent_vat}
                  />
                ) : (
                  <div className='flex items-center gap-3 rounded-lg border border-dashed px-4 py-3 text-sm text-muted-foreground'>
                    <ReceiptText className='h-4 w-4 shrink-0' />
                    {t(
                      'documents.noInvoiceFields',
                      'No extracted invoice fields for this entry'
                    )}
                  </div>
                )}

                <LineItems invoice={invoice ?? {}} />

                <section className='space-y-4'>
                  <h3 className='text-sm font-semibold'>
                    {t('documents.organize', 'Organize')}
                  </h3>
                  <div className='grid gap-4 sm:grid-cols-2'>
                    <Field label={t('accounts.type')}>
                      <Select value={typeId} onValueChange={setTypeId}>
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value='auto'>
                            {t('documents.typeAuto', 'Auto (from extractor)')}
                          </SelectItem>
                          {types.map((item) => (
                            <SelectItem key={item.id} value={String(item.id)}>
                              {item.name}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </Field>
                    <Field label={t('documents.status', 'Status')}>
                      <Select
                        value={status}
                        onValueChange={(v) =>
                          setStatus(v as DocumentEntry['status'])
                        }>
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {(['pending', 'processed', 'ignored'] as const).map(
                            (s) => (
                              <SelectItem key={s} value={s}>
                                {s === 'pending'
                                  ? t('documents.statusPending', 'Pending')
                                  : s === 'processed'
                                    ? t('documents.statusProcessed', 'Processed')
                                    : t('documents.statusIgnored', 'Ignored')}
                              </SelectItem>
                            )
                          )}
                        </SelectContent>
                      </Select>
                    </Field>
                    <Field label={t('documents.counterparty', 'Counterparty')}>
                      <Select
                        value={corrId || 'auto'}
                        onValueChange={(v) =>
                          setCorrId(v === 'auto' ? '' : v)
                        }>
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value='auto'>
                            {t('documents.typeAuto', 'Auto (from extractor)')}
                            {detail.effective?.correspondent_name
                              ? ` — ${detail.effective.correspondent_name}`
                              : ''}
                          </SelectItem>
                          {correspondents.map((c) => (
                            <SelectItem key={c.id} value={String(c.id)}>
                              {c.name}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </Field>
                    <Field label={t('documents.documentDate', 'Document date')}>
                      <DatePicker
                        selected={parseYmd(docDate)}
                        onSelect={(date) =>
                          setDocDate(date ? formatYmd(date) : '')
                        }
                        placeholder={t('documents.documentDate', 'Document date')}
                        className='w-full'
                      />
                      {invoice?.document_date &&
                        (docDate !== invoice.document_date ? (
                          <button
                            type='button'
                            onClick={() =>
                              setDocDate(invoice.document_date ?? '')
                            }
                            className='text-left text-[11px] text-primary hover:underline focus-visible:outline-none focus-visible:underline'>
                            {t('common.reset')}: {invoice.document_date}
                          </button>
                        ) : (
                          <p className='text-[11px] text-muted-foreground'>
                            {t('documents.typeAuto', 'Auto (from extractor)')}:{' '}
                            <span className='tabular-nums'>
                              {invoice.document_date}
                            </span>
                          </p>
                        ))}
                    </Field>
                  </div>
                  <Field label={t('documents.title', 'Title')}>
                    <Input
                      value={title}
                      placeholder={detail.effective?.title ?? ''}
                      onChange={(e) => setTitle(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') e.currentTarget.blur()
                      }}
                    />
                  </Field>

                  <Field label={t('analytics.tags', 'Tags')}>
                    <div className='flex flex-wrap items-center gap-1.5'>
                      {draftTags.map((tag) => (
                        <TagChip
                          key={tag.id}
                          tag={tag}
                          onRemove={() => toggleDraftTag(tag)}
                        />
                      ))}
                      {draftTags.length === 0 && (
                        <span className='text-xs text-muted-foreground'>
                          {t('documents.noTags', 'No tags')}
                        </span>
                      )}
                      {canManage && (
                        <TagPicker
                          accountId={accountId}
                          contentHash={contentHash}
                          tags={pickerTags}
                          attachedIds={draftTags.map((tag) => tag.id)}
                          onChanged={refresh}
                          onToggle={toggleDraftTag}
                          onCreate={createDraftTag}
                          trigger={
                            <Button
                              type='button'
                              variant='outline'
                              size='sm'
                              className='h-6 gap-1 rounded-full px-2 text-xs text-muted-foreground hover:text-foreground'>
                              <Plus className='h-3 w-3' />
                              {t('documents.addTag', 'Add tag')}
                            </Button>
                          }
                        />
                      )}
                    </div>
                  </Field>

                  <Field label={t('documents.note', 'Note')}>
                    <Textarea
                      value={note}
                      onChange={(e) => setNote(e.target.value)}
                      rows={2}
                      placeholder={t('documents.note', 'Note')}
                    />
                  </Field>
                </section>

                <section className='space-y-3'>
                  <h3 className='text-sm font-semibold'>
                    {t('documents.sources', 'Sources')}
                    <span className='ml-1.5 text-xs font-normal text-muted-foreground'>
                      {occurrences.length}
                    </span>
                  </h3>
                  <ul className='space-y-2'>
                    {occurrences.map((occ) => (
                      <li
                        key={`${occ.envelope_id}-${occ.attachment_id}`}
                        className='rounded-lg border p-3.5'>
                        <div className='flex flex-col gap-3 sm:flex-row sm:items-start'>
                          <div className='min-w-0 flex-1'>
                            <p className='break-words text-sm font-medium leading-snug'>
                              {occ.subject || '—'}
                            </p>
                            <p className='mt-0.5 truncate text-xs text-muted-foreground'>
                              {occ.from}
                            </p>
                            <div className='mt-1.5 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-foreground'>
                              <span className='tabular-nums'>
                                {formatDateTime(occ.date)}
                              </span>
                              {occ.filename && (
                                <span className='font-mono'>{occ.filename}</span>
                              )}
                              <span>{formatBytes(occ.size)}</span>
                            </div>
                          </div>
                          <div className='flex shrink-0 gap-1.5'>
                            <Button
                              size='sm'
                              variant='outline'
                              onClick={() => setPreviewOcc(occ)}>
                              <Eye className='h-3.5 w-3.5' />
                              {t('attachment.preview')}
                            </Button>
                            <Button
                              size='sm'
                              variant='ghost'
                              onClick={() => setMailOcc(occ)}>
                              <Mail className='h-3.5 w-3.5' />
                              {t('documents.openMail', 'Open email')}
                            </Button>
                          </div>
                        </div>
                      </li>
                    ))}
                  </ul>
                </section>
              </div>
            </ScrollArea>

            <SheetFooter className='shrink-0 flex-row items-center justify-between gap-2 border-t px-6 py-4 sm:justify-between'>
              <Button
                variant='outline'
                disabled={saveMutation.isPending}
                onClick={() => setHidden((value) => !value)}>
                {hidden
                  ? t('documents.unhide', 'Restore')
                  : t('documents.hide', 'Remove from library')}
              </Button>
              <div className='flex items-center gap-2'>
                <Button variant='secondary' onClick={onClose}>
                  {t('common.close')}
                </Button>
                <Button
                  disabled={!saveDirty || saveMutation.isPending}
                  onClick={() =>
                    saveMutation.mutate({
                      patch,
                      pendingTags: pendingTags.map((tag) => ({
                        name: tag.name,
                        color: tag.color,
                      })),
                      addTagIds,
                      removeTagIds,
                    })
                  }>
                  {saveMutation.isPending && (
                    <Loader2 className='h-4 w-4 animate-spin' />
                  )}
                  {t('common.save')}
                </Button>
              </div>
            </SheetFooter>
          </>
        )}
      </SheetContent>
      {previewOcc && (
        <AttachmentPreview
          open
          onOpenChange={(open) => !open && setPreviewOcc(null)}
          accountId={accountId}
          envelopeId={previewOcc.envelope_id}
          contentHash={contentHash}
          contentType={previewOcc.content_type}
          fileName={previewOcc.filename ?? previewOcc.attachment_id}
        />
      )}
      {mailOcc && (
        <MailDialog
          accountId={accountId}
          envelopeId={mailOcc.envelope_id}
          onClose={() => setMailOcc(null)}
        />
      )}
    </Sheet>
  )
}
