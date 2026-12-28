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
// Per-account dictionaries for the document library: document types,
// correspondents and tags. Creating them is account-scoped and requires
// data:manage. The account is picked inside the dialog so it can always be
// opened, even when the page is filtered to "all accounts".
import { getApiErrorMessage } from '@/lib/api-error'
import { useEffect, useMemo, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { z } from 'zod'
import { Loader2, Plus, Search } from 'lucide-react'
import {
  create_correspondent,
  create_document_tag,
  create_document_type,
  delete_correspondent,
  delete_document_tag,
  delete_document_type,
  list_correspondents_page,
  list_document_tags,
  list_document_types,
  merge_correspondent,
  update_correspondent,
  update_document_tag,
  update_document_type,
} from '@/api/documents/api'
import { toast } from '@/hooks/use-toast'
import { Button } from '@/components/ui/button'
import {
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
} from '@/components/ui/sheet'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { TablePagination } from '@/components/pagination'
import { VirtualizedSelect } from '@/components/virtualized-select'
import { TagChip, TAG_PALETTE, TagColorPicker } from './shared'

type ManageTab = 'types' | 'correspondents' | 'tags'
const DICT_PAGE_SIZE = 10

export function ManageDocumentsDialog({
  open,
  onOpenChange,
  accounts,
  initialAccountId,
  initialTab = 'types',
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  accounts: { id: number; email: string }[]
  initialAccountId?: number
  initialTab?: ManageTab
}) {
  const { t } = useTranslation()
  const queryClient = useQueryClient()
  const [accountId, setAccountId] = useState<string>(
    initialAccountId !== undefined
      ? String(initialAccountId)
      : accounts[0]
        ? String(accounts[0].id)
        : ''
  )
  const [tab, setTab] = useState<ManageTab>(initialTab)
  const [typeSlug, setTypeSlug] = useState('')
  const [typeName, setTypeName] = useState('')
  const [corrName, setCorrName] = useState('')
  const [corrVat, setCorrVat] = useState('')
  const [tagName, setTagName] = useState('')
  const [tagColor, setTagColor] = useState(TAG_PALETTE[0])
  const [editingTypeId, setEditingTypeId] = useState<number | null>(null)
  const [editTypeName, setEditTypeName] = useState('')
  const [editingCorrId, setEditingCorrId] = useState<number | null>(null)
  const [editCorrName, setEditCorrName] = useState('')
  const [editCorrVat, setEditCorrVat] = useState('')
  const [mergeTargetId, setMergeTargetId] = useState('')
  const [editingTagId, setEditingTagId] = useState<number | null>(null)
  const [editTagName, setEditTagName] = useState('')
  const [editTagColor, setEditTagColor] = useState(TAG_PALETTE[0])
  const [typeSearch, setTypeSearch] = useState('')
  const [tagSearch, setTagSearch] = useState('')
  const [corrSearchInput, setCorrSearchInput] = useState('')
  const [corrSearch, setCorrSearch] = useState('')
  const [typePageIndex, setTypePageIndex] = useState(0)
  const [typePageSize, setTypePageSize] = useState(DICT_PAGE_SIZE)
  const [tagPageIndex, setTagPageIndex] = useState(0)
  const [tagPageSize, setTagPageSize] = useState(DICT_PAGE_SIZE)
  const [corrPageIndex, setCorrPageIndex] = useState(0)
  const [corrPageSize, setCorrPageSize] = useState(DICT_PAGE_SIZE)
  const [addOpen, setAddOpen] = useState(false)
  const [addErrors, setAddErrors] = useState<{
    slug?: string
    typeName?: string
    corrName?: string
    tagName?: string
  }>({})
  const [confirmState, setConfirmState] = useState<{
    description: string
    warning?: string
    action?: () => void
  } | null>(null)

  const account = accountId ? Number(accountId) : undefined
  const accountOptions = useMemo(
    () => accounts.map((acc) => ({ value: String(acc.id), label: acc.email })),
    [accounts]
  )
  const accountListHeight = useMemo(() => {
    const contentHeight = accountOptions.length * 35 + 9
    return `min(${contentHeight}px, clamp(8rem, calc(var(--radix-popover-content-available-height, 320px) - 3rem), 20rem))`
  }, [accountOptions.length])

  const typesQuery = useQuery({
    queryKey: ['document-types', account],
    queryFn: () => list_document_types(account as number),
    enabled: open && account !== undefined,
  })
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setCorrSearch(corrSearchInput.trim())
      setCorrPageIndex(0)
    }, 250)
    return () => window.clearTimeout(timer)
  }, [corrSearchInput])
  const corrQuery = useQuery({
    queryKey: [
      'document-correspondents',
      account,
      'manage',
      corrPageIndex,
      corrPageSize,
      corrSearch,
    ],
    queryFn: () =>
      list_correspondents_page(account as number, {
        q: corrSearch || undefined,
        page: corrPageIndex + 1,
        page_size: corrPageSize,
      }),
    enabled: open && account !== undefined,
  })
  const tagsQuery = useQuery({
    queryKey: ['document-tags', account],
    queryFn: () => list_document_tags(account as number),
    enabled: open && account !== undefined,
  })

  const types = useMemo(() => typesQuery.data ?? [], [typesQuery.data])
  const correspondents = corrQuery.data?.items ?? []
  const correspondentsTotal = corrQuery.data?.total_items ?? 0
  const tags = useMemo(() => tagsQuery.data ?? [], [tagsQuery.data])
  const filteredTypes = useMemo(() => {
    const needle = typeSearch.trim().toLowerCase()
    if (!needle) return types
    return types.filter(
      (item) =>
        item.name.toLowerCase().includes(needle) ||
        item.slug.toLowerCase().includes(needle)
    )
  }, [types, typeSearch])
  const filteredTags = useMemo(() => {
    const needle = tagSearch.trim().toLowerCase()
    if (!needle) return tags
    return tags.filter((tag) => tag.name.toLowerCase().includes(needle))
  }, [tags, tagSearch])
  const typePageCount = Math.max(1, Math.ceil(filteredTypes.length / typePageSize))
  const tagPageCount = Math.max(1, Math.ceil(filteredTags.length / tagPageSize))
  const corrPageCount = Math.max(1, Math.ceil(correspondentsTotal / corrPageSize))
  const pagedTypes = filteredTypes.slice(
    typePageIndex * typePageSize,
    (typePageIndex + 1) * typePageSize
  )
  const pagedTags = filteredTags.slice(
    tagPageIndex * tagPageSize,
    (tagPageIndex + 1) * tagPageSize
  )
  useEffect(() => {
    if (typePageIndex > typePageCount - 1) {
      setTypePageIndex(Math.max(0, typePageCount - 1))
    }
  }, [typePageIndex, typePageCount])
  useEffect(() => {
    if (tagPageIndex > tagPageCount - 1) {
      setTagPageIndex(Math.max(0, tagPageCount - 1))
    }
  }, [tagPageIndex, tagPageCount])
  useEffect(() => {
    if (corrPageIndex > corrPageCount - 1) {
      setCorrPageIndex(Math.max(0, corrPageCount - 1))
    }
  }, [corrPageIndex, corrPageCount])

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: ['document-types'] })
    queryClient.invalidateQueries({ queryKey: ['document-correspondents'] })
    queryClient.invalidateQueries({ queryKey: ['document-tags'] })
    queryClient.invalidateQueries({ queryKey: ['documents'] })
    queryClient.invalidateQueries({ queryKey: ['documents-meta'] })
  }

  const toastError = (error: unknown) => {
    toast({
      title: t('common.op_failed'),
      description: getApiErrorMessage(error),
      variant: 'destructive',
    })
  }
  const toastCreated = () => {
    toast({ title: t('documents.created', 'Created') })
  }

  const createTypeMutation = useMutation({
    mutationFn: () => create_document_type(account as number, typeSlug, typeName),
    onSuccess: () => {
      setTypeSlug('')
      setTypeName('')
      setAddOpen(false)
      setAddErrors({})
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const createCorrMutation = useMutation({
    mutationFn: () =>
      create_correspondent(
        account as number,
        corrName,
        corrVat.trim() || undefined
      ),
    onSuccess: () => {
      setCorrName('')
      setCorrVat('')
      setAddOpen(false)
      setAddErrors({})
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const createTagMutation = useMutation({
    mutationFn: () => create_document_tag(account as number, tagName, tagColor),
    onSuccess: () => {
      setTagName('')
      setAddOpen(false)
      setAddErrors({})
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })

  const updateTypeMutation = useMutation({
    mutationFn: (vars: { id: number; name: string }) =>
      update_document_type(vars.id, vars.name),
    onSuccess: () => {
      setEditingTypeId(null)
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const deleteTypeMutation = useMutation({
    mutationFn: (id: number) => delete_document_type(id),
    onSuccess: () => {
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const updateCorrMutation = useMutation({
    mutationFn: (vars: { id: number; name: string; vatId: string }) =>
      update_correspondent(vars.id, {
        name: vars.name,
        vat_id: vars.vatId.trim() || null,
      }),
    onSuccess: () => {
      setEditingCorrId(null)
      setMergeTargetId('')
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const deleteCorrMutation = useMutation({
    mutationFn: (id: number) => delete_correspondent(id),
    onSuccess: () => {
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const mergeCorrMutation = useMutation({
    mutationFn: (vars: { sourceId: number; targetId: number }) =>
      merge_correspondent(vars.sourceId, vars.targetId),
    onSuccess: () => {
      setEditingCorrId(null)
      setMergeTargetId('')
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const updateTagMutation = useMutation({
    mutationFn: (vars: { id: number; name: string; color: string }) =>
      update_document_tag(vars.id, { name: vars.name, color: vars.color }),
    onSuccess: () => {
      setEditingTagId(null)
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })
  const deleteTagMutation = useMutation({
    mutationFn: (id: number) => delete_document_tag(id),
    onSuccess: () => {
      toastCreated()
      invalidate()
    },
    onError: toastError,
  })

  const requestConfirm = (
    description: string,
    action?: () => void,
    warning?: string
  ) => {
    setConfirmState({ description, action, warning })
  }

  const tagNameExists = tags.some(
    (tag) => tag.name.trim().toLowerCase() === tagName.trim().toLowerCase()
  )

  const closeAddDialog = () => {
    setAddOpen(false)
    setTypeSlug('')
    setTypeName('')
    setCorrName('')
    setCorrVat('')
    setTagName('')
    setAddErrors({})
  }

  const requiredString = () =>
    z
      .string()
      .trim()
      .min(1, { message: t('validation.required') })

  const submitAdd = () => {
    if (tab === 'types') {
      const parsed = z
        .object({
          slug: requiredString(),
          name: requiredString(),
        })
        .safeParse({ slug: typeSlug, name: typeName })
      if (!parsed.success) {
        const fe = parsed.error.flatten().fieldErrors
        setAddErrors({ slug: fe.slug?.[0], typeName: fe.name?.[0] })
        return
      }
      setAddErrors({})
      createTypeMutation.mutate()
    } else if (tab === 'correspondents') {
      const parsed = z
        .object({ name: requiredString(), vat: z.string() })
        .safeParse({ name: corrName, vat: corrVat })
      if (!parsed.success) {
        const fe = parsed.error.flatten().fieldErrors
        setAddErrors({ corrName: fe.name?.[0] })
        return
      }
      setAddErrors({})
      createCorrMutation.mutate()
    } else {
      const parsed = z
        .object({ name: requiredString() })
        .safeParse({ name: tagName })
      if (!parsed.success) {
        const fe = parsed.error.flatten().fieldErrors
        setAddErrors({ tagName: fe.name?.[0] })
        return
      }
      if (tagNameExists) {
        setAddErrors({
          tagName: t('documents.tagExists', 'A tag with this name already exists'),
        })
        return
      }
      setAddErrors({})
      createTagMutation.mutate()
    }
  }

  const addLabel =
    tab === 'types'
      ? t('accounts.type')
      : tab === 'correspondents'
        ? t('documents.counterparty', 'Counterparty')
        : t('analytics.tags')

  const onAccountChange = (value: string) => {
    setAccountId(value)
    setTypeSlug('')
    setTypeName('')
    setCorrName('')
    setCorrVat('')
    setTagName('')
    setEditingTypeId(null)
    setEditingCorrId(null)
    setMergeTargetId('')
    setEditingTagId(null)
    setTypeSearch('')
    setTagSearch('')
    setCorrSearchInput('')
    setCorrSearch('')
    setTypePageIndex(0)
    setTagPageIndex(0)
    setCorrPageIndex(0)
  }

  return (
    <>
    <Sheet
      open={open}
      onOpenChange={(next) => {
        if (!next) closeAddDialog()
        onOpenChange(next)
      }}>
      <SheetContent
        side='right'
        aria-describedby={undefined}
        className='flex h-full w-full flex-col gap-0 overflow-hidden p-0 sm:max-w-4xl'>
        <SheetHeader className='border-b px-6 py-4 pr-24'>
          <div className='flex w-full items-center justify-between gap-2'>
            <SheetTitle>{t('documents.manage', 'Manage library')}</SheetTitle>
            <Button
              size='sm'
              className='h-8 shrink-0'
              onClick={() => setAddOpen(true)}>
              <Plus className='h-4 w-4' />
              {t('common.add')}
            </Button>
          </div>
        </SheetHeader>

        <div className='px-6 pt-4'>
        <div className='space-y-1.5'>
          <Label className='text-xs font-medium text-muted-foreground'>
            {t('common.account')}
          </Label>
          <VirtualizedSelect
            options={accountOptions}
            value={accountId}
            onSelectOption={(selected) => {
              const next = selected[0]
              if (next !== undefined) onAccountChange(next)
            }}
            isLoading={false}
            disabled={accounts.length === 0}
            placeholder={t('common.account')}
            searchPlaceholder={t(
              'mailboxView.searchAccounts',
              'Search accounts...'
            )}
            className='h-9 w-full text-xs font-normal sm:max-w-md'
            inputClassName='text-xs'
            itemClassName='text-xs'
            itemHeight={35}
            height={accountListHeight}
            scrollArea
            tooltipOnOverflow
            noItemsComponent={
              <div className='py-2 text-center text-xs text-muted-foreground'>
                {t('mailboxView.noAccountsFound', 'No matching accounts.')}
              </div>
            }
          />
          <p className='pt-1 text-xs leading-relaxed text-muted-foreground'>
            {t(
              'documents.manageHint',
              'Types, correspondents and tags belong to one account. Tags created here can be attached from the list or the details panel.'
            )}
          </p>
        </div>
        </div>

        <Tabs
          value={tab}
          onValueChange={(value) => {
            setTab(value as ManageTab)
            setAddOpen(false)
            setAddErrors({})
          }}
          className='mt-4 flex min-h-0 flex-1 flex-col'>
          <div className='px-6'>
            <TabsList className='grid w-full grid-cols-3'>
              <TabsTrigger value='types'>{t('accounts.type')}</TabsTrigger>
              <TabsTrigger value='correspondents'>
                {t('documents.counterparty', 'Counterparty')}
              </TabsTrigger>
              <TabsTrigger value='tags'>{t('analytics.tags')}</TabsTrigger>
            </TabsList>
          </div>

          <ScrollArea
            className='mt-4 min-h-0 flex-1'
            viewportClassName='[&>div]:!block [&>div]:!w-full [&>div]:!min-w-0'>
            <div className='w-full min-w-0 px-6 pb-6 pt-1'>
              <TabsContent value='types' className='mt-0 space-y-3'>
                <div className='relative'>
                  <Search className='pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground' />
                  <Input
                    value={typeSearch}
                    onChange={(e) => {
                      setTypeSearch(e.target.value)
                      setTypePageIndex(0)
                    }}
                    placeholder={t('common.search')}
                    className='h-9 pl-8'
                  />
                </div>
                <div className='divide-y rounded-lg border'>
                  {filteredTypes.length === 0 ? (
                    <p className='px-3 py-5 text-center text-xs text-muted-foreground'>
                      {t('common.noData')}
                    </p>
                  ) : (
                    pagedTypes.map((item) => (
                      <div
                        key={item.id}
                        className='flex items-center justify-between gap-2 px-3 py-2 text-sm'>
                        {editingTypeId === item.id ? (
                          <div className='flex flex-1 items-center gap-2'>
                            <Input
                              value={editTypeName}
                              onChange={(e) => setEditTypeName(e.target.value)}
                              className='h-8'
                            />
                            <Button
                              size='sm'
                              className='h-8'
                              disabled={
                                !editTypeName.trim() ||
                                updateTypeMutation.isPending
                              }
                              onClick={() =>
                                updateTypeMutation.mutate({
                                  id: item.id,
                                  name: editTypeName.trim(),
                                })
                              }>
                              {t('common.save')}
                            </Button>
                            <Button
                              size='sm'
                              variant='ghost'
                              className='h-8'
                              onClick={() => setEditingTypeId(null)}>
                              {t('common.cancel')}
                            </Button>
                          </div>
                        ) : (
                          <>
                            <div className='min-w-0'>
                              <p className='truncate font-medium'>{item.name}</p>
                              <p className='truncate font-mono text-xs text-muted-foreground'>
                                {item.slug}
                              </p>
                            </div>
                            {item.builtin ? (
                              <span className='shrink-0 rounded border px-1.5 py-0.5 text-[11px] text-muted-foreground'>
                                {t('documents.builtin', 'Built-in')}
                              </span>
                            ) : (
                              <div className='flex shrink-0 items-center gap-1'>
                                <Button
                                  size='sm'
                                  variant='ghost'
                                  className='h-7 px-2 text-xs'
                                  onClick={() => {
                                    setEditingTypeId(item.id)
                                    setEditTypeName(item.name)
                                  }}>
                                  {t('common.edit')}
                                </Button>
                                <Button
                                  size='sm'
                                  variant='ghost'
                                  className='h-7 px-2 text-xs text-destructive hover:text-destructive'
                                  disabled={deleteTypeMutation.isPending}
                                  onClick={() => {
                                    const count = item.document_count ?? 0
                                    if (count > 0) {
                                      requestConfirm(
                                        `${t('common.delete')} ${item.name}?`,
                                        undefined,
                                        t('documents.deleteTypeWarning', {
                                          count,
                                        })
                                      )
                                    } else {
                                      requestConfirm(
                                        `${t('common.delete')} ${item.name}?`,
                                        () => deleteTypeMutation.mutate(item.id)
                                      )
                                    }
                                  }}>
                                  {t('common.delete')}
                                </Button>
                              </div>
                            )}
                          </>
                        )}
                      </div>
                    ))
                  )}
                </div>
                {filteredTypes.length > 10 && (
                  <TablePagination
                    totalItems={filteredTypes.length}
                    pageIndex={typePageIndex}
                    pageSize={typePageSize}
                    hasNextPage={() => typePageIndex + 1 < typePageCount}
                    setPageIndex={setTypePageIndex}
                    setPageSize={(size) => {
                      setTypePageSize(size)
                      setTypePageIndex(0)
                    }}
                    pageSizeOptions={[10, 20, 50]}
                  />
                )}
              </TabsContent>

              <TabsContent value='correspondents' className='mt-0 space-y-3'>
                <div className='relative'>
                  <Search className='pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground' />
                  <Input
                    value={corrSearchInput}
                    onChange={(e) => {
                      setCorrSearchInput(e.target.value)
                      setCorrPageIndex(0)
                    }}
                    placeholder={t('common.search')}
                    className='h-9 pl-8'
                  />
                </div>
                <div className='divide-y rounded-lg border'>
                  {correspondents.length === 0 ? (
                    <p className='px-3 py-5 text-center text-xs text-muted-foreground'>
                      {t('common.noData')}
                    </p>
                  ) : (
                    correspondents.map((c) => (
                      <div
                        key={c.id}
                        className='flex items-start justify-between gap-2 px-3 py-2 text-sm'>
                        {editingCorrId === c.id ? (
                          <div className='flex-1 space-y-2'>
                            <div className='flex flex-wrap items-center gap-2'>
                              <Input
                                value={editCorrName}
                                onChange={(e) =>
                                  setEditCorrName(e.target.value)
                                }
                                className='h-8 min-w-32 flex-1'
                              />
                              <Input
                                value={editCorrVat}
                                onChange={(e) =>
                                  setEditCorrVat(e.target.value)
                                }
                                placeholder={t('documents.vatId', 'VAT ID')}
                                className='h-8 w-32'
                              />
                              <Button
                                size='sm'
                                className='h-8'
                                disabled={
                                  !editCorrName.trim() ||
                                  updateCorrMutation.isPending
                                }
                                onClick={() =>
                                  updateCorrMutation.mutate({
                                    id: c.id,
                                    name: editCorrName.trim(),
                                    vatId: editCorrVat,
                                  })
                                }>
                                {t('common.save')}
                              </Button>
                              <Button
                                size='sm'
                                variant='ghost'
                                className='h-8'
                                onClick={() => {
                                  setEditingCorrId(null)
                                  setMergeTargetId('')
                                }}>
                                {t('common.cancel')}
                              </Button>
                            </div>
                            {correspondents.some((o) => o.id !== c.id) && (
                              <div className='flex flex-wrap items-center gap-2'>
                                <Select
                                  value={mergeTargetId}
                                  onValueChange={setMergeTargetId}>
                                  <SelectTrigger className='h-8 w-48 text-xs'>
                                    <SelectValue
                                      placeholder={t('documents.counterparty')}
                                    />
                                  </SelectTrigger>
                                  <SelectContent>
                                    {correspondents
                                      .filter((o) => o.id !== c.id)
                                      .map((o) => (
                                        <SelectItem
                                          key={o.id}
                                          value={String(o.id)}>
                                          {o.name}
                                        </SelectItem>
                                      ))}
                                  </SelectContent>
                                </Select>
                                <Button
                                  size='sm'
                                  variant='outline'
                                  className='h-8'
                                  disabled={
                                    !mergeTargetId ||
                                    mergeCorrMutation.isPending
                                  }
                                  onClick={() => {
                                    const targetName =
                                      correspondents.find(
                                        (o) => String(o.id) === mergeTargetId
                                      )?.name ?? mergeTargetId
                                    requestConfirm(
                                      `${c.name} → ${targetName}`,
                                      () =>
                                        mergeCorrMutation.mutate({
                                          sourceId: c.id,
                                          targetId: Number(mergeTargetId),
                                        }),
                                      t('documents.mergeCorrespondentWarning', {
                                        source: c.name,
                                        target: targetName,
                                      })
                                    )
                                  }}>
                                  {t('common.confirm')}
                                </Button>
                              </div>
                            )}
                          </div>
                        ) : (
                          <>
                            <div className='min-w-0'>
                              <p className='truncate font-medium'>{c.name}</p>
                              <div className='flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground'>
                                {c.vat_id && (
                                  <span className='font-mono'>{c.vat_id}</span>
                                )}
                                {typeof c.document_count === 'number' && (
                                  <span>
                                    {c.document_count}
                                    {' · '}
                                    {t('documents.title', 'Title')}
                                  </span>
                                )}
                              </div>
                            </div>
                            <div className='flex shrink-0 items-center gap-1'>
                              <Button
                                size='sm'
                                variant='ghost'
                                className='h-7 px-2 text-xs'
                                onClick={() => {
                                  setEditingCorrId(c.id)
                                  setEditCorrName(c.name)
                                  setEditCorrVat(c.vat_id ?? '')
                                  setMergeTargetId('')
                                }}>
                                {t('common.edit')}
                              </Button>
                              <Button
                                size='sm'
                                variant='ghost'
                                className='h-7 px-2 text-xs text-destructive hover:text-destructive'
                                disabled={deleteCorrMutation.isPending}
                                onClick={() => {
                                  const count = c.document_count ?? 0
                                  if (count > 0) {
                                    requestConfirm(
                                      `${t('common.delete')} ${c.name}?`,
                                      undefined,
                                      t(
                                        'documents.deleteCorrespondentInUse',
                                        { count }
                                      )
                                    )
                                  } else {
                                    requestConfirm(
                                      `${t('common.delete')} ${c.name}?`,
                                      () => deleteCorrMutation.mutate(c.id)
                                    )
                                  }
                                }}>
                                {t('common.delete')}
                              </Button>
                            </div>
                          </>
                        )}
                      </div>
                    ))
                  )}
                </div>
                {correspondentsTotal > 10 && (
                  <TablePagination
                    totalItems={correspondentsTotal}
                    pageIndex={corrPageIndex}
                    pageSize={corrPageSize}
                    hasNextPage={() => corrPageIndex + 1 < corrPageCount}
                    setPageIndex={setCorrPageIndex}
                    setPageSize={(size) => {
                      setCorrPageSize(size)
                      setCorrPageIndex(0)
                    }}
                    pageSizeOptions={[10, 20, 50]}
                  />
                )}
              </TabsContent>

              <TabsContent value='tags' className='mt-0 space-y-3'>
                <div className='relative'>
                  <Search className='pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground' />
                  <Input
                    value={tagSearch}
                    onChange={(e) => {
                      setTagSearch(e.target.value)
                      setTagPageIndex(0)
                    }}
                    placeholder={t('common.search')}
                    className='h-9 pl-8'
                  />
                </div>
                <div className='divide-y rounded-lg border'>
                  {filteredTags.length === 0 ? (
                    <p className='px-3 py-5 text-center text-xs text-muted-foreground'>
                      {t('documents.noTags', 'No tags')}
                    </p>
                  ) : (
                    pagedTags.map((tag) => (
                      <div
                        key={tag.id}
                        className='flex items-center justify-between gap-2 px-3 py-2 text-sm'>
                        {editingTagId === tag.id ? (
                          <div className='flex flex-1 flex-wrap items-center gap-2'>
                            <Input
                              value={editTagName}
                              onChange={(e) => setEditTagName(e.target.value)}
                              className='h-8 min-w-24 flex-1'
                            />
                            <TagColorPicker
                              value={editTagColor}
                              onChange={setEditTagColor}
                            />
                            <Button
                              size='sm'
                              className='h-8'
                              disabled={
                                !editTagName.trim() ||
                                updateTagMutation.isPending
                              }
                              onClick={() =>
                                updateTagMutation.mutate({
                                  id: tag.id,
                                  name: editTagName.trim(),
                                  color: editTagColor,
                                })
                              }>
                              {t('common.save')}
                            </Button>
                            <Button
                              size='sm'
                              variant='ghost'
                              className='h-8'
                              onClick={() => setEditingTagId(null)}>
                              {t('common.cancel')}
                            </Button>
                          </div>
                        ) : (
                          <>
                            <TagChip tag={tag} />
                            <div className='flex shrink-0 items-center gap-1'>
                              <Button
                                size='sm'
                                variant='ghost'
                                className='h-7 px-2 text-xs'
                                onClick={() => {
                                  setEditingTagId(tag.id)
                                  setEditTagName(tag.name)
                                  setEditTagColor(tag.color || TAG_PALETTE[0])
                                }}>
                                {t('common.edit')}
                              </Button>
                              <Button
                                size='sm'
                                variant='ghost'
                                className='h-7 px-2 text-xs text-destructive hover:text-destructive'
                                disabled={deleteTagMutation.isPending}
                                onClick={() => {
                                  const count = tag.document_count ?? 0
                                  if (count > 0) {
                                    requestConfirm(
                                      `${t('common.delete')} ${tag.name}?`,
                                      undefined,
                                      t('documents.deleteTagWarning', { count })
                                    )
                                  } else {
                                    requestConfirm(
                                      `${t('common.delete')} ${tag.name}?`,
                                      () => deleteTagMutation.mutate(tag.id)
                                    )
                                  }
                                }}>
                                {t('common.delete')}
                              </Button>
                            </div>
                          </>
                        )}
                      </div>
                    ))
                  )}
                </div>
                {filteredTags.length > 10 && (
                  <TablePagination
                    totalItems={filteredTags.length}
                    pageIndex={tagPageIndex}
                    pageSize={tagPageSize}
                    hasNextPage={() => tagPageIndex + 1 < tagPageCount}
                    setPageIndex={setTagPageIndex}
                    setPageSize={(size) => {
                      setTagPageSize(size)
                      setTagPageIndex(0)
                    }}
                    pageSizeOptions={[10, 20, 50]}
                  />
                )}
              </TabsContent>
            </div>
          </ScrollArea>
        </Tabs>
      </SheetContent>
    </Sheet>
    <Dialog
      open={addOpen}
      onOpenChange={(next) => {
        if (!next) closeAddDialog()
        else setAddOpen(true)
      }}>
      <DialogContent
        aria-describedby={undefined}
        className='w-full sm:max-w-md'>
        <DialogHeader>
          <DialogTitle>{`${t('common.add')} · ${addLabel}`}</DialogTitle>
        </DialogHeader>
        {tab === 'types' && (
          <div className='space-y-3'>
            <div className='space-y-1.5'>
              <Label className='text-xs text-muted-foreground'>
                {t('documents.slug', 'Slug')}
                <span className='ml-0.5 text-destructive'>*</span>
              </Label>
              <Input
                value={typeSlug}
                onChange={(e) => setTypeSlug(e.target.value)}
                placeholder='purchase_order'
                aria-required='true'
                className={addErrors.slug ? 'border-destructive' : undefined}
              />
              {addErrors.slug && (
                <p className='text-xs text-destructive'>{addErrors.slug}</p>
              )}
            </div>
            <div className='space-y-1.5'>
              <Label className='text-xs text-muted-foreground'>
                {t('accounts.name')}
                <span className='ml-0.5 text-destructive'>*</span>
              </Label>
              <Input
                value={typeName}
                onChange={(e) => setTypeName(e.target.value)}
                aria-required='true'
                className={
                  addErrors.typeName ? 'border-destructive' : undefined
                }
              />
              {addErrors.typeName && (
                <p className='text-xs text-destructive'>
                  {addErrors.typeName}
                </p>
              )}
            </div>
          </div>
        )}
        {tab === 'correspondents' && (
          <div className='space-y-3'>
            <div className='space-y-1.5'>
              <Label className='text-xs text-muted-foreground'>
                {t('accounts.name')}
                <span className='ml-0.5 text-destructive'>*</span>
              </Label>
              <Input
                value={corrName}
                onChange={(e) => setCorrName(e.target.value)}
                aria-required='true'
                className={
                  addErrors.corrName ? 'border-destructive' : undefined
                }
              />
              {addErrors.corrName && (
                <p className='text-xs text-destructive'>
                  {addErrors.corrName}
                </p>
              )}
            </div>
            <div className='space-y-1.5'>
              <Label className='text-xs text-muted-foreground'>
                {t('documents.vatId', 'VAT ID')}
              </Label>
              <Input
                value={corrVat}
                onChange={(e) => setCorrVat(e.target.value)}
              />
            </div>
          </div>
        )}
        {tab === 'tags' && (
          <div className='space-y-3'>
            <div className='space-y-1.5'>
              <Label className='text-xs text-muted-foreground'>
                {t('documents.tagName', 'Tag name')}
                <span className='ml-0.5 text-destructive'>*</span>
              </Label>
              <Input
                value={tagName}
                onChange={(e) => setTagName(e.target.value)}
                placeholder={t('documents.tagName', 'Tag name')}
                aria-required='true'
                className={
                  addErrors.tagName ? 'border-destructive' : undefined
                }
                onKeyDown={(e) => {
                  if (
                    e.key === 'Enter' &&
                    !createTagMutation.isPending
                  ) {
                    submitAdd()
                  }
                }}
              />
              {addErrors.tagName && (
                <p className='text-xs text-destructive'>
                  {addErrors.tagName}
                </p>
              )}
            </div>
            <div className='space-y-1'>
              <p className='text-xs text-muted-foreground'>
                {t('documents.tagColor', 'Color')}
              </p>
              <TagColorPicker value={tagColor} onChange={setTagColor} />
            </div>
          </div>
        )}
        <DialogFooter>
          <Button variant='outline' size='sm' onClick={closeAddDialog}>
            {t('common.cancel')}
          </Button>
          {tab === 'types' && (
            <Button
              size='sm'
              disabled={createTypeMutation.isPending}
              onClick={submitAdd}>
              {createTypeMutation.isPending && (
                <Loader2 className='h-3.5 w-3.5 animate-spin' />
              )}
              {t('common.add')}
            </Button>
          )}
          {tab === 'correspondents' && (
            <Button
              size='sm'
              disabled={createCorrMutation.isPending}
              onClick={submitAdd}>
              {createCorrMutation.isPending && (
                <Loader2 className='h-3.5 w-3.5 animate-spin' />
              )}
              {t('common.add')}
            </Button>
          )}
          {tab === 'tags' && (
            <Button
              size='sm'
              disabled={createTagMutation.isPending}
              onClick={submitAdd}>
              {createTagMutation.isPending && (
                <Loader2 className='h-3.5 w-3.5 animate-spin' />
              )}
              {t('documents.createTag', 'Create tag')}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <AlertDialog
      open={confirmState !== null}
      onOpenChange={(next) => {
        if (!next) setConfirmState(null)
      }}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('common.confirm')}</AlertDialogTitle>
          <AlertDialogDescription>
            {confirmState?.description}
            {confirmState?.warning && (
              <span className='mt-2 block text-xs leading-relaxed'>
                {confirmState.warning}
              </span>
            )}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel onClick={() => setConfirmState(null)}>
            {confirmState?.action ? t('common.cancel') : t('common.close')}
          </AlertDialogCancel>
          {confirmState?.action && (
            <AlertDialogAction
              className='bg-destructive text-destructive-foreground hover:bg-destructive/90'
              onClick={() => {
                const action = confirmState?.action
                setConfirmState(null)
                action?.()
              }}>
              {t('common.confirm')}
            </AlertDialogAction>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
    </>
  )
}
