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
// Dialog for manually adding an attachment to the document library. Any file
// can be collected; the user picks a type, optional counterparty/date/tags
// (and can create a new tag right here).
import { getApiErrorMessage } from '@/lib/api-error'
import { useEffect, useMemo, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { z } from 'zod'
import { FileText, Plus } from 'lucide-react'
import {
  add_document,
  list_correspondents,
  list_document_tags,
  list_document_types,
} from '@/api/documents/api'
import { toast } from '@/hooks/use-toast'
import useMinimalAccountList from '@/hooks/use-minimal-account-list'
import { ManageDocumentsDialog } from './manage-documents-dialog'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import { VirtualizedSelect } from '@/components/virtualized-select'
import { DatePicker } from '@/components/date-picker'
import { formatYmd, parseYmd } from '@/lib/date'
import { cn } from '@/lib/utils'
import { TagDot } from './shared'

export function AddToDocumentsDialog({
  open,
  onOpenChange,
  accountId,
  contentHash,
  filename,
  defaultDocumentDate,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  accountId: number
  contentHash: string
  filename: string
  defaultDocumentDate?: string
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const formSchema = useMemo(
    () =>
      z.object({
        title: z
          .string()
          .trim()
          .min(1, { message: t('validation.required') }),
        typeId: z
          .string()
          .min(1, { message: t('validation.required') }),
        documentDate: z
          .string()
          .refine(
            (value) => value === '' || /^\d{4}-\d{2}-\d{2}$/.test(value),
            { message: t('validation.required') }
          ),
        correspondentId: z.string(),
        tagIds: z.array(z.number()),
      }),
    [t]
  )
  const [submitAttempted, setSubmitAttempted] = useState(false)
  const [touchedTitle, setTouchedTitle] = useState(false)
  const [touchedType, setTouchedType] = useState(false)
  const [manageOpen, setManageOpen] = useState(false)
  const { minimalList } = useMinimalAccountList()
  const accounts = useMemo(
    () => (minimalList ?? []).map((acc) => ({ id: acc.id, email: acc.email })),
    [minimalList]
  )
  const [typeId, setTypeId] = useState<string>('')
  const [title, setTitle] = useState<string>(filename)
  const [documentDate, setDocumentDate] = useState<string>('')
  const [correspondentId, setCorrespondentId] = useState<string>('')
  const [tagIds, setTagIds] = useState<number[]>([])

  useEffect(() => {
    if (open) {
      setTypeId('')
      setTitle(filename)
      setDocumentDate(defaultDocumentDate ?? '')
      setCorrespondentId('')
      setTagIds([])
      setSubmitAttempted(false)
      setTouchedTitle(false)
      setTouchedType(false)
      setManageOpen(false)
    }
  }, [open, filename, defaultDocumentDate])

  const typesQuery = useQuery({
    queryKey: ['document-types', accountId],
    queryFn: () => list_document_types(accountId),
    enabled: open,
  })
  const tagsQuery = useQuery({
    queryKey: ['document-tags', accountId],
    queryFn: () => list_document_tags(accountId),
    enabled: open,
  })
  const correspondentsQuery = useQuery({
    queryKey: ['document-correspondents', accountId],
    queryFn: () => list_correspondents(accountId),
    enabled: open,
  })

  const types = useMemo(() => typesQuery.data ?? [], [typesQuery.data])
  const tags = useMemo(() => tagsQuery.data ?? [], [tagsQuery.data])
  const correspondents = useMemo(
    () => correspondentsQuery.data ?? [],
    [correspondentsQuery.data]
  )
  const typeOptions = useMemo(
    () => types.map((item) => ({ value: String(item.id), label: item.name })),
    [types]
  )
  const correspondentOptions = useMemo(
    () => [
      { value: 'none', label: t('common.none') },
      ...correspondents.map((c) => ({ value: String(c.id), label: c.name })),
    ],
    [correspondents, t]
  )
  const tagOptions = useMemo(
    () =>
      tags.map((tag) => ({
        value: String(tag.id),
        label: tag.name,
        color: tag.color || undefined,
      })),
    [tags]
  )
  const selectHeight = (count: number) => {
    const content = count * 35 + 9
    return `min(${content}px, clamp(8rem, calc(var(--radix-popover-content-available-height, 320px) - 3rem), 16rem))`
  }

  // Preselect the built-in "other" type for manually collected files; fall
  // back to it if the selected type was removed in the library manager.
  useEffect(() => {
    if (types.length === 0) return
    const stillExists =
      typeId !== '' && types.some((item) => String(item.id) === typeId)
    if (!stillExists) {
      const other = types.find((item) => item.slug === 'other')
      setTypeId(other ? String(other.id) : String(types[0].id))
    }
  }, [types, typeId])
  useEffect(() => {
    if (
      correspondentId !== '' &&
      correspondentsQuery.data !== undefined &&
      !correspondents.some((c) => String(c.id) === correspondentId)
    ) {
      setCorrespondentId('')
    }
  }, [correspondents, correspondentsQuery.data, correspondentId])

  const parsedForm = formSchema.safeParse({
    title,
    typeId,
    documentDate: documentDate.trim(),
    correspondentId,
    tagIds,
  })
  const fieldErrors = parsedForm.success
    ? {}
    : parsedForm.error.flatten().fieldErrors
  const titleError =
    (submitAttempted || touchedTitle) && fieldErrors.title
      ? fieldErrors.title[0]
      : undefined
  const typeError =
    (submitAttempted || touchedType) && fieldErrors.typeId
      ? fieldErrors.typeId[0]
      : undefined
  const dateError = fieldErrors.documentDate?.[0]

  type AddFormValues = z.infer<typeof formSchema>
  const addMutation = useMutation({
    mutationFn: (values: AddFormValues) =>
      add_document({
        account_id: accountId,
        content_hash: contentHash,
        type_id: values.typeId ? Number(values.typeId) : undefined,
        title: values.title.trim() || undefined,
        correspondent_id: values.correspondentId
          ? Number(values.correspondentId)
          : undefined,
        document_date: values.documentDate.trim() || undefined,
        tag_ids: values.tagIds,
      }),
    onSuccess: () => {
      toast({ title: t('documents.added', 'Added to library') })
      queryClient.invalidateQueries({ queryKey: ['documents'] })
      queryClient.invalidateQueries({ queryKey: ['documents-meta'] })
      queryClient.invalidateQueries({
        queryKey: ['document-detail', accountId, contentHash],
      })
      onOpenChange(false)
    },
    onError: (error: unknown) => {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    },
  })

  const toggleTag = (id: number) => {
    setTagIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    )
  }

  const handleSubmit = () => {
    setSubmitAttempted(true)
    if (!parsedForm.success) return
    addMutation.mutate(parsedForm.data)
  }

  return (
    <div className='contents' onClick={(e) => e.stopPropagation()}>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (manageOpen && !next) return
          onOpenChange(next)
        }}>
        <DialogContent
          aria-describedby={undefined}
          className='flex max-h-[90vh] w-full flex-col gap-3 overflow-hidden p-6 sm:max-w-lg'>
        <DialogHeader className='shrink-0 pr-14'>
          <DialogTitle>
            {t('documents.addToLibrary', 'Add to library')}
          </DialogTitle>
        </DialogHeader>
        <ScrollArea
          className='min-h-0 flex-1'
          viewportClassName='[&>div]:!block [&>div]:!w-full [&>div]:!min-w-0'>
        <div className='min-w-0 space-y-4 py-1 pl-1 pr-2'>
          <div className='flex items-center gap-2 rounded-md border bg-muted/30 px-3 py-2 text-xs text-muted-foreground'>
            <FileText className='h-3.5 w-3.5 shrink-0' />
            <span className='truncate font-mono'>{filename}</span>
          </div>

          <div className='space-y-1.5'>
            <Label className='text-xs font-medium text-muted-foreground'>
              {t('documents.title', 'Title')}
              <span className='ml-0.5 text-destructive'>*</span>
            </Label>
            <Input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onBlur={() => setTouchedTitle(true)}
              aria-invalid={Boolean(titleError)}
              aria-required='true'
              className={cn(titleError && 'border-destructive')}
            />
            {titleError && (
              <p className='text-xs text-destructive'>{titleError}</p>
            )}
          </div>

          <div className='grid gap-4 sm:grid-cols-2'>
            <div className='space-y-1.5'>
              <Label className='text-xs font-medium text-muted-foreground'>
                {t('accounts.type')}
                <span className='ml-0.5 text-destructive'>*</span>
              </Label>
              <VirtualizedSelect
                options={typeOptions}
                value={typeId}
                onSelectOption={(selected) => {
                  const next = selected[0]
                  if (next !== undefined) {
                    setTypeId(next)
                    setTouchedType(true)
                  }
                }}
                isLoading={typesQuery.isLoading}
                placeholder={t('accounts.type')}
                searchPlaceholder={t('common.search')}
                className={cn(
                  'h-9 w-full text-sm font-normal',
                  typeError && 'border-destructive'
                )}
                inputClassName='text-xs'
                itemClassName='text-xs'
                itemHeight={35}
                height={selectHeight(typeOptions.length)}
                scrollArea
                tooltipOnOverflow
                noItemsComponent={
                  <div className='py-2 text-center text-xs text-muted-foreground'>
                    {t('common.noData')}
                  </div>
                }
              />
              {typeError && (
                <p className='text-xs text-destructive'>{typeError}</p>
              )}
            </div>
            <div className='space-y-1.5'>
              <Label className='text-xs font-medium text-muted-foreground'>
                {t('documents.documentDate', 'Document date')}
              </Label>
              <DatePicker
                selected={parseYmd(documentDate)}
                onSelect={(date) =>
                  setDocumentDate(date ? formatYmd(date) : '')
                }
                placeholder={t('documents.documentDate', 'Document date')}
                className={cn('w-full', dateError && 'border-destructive')}
              />
              {dateError && (
                <p className='text-xs text-destructive'>{dateError}</p>
              )}
            </div>
          </div>

          <div className='space-y-1.5'>
            <Label className='text-xs font-medium text-muted-foreground'>
              {t('documents.counterparty', 'Counterparty')}
            </Label>
            <VirtualizedSelect
              options={correspondentOptions}
              value={correspondentId || 'none'}
              onSelectOption={(selected) => {
                const next = selected[0]
                if (next !== undefined) {
                  setCorrespondentId(next === 'none' ? '' : next)
                }
              }}
              isLoading={correspondentsQuery.isLoading}
              placeholder={t('documents.counterparty', 'Counterparty')}
              searchPlaceholder={t('common.search')}
              className='h-9 w-full text-sm font-normal'
              inputClassName='text-xs'
              itemClassName='text-xs'
              itemHeight={35}
              height={selectHeight(correspondentOptions.length)}
              scrollArea
              tooltipOnOverflow
              noItemsComponent={
                <div className='py-2 text-center text-xs text-muted-foreground'>
                  {t('common.noData')}
                </div>
              }
            />
          </div>

          <div className='space-y-2'>
            <Label className='text-xs font-medium text-muted-foreground'>
              {t('analytics.tags')}
            </Label>
            {tags.length > 10 ? (
              <VirtualizedSelect
                multiple
                options={tagOptions}
                value={tagIds.map(String)}
                onSelectOption={(values) => setTagIds(values.map(Number))}
                isLoading={tagsQuery.isLoading}
                placeholder={t('analytics.tags')}
                searchPlaceholder={t('common.search')}
                className='h-9 w-full text-sm font-normal'
                inputClassName='text-xs'
                itemClassName='text-xs'
                itemHeight={35}
                height={selectHeight(tagOptions.length)}
                scrollArea
                tooltipOnOverflow
                noItemsComponent={
                  <div className='py-2 text-center text-xs text-muted-foreground'>
                    {t('common.noData')}
                  </div>
                }
              />
            ) : (
            <div className='flex flex-wrap gap-1.5'>
              {tags.map((tag) => {
                const selected = tagIds.includes(tag.id)
                return (
                  <button
                    key={tag.id}
                    type='button'
                    aria-pressed={selected}
                    onClick={() => toggleTag(tag.id)}
                    className={cn(
                      'inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs leading-5 transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
                      selected
                        ? 'border-primary/60 bg-primary/10 font-medium text-foreground'
                        : 'border-input text-muted-foreground hover:bg-accent hover:text-foreground'
                    )}>
                    <TagDot color={tag.color} />
                    {tag.name}
                  </button>
                )
              })}
              {tags.length === 0 && (
                <span className='text-xs text-muted-foreground'>
                  {t('documents.noTags', 'No tags')}
                </span>
              )}
            </div>
            )}
          </div>
          <div className='flex items-center justify-between gap-2 pt-1'>
            <button
              type='button'
              onClick={() => setManageOpen(true)}
              className='inline-flex items-center gap-1 text-xs text-primary hover:underline focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring'>
              <Plus className='h-3 w-3' />
              {t('documents.manage', 'Manage library')}
            </button>
            <div className='flex items-center gap-2'>
              <Button variant='outline' onClick={() => onOpenChange(false)}>
                {t('common.cancel')}
              </Button>
              <Button
                onClick={handleSubmit}
                disabled={addMutation.isPending || !contentHash}>
                {addMutation.isPending ? t('common.loading') : t('common.add')}
              </Button>
            </div>
          </div>
        </div>
        </ScrollArea>
        </DialogContent>
      </Dialog>
      {manageOpen && (
        <ManageDocumentsDialog
          open={manageOpen}
          onOpenChange={setManageOpen}
          accounts={accounts}
          initialAccountId={accountId}
        />
      )}
    </div>
  )
}
