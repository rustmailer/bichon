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
// Document library page (Pro): the curated subset of archived attachments —
// automatic e-invoices plus files added by the user. A filter rail with the
// tag register on the left, a ledger of entries on the right; clicking a row
// opens the detail sheet (invoice slip, metadata, tags, line items, sources).
import { useEffect, useMemo, useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { saveAs } from 'file-saver'
import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  Download,
  Eye,
  FileText,
  LayoutGrid,
  List,
  Loader2,
  Plus,
  ReceiptText,
  RefreshCw,
  Search,
  Settings2,
  X,
} from 'lucide-react'
import { useTranslation } from 'react-i18next'
import {
  batch_update_documents,
  export_documents,
  get_document,
  list_documents,
  list_documents_meta,
  type DocumentEntry,
  type DocumentListParams,
  type DocumentCorrespondent,
  type DocumentOccurrence,
  type DocumentTag,
  type DocumentType,
} from '@/api/documents/api'
import { download_attachment } from '@/api/mailbox/envelope/api'
import { getApiErrorMessage } from '@/lib/api-error'
import AttachmentPreview from '@/features/attachment/attachment-preview'
import useMinimalAccountList from '@/hooks/use-minimal-account-list'
import { useCurrentUser } from '@/hooks/use-current-user'
import { useEdition } from '@/hooks/use-edition'
import { toast } from '@/hooks/use-toast'
import { Main } from '@/components/layout/main'
import { FixedHeader } from '@/components/layout/fixed-header'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { VirtualizedSelect } from '@/components/virtualized-select'
import { TablePagination } from '@/components/pagination'
import { cn } from '@/lib/utils'
import { ManageDocumentsDialog } from './manage-documents-dialog'
import { DocumentDetailSheet } from './document-detail-sheet'
import { DocumentCard } from './document-card'
import { DocumentDateRangeFilter } from './date-range-filter'
import { formatYmd } from '@/lib/date'
import {
  StatusPill,
  TagChip,
  TagDot,
  TagPicker,
  effectiveTitle,
  formatMoney,
  useStatusLabel,
} from './shared'

const DEFAULT_PAGE_SIZE = 25
const PAGE_SIZE_OPTIONS = [10, 25, 50, 100]
const PAGE_SIZE_STORAGE_KEY = 'bichon_documents_page_size'
const VIEW_STORAGE_KEY = 'bichon.documents.view'
type DocumentsView = 'table' | 'cards'

/** Matches the server-side limit in POST /api/v1/documents/batch. */
const MAX_BATCH_ENTRIES = 5000

function entryKey(entry: { account_id: number; content_hash: string }): string {
  return `${entry.account_id}:${entry.content_hash}`
}

function parseEntryKey(key: string): {
  account_id: number
  content_hash: string
} {
  const sep = key.indexOf(':')
  return {
    account_id: Number(key.slice(0, sep)),
    content_hash: key.slice(sep + 1),
  }
}

function readStoredPageSize(): number {
  try {
    const stored = Number(localStorage.getItem(PAGE_SIZE_STORAGE_KEY))
    return PAGE_SIZE_OPTIONS.includes(stored) ? stored : DEFAULT_PAGE_SIZE
  } catch {
    return DEFAULT_PAGE_SIZE
  }
}

function readStoredView(): DocumentsView {
  try {
    return localStorage.getItem(VIEW_STORAGE_KEY) === 'table' ? 'table' : 'cards'
  } catch {
    return 'cards'
  }
}

function useDebouncedValue<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delayMs)
    return () => window.clearTimeout(timer)
  }, [value, delayMs])
  return debounced
}

export default function DocumentsPage() {
  const { t } = useTranslation()
  const {
    isLoading: editionLoading,
    isPro,
    isDesktop,
    documentsEnabled,
  } = useEdition()
  const { minimalList } = useMinimalAccountList()
  const { require_any_permission } = useCurrentUser()
  const queryClient = useQueryClient()

  const [accountId, setAccountId] = useState<string>('all')
  const [typeId, setTypeId] = useState<string>('all')
  const [correspondentId, setCorrespondentId] = useState<string>('all')
  const [status, setStatus] = useState<string>('all')
  const [dateFrom, setDateFrom] = useState<Date | undefined>(undefined)
  const [dateTo, setDateTo] = useState<Date | undefined>(undefined)
  const [tagId, setTagId] = useState<string>('all')
  const [sortBy, setSortBy] = useState<string>('added_at')
  const [sortDir, setSortDir] = useState<'asc' | 'desc'>('desc')
  const [qInput, setQInput] = useState<string>('')
  const q = useDebouncedValue(qInput.trim(), 300)
  const [page, setPage] = useState(1)
  const [pageSize, setPageSize] = useState<number>(readStoredPageSize)
  const [showHidden, setShowHidden] = useState(false)
  const [manageOpen, setManageOpen] = useState(false)
  const [manageTab, setManageTab] = useState<'types' | 'correspondents' | 'tags'>('types')
  const [exportOpen, setExportOpen] = useState(false)
  const [view, setView] = useState<DocumentsView>(readStoredView)

  const changeView = (next: DocumentsView) => {
    setView(next)
    try {
      localStorage.setItem(VIEW_STORAGE_KEY, next)
    } catch {
      // localStorage unavailable: the toggle still works for this session.
    }
  }
  const [selected, setSelected] = useState<{
    accountId: number
    contentHash: string
  } | null>(null)
  const [previewOcc, setPreviewOcc] = useState<DocumentOccurrence | null>(null)
  const [selectedKeys, setSelectedKeys] = useState<Set<string>>(new Set())
  const [selectAllBusy, setSelectAllBusy] = useState(false)
  const [batchEpoch, setBatchEpoch] = useState(0)

  const accounts = useMemo(() => minimalList ?? [], [minimalList])
  // A plain Select is hard to use once the archive holds many accounts: the
  // filter rail is narrow (long emails truncate) and scanning the list in
  // insertion order is slow, so the account filter is a searchable combobox
  // that filters locally.
  const accountOptions = useMemo(
    () => [
      { value: 'all', label: t('documents.allAccounts', 'All accounts') },
      ...accounts.map((acc) => ({ value: String(acc.id), label: acc.email })),
    ],
    [accounts, t]
  )
  const accountListHeight = useMemo(() => {
    const rowHeight = 35
    const contentHeight = accountOptions.length * rowHeight + 9
    return `min(${contentHeight}px, clamp(8rem, calc(var(--radix-popover-content-available-height, 320px) - 3rem), 20rem))`
  }, [accountOptions.length])
  const selectedAccount = accountId === 'all' ? undefined : Number(accountId)
  const scopeAccountIds = useMemo(
    () =>
      selectedAccount !== undefined
        ? [selectedAccount]
        : accounts.map((account) => account.id),
    [selectedAccount, accounts]
  )

  const typeLabel = useStatusLabel()
  const dateFromStr = dateFrom ? formatYmd(dateFrom) : undefined
  const dateToStr = dateTo ? formatYmd(dateTo) : undefined

  // One batch request for types + tags across every account in scope (was
  // 2 x N requests, which flooded the server with many accounts).
  const metaQuery = useQuery({
    queryKey: ['documents-meta', scopeAccountIds],
    queryFn: async () => {
      const meta = await list_documents_meta(scopeAccountIds)
      const typesByAccount: Record<number, DocumentType[]> = {}
      const mergedTypes = new Map<number, DocumentType>()
      for (const id of scopeAccountIds) {
        const merged = [
          ...meta.builtin_types,
          ...(meta.types[String(id)] ?? []),
        ].sort((a, b) => {
          if (a.sort_order !== b.sort_order) return a.sort_order - b.sort_order
          return a.id - b.id
        })
        typesByAccount[id] = merged
        merged.forEach((item) => mergedTypes.set(item.id, item))
      }
      meta.builtin_types.forEach((item) => mergedTypes.set(item.id, item))
      const types = [...mergedTypes.values()].sort((a, b) => {
        if (a.builtin !== b.builtin) return a.builtin ? -1 : 1
        if (a.sort_order !== b.sort_order) return a.sort_order - b.sort_order
        return a.name.localeCompare(b.name)
      })
      const tagsByAccount: Record<number, DocumentTag[]> = {}
      const mergedTags = new Map<number, DocumentTag>()
      for (const id of scopeAccountIds) {
        const list = meta.tags[String(id)] ?? []
        tagsByAccount[id] = list
        list.forEach((tag) => mergedTags.set(tag.id, tag))
      }
      const tags = [...mergedTags.values()].sort((a, b) =>
        a.name.localeCompare(b.name)
      )
      const correspondentsByAccount: Record<number, DocumentCorrespondent[]> =
        {}
      for (const id of scopeAccountIds) {
        correspondentsByAccount[id] = meta.correspondents[String(id)] ?? []
      }
      return {
        typesByAccount,
        tagsByAccount,
        correspondentsByAccount,
        types,
        tags,
      }
    },
    enabled: scopeAccountIds.length > 0 && documentsEnabled,
  })

  // Seed the per-account caches used by the detail sheet / manage dialog so
  // opening them does not refetch what the page already loaded.
  useEffect(() => {
    const data = metaQuery.data
    if (!data) return
    for (const id of scopeAccountIds) {
      queryClient.setQueryData(
        ['document-types', id],
        data.typesByAccount[id] ?? []
      )
      queryClient.setQueryData(
        ['document-tags', id],
        data.tagsByAccount[id] ?? []
      )
    }
  }, [metaQuery.data, queryClient, scopeAccountIds])

  const correspondentsByAccount = useMemo(
    () => metaQuery.data?.correspondentsByAccount ?? {},
    [metaQuery.data]
  )
  const correspondentOptions = useMemo(() => {
    const merged = new Map<
      number,
      { value: string; label: string; description?: string }
    >()
    const multiAccount = accounts.length > 1
    for (const [accountKey, list] of Object.entries(correspondentsByAccount)) {
      const email =
        accounts.find((acc) => acc.id === Number(accountKey))?.email ?? ''
      for (const item of list) {
        const existing = merged.get(item.id)
        if (existing) {
          if (multiAccount && email && !existing.description?.includes(email)) {
            existing.description = existing.description
              ? `${existing.description}, ${email}`
              : email
          }
        } else {
          merged.set(item.id, {
            value: String(item.id),
            label: item.name,
            description: multiAccount ? email : undefined,
          })
        }
      }
    }
    return [
      { value: 'all', label: t('common.all') },
      { value: 'none', label: t('common.none') },
      ...[...merged.values()].sort((a, b) => a.label.localeCompare(b.label)),
    ]
  }, [correspondentsByAccount, accounts, t])
  const correspondentRowHeight = correspondentOptions.some(
    (option) => option.description
  )
    ? 48
    : 35
  const correspondentListHeight = useMemo(() => {
    const contentHeight =
      correspondentOptions.length * correspondentRowHeight + 9
    return `min(${contentHeight}px, clamp(8rem, calc(var(--radix-popover-content-available-height, 320px) - 3rem), 20rem))`
  }, [correspondentOptions.length, correspondentRowHeight])
  const selectedCorrespondent =
    correspondentId === 'all'
      ? undefined
      : correspondentId === 'none'
        ? 0
        : Number(correspondentId)

  const listParams = (): DocumentListParams => ({
    account_id: selectedAccount,
    type_id: typeId === 'all' ? undefined : Number(typeId),
    correspondent_id: selectedCorrespondent,
    status: status === 'all' ? undefined : status,
    date_from: dateFromStr,
    date_to: dateToStr,
    tag_id: tagId === 'all' ? undefined : Number(tagId),
    q: q || undefined,
    include_hidden: showHidden || undefined,
    sort_by: sortBy,
    sort_dir: sortDir,
  })

  const listQuery = useQuery({
    queryKey: [
      'documents',
      selectedAccount,
      typeId,
      correspondentId,
      selectedCorrespondent,
      status,
      dateFromStr,
      dateToStr,
      tagId,
      q,
      showHidden,
      sortBy,
      sortDir,
      page,
      pageSize,
    ],
    queryFn: () =>
      list_documents({
        ...listParams(),
        page,
        page_size: pageSize,
      }),
    enabled: (isPro || isDesktop) && documentsEnabled,
  })

  const types = metaQuery.data?.types ?? []
  const tags = useMemo(() => metaQuery.data?.tags ?? [], [metaQuery.data])
  const tagsByAccount = metaQuery.data?.tagsByAccount ?? {}
  const tagOptions = useMemo(
    () => [
      { value: 'all', label: t('documents.allTags', 'All tags') },
      ...tags.map((tag) => ({
        value: String(tag.id),
        label: tag.name,
        color: tag.color || undefined,
      })),
    ],
    [tags, t]
  )
  const tagListHeight = useMemo(() => {
    const contentHeight = tagOptions.length * 35 + 9
    return `min(${contentHeight}px, clamp(8rem, calc(var(--radix-popover-content-available-height, 320px) - 3rem), 20rem))`
  }, [tagOptions.length])
  const items = listQuery.data?.items ?? []
  const total = listQuery.data?.total_items ?? 0
  const totalPages = Math.max(1, Math.ceil(total / pageSize))

  // ── batch selection ──────────────────────────────────────────────────────
  const canManageEntry = (entryAccountId: number) =>
    require_any_permission(
      ['data:manage', 'data:manage:all'],
      entryAccountId
    )
  const selectionFilterKey = [
    selectedAccount ?? 'all',
    typeId,
    correspondentId,
    status,
    dateFromStr ?? '',
    dateToStr ?? '',
    tagId,
    q,
    showHidden ? '1' : '0',
  ].join('|')
  // A changed filter defines a new result set: drop selections from the old
  // one so a batch never touches entries the user can no longer see.
  useEffect(() => {
    setSelectedKeys(new Set())
  }, [selectionFilterKey])

  const pageSelectableKeys = items
    .filter((entry) => canManageEntry(entry.account_id))
    .map(entryKey)
  const allPageSelected =
    pageSelectableKeys.length > 0 &&
    pageSelectableKeys.every((key) => selectedKeys.has(key))
  const somePageSelected = pageSelectableKeys.some((key) =>
    selectedKeys.has(key)
  )
  const toggleKey = (key: string, checked: boolean) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev)
      if (checked) next.add(key)
      else next.delete(key)
      return next
    })
  }
  const togglePage = (checked: boolean) => {
    setSelectedKeys((prev) => {
      const next = new Set(prev)
      for (const key of pageSelectableKeys) {
        if (checked) next.add(key)
        else next.delete(key)
      }
      return next
    })
  }
  const selectedEntries = useMemo(
    () => [...selectedKeys].map(parseEntryKey),
    [selectedKeys]
  )
  const selectedAccountIds = useMemo(
    () => [...new Set(selectedEntries.map((entry) => entry.account_id))],
    [selectedEntries]
  )
  // Tags and correspondents belong to one account; when the selection spans
  // several accounts only shared built-in types are offered for those.
  const singleSelectedAccount =
    selectedAccountIds.length === 1 ? selectedAccountIds[0] : undefined
  const batchTypes =
    singleSelectedAccount !== undefined
      ? (metaQuery.data?.typesByAccount[singleSelectedAccount] ?? types)
      : types.filter((item) => item.builtin)
  const batchTags =
    singleSelectedAccount !== undefined
      ? (tagsByAccount[singleSelectedAccount] ?? [])
      : []
  const batchCorrespondents =
    singleSelectedAccount !== undefined
      ? (correspondentsByAccount[singleSelectedAccount] ?? [])
      : []

  const batchMutation = useMutation({
    mutationFn: (patch: {
      set?: {
        type_id?: number | null
        correspondent_id?: number | null
        status?: 'pending' | 'processed' | 'ignored'
        hidden?: boolean
      }
      add_tags?: number[]
      remove_tags?: number[]
    }) =>
      batch_update_documents({
        entries: selectedEntries,
        ...patch,
      }),
    onSuccess: (result) => {
      if (result.failed.length > 0) {
        toast({
          title: t('documents.batchPartialFailed', {
            defaultValue: '{{failed}} of {{total}} documents could not be updated',
            failed: result.failed.length,
            total: result.updated + result.failed.length,
          }),
          description: result.failed[0]?.error,
          variant: 'destructive',
        })
      } else {
        toast({
          title: t('documents.batchApplied', {
            defaultValue: '{{count}} documents updated',
            count: result.updated,
          }),
        })
      }
      setSelectedKeys(new Set())
      setBatchEpoch((epoch) => epoch + 1)
      queryClient.invalidateQueries({ queryKey: ['documents'] })
      queryClient.invalidateQueries({ queryKey: ['documents-meta'] })
      queryClient.invalidateQueries({ queryKey: ['documents-export-count'] })
      queryClient.invalidateQueries({ queryKey: ['document-detail'] })
    },
    onError: (error) => {
      setBatchEpoch((epoch) => epoch + 1)
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    },
  })

  const selectAllMatching = async () => {
    if (total > MAX_BATCH_ENTRIES) {
      toast({
        title: t('documents.batchTooMany', {
          defaultValue: 'At most {{max}} documents can be selected per batch',
          max: MAX_BATCH_ENTRIES,
        }),
        variant: 'destructive',
      })
      return
    }
    setSelectAllBusy(true)
    try {
      const all = new Set<string>()
      const chunk = 200
      let currentPage = 1
      while (all.size < total) {
        const res = await list_documents({
          ...listParams(),
          page: currentPage,
          page_size: chunk,
        })
        if (res.items.length === 0) break
        for (const entry of res.items) {
          if (canManageEntry(entry.account_id)) all.add(entryKey(entry))
        }
        if (res.items.length < chunk) break
        currentPage += 1
      }
      setSelectedKeys(all)
    } catch (error) {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    } finally {
      setSelectAllBusy(false)
    }
  }

  useEffect(() => {
    setPage(1)
  }, [q])

  // Filtering can shrink the result set below the current page.
  useEffect(() => {
    if (page > totalPages) setPage(totalPages)
  }, [page, totalPages])

  const handlePageSizeChange = (size: number) => {
    setPageSize(size)
    setPage(1)
    try {
      localStorage.setItem(PAGE_SIZE_STORAGE_KEY, String(size))
    } catch {
      // localStorage unavailable: the size still applies for this session.
    }
  }

  const exportParams = (): DocumentListParams => ({
    account_id: selectedAccount,
    type_id: typeId === 'all' ? undefined : Number(typeId),
    correspondent_id: selectedCorrespondent,
    status: status === 'all' ? undefined : status,
    date_from: dateFromStr,
    date_to: dateToStr,
    tag_id: tagId === 'all' ? undefined : Number(tagId),
    q: q || undefined,
    sort_by: sortBy,
    sort_dir: sortDir,
  })

  const exportMutation = useMutation({
    mutationFn: () => export_documents(exportParams()),
    onSuccess: ({ blob, filename }) => {
      setExportOpen(false)
      saveAs(blob, filename)
    },
    onError: () => {
      toast({
        title: t('export_tasks.downloadFailed'),
        variant: 'destructive',
      })
    },
  })

  // Exact number of entries the export will contain (hidden entries are never
  // exported, even while the list is showing them). When hidden entries are
  // not shown the list total already matches, so no extra request is needed.
  const exportCountQuery = useQuery({
    queryKey: ['documents-export-count', selectedAccount, typeId, correspondentId, status, dateFromStr, dateToStr, tagId, q],
    queryFn: () =>
      list_documents({ ...exportParams(), page: 1, page_size: 1 }),
    enabled: exportOpen && showHidden && documentsEnabled,
  })
  const exportCount = showHidden
    ? exportCountQuery.data?.total_items
    : listQuery.data?.total_items

  const activeFilters: Array<{ label: string; value: string }> = []
  const selectedAccountRow = accounts.find((a) => a.id === selectedAccount)
  if (selectedAccount !== undefined && selectedAccountRow) {
    activeFilters.push({ label: t('common.account'), value: selectedAccountRow.email })
  }
  if (typeId !== 'all') {
    const selectedType = types.find((item) => String(item.id) === typeId)
    if (selectedType) {
      activeFilters.push({ label: t('accounts.type'), value: selectedType.name })
    }
  }
  if (status !== 'all') {
    activeFilters.push({ label: t('documents.status', 'Status'), value: typeLabel(status) })
  }
  if (dateFromStr || dateToStr) {
    activeFilters.push({
      label: t('documents.documentDate', 'Document date'),
      value:
        dateFromStr && dateToStr
          ? `${dateFromStr} → ${dateToStr}`
          : dateFromStr
            ? `${t('time.since')} ${dateFromStr}`
            : `${t('time.before')} ${dateToStr}`,
    })
  }
  if (correspondentId !== 'all') {
    const option = correspondentOptions.find(
      (item) => item.value === correspondentId
    )
    activeFilters.push({
      label: t('documents.counterparty', 'Counterparty'),
      value:
        correspondentId === 'none'
          ? t('common.none')
          : (option?.label ?? correspondentId),
    })
  }
  if (tagId !== 'all') {
    const selectedTag = tags.find((tag) => String(tag.id) === tagId)
    if (selectedTag) {
      activeFilters.push({ label: t('analytics.tags'), value: selectedTag.name })
    }
  }
  if (qInput.trim()) {
    activeFilters.push({ label: t('common.search'), value: `“${qInput.trim()}”` })
  }

  const canManageAny =
    accounts.length > 0 &&
    require_any_permission(['data:manage', 'data:manage:all'])

  const hasActiveFilters =
    accountId !== 'all' ||
    typeId !== 'all' ||
    correspondentId !== 'all' ||
    status !== 'all' ||
    Boolean(dateFrom || dateTo) ||
    tagId !== 'all' ||
    qInput.trim().length > 0 ||
    showHidden

  const clearFilters = () => {
    setAccountId('all')
    setTypeId('all')
    setCorrespondentId('all')
    setStatus('all')
    setDateFrom(undefined)
    setDateTo(undefined)
    setTagId('all')
    setQInput('')
    setShowHidden(false)
    setPage(1)
  }

  const toggleSort = (key: string, defaultDir: 'asc' | 'desc') => {
    if (sortBy === key) {
      setSortDir((dir) => (dir === 'asc' ? 'desc' : 'asc'))
    } else {
      setSortBy(key)
      setSortDir(defaultDir)
    }
    setPage(1)
  }
  const ariaSort = (key: string): 'ascending' | 'descending' | 'none' =>
    sortBy !== key ? 'none' : sortDir === 'asc' ? 'ascending' : 'descending'
  const sortHeader = (
    label: string,
    key: string,
    defaultDir: 'asc' | 'desc',
    alignRight = false
  ) => {
    const active = sortBy === key
    const Icon = !active ? ArrowUpDown : sortDir === 'asc' ? ArrowUp : ArrowDown
    return (
      <button
        type='button'
        onClick={() => toggleSort(key, defaultDir)}
        aria-label={label}
        className={cn(
          'inline-flex items-center gap-1 rounded-sm text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
          alignRight && 'w-full justify-end'
        )}>
        {label}
        <Icon
          className={cn(
            'h-3 w-3 shrink-0',
            active ? 'opacity-100' : 'opacity-40'
          )}
        />
      </button>
    )
  }

  const openManage = (tab: 'types' | 'correspondents' | 'tags') => {
    setManageTab(tab)
    setManageOpen(true)
  }

  const loadDetail = (entry: DocumentEntry) =>
    queryClient.fetchQuery({
      queryKey: ['document-detail', entry.account_id, entry.content_hash],
      queryFn: () => get_document(entry.account_id, entry.content_hash),
    })
  const handlePreviewRow = async (entry: DocumentEntry) => {
    try {
      const detail = await loadDetail(entry)
      const occ = detail.occurrences?.[0]
      if (occ) setPreviewOcc(occ)
    } catch (error) {
      toast({
        title: t('common.op_failed'),
        description: getApiErrorMessage(error),
        variant: 'destructive',
      })
    }
  }
  const handleDownloadRow = async (entry: DocumentEntry) => {
    try {
      const detail = await loadDetail(entry)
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

  if (!editionLoading && !isPro && !isDesktop) {
    return (
      <>
        <FixedHeader />
        <Main>
          <p className='text-sm text-muted-foreground'>
            {t('common.noPermission')}
          </p>
        </Main>
      </>
    )
  }
  if (!editionLoading && !documentsEnabled) {
    return (
      <>
        <FixedHeader />
        <Main>
          <p className='text-sm text-muted-foreground'>
            {t(
              'documents.disabled',
              'The document library is turned off. An administrator can enable it in Settings.'
            )}
          </p>
        </Main>
      </>
    )
  }

  return (
    <>
      <FixedHeader />
      <Main>
      <div className='mx-auto w-full max-w-[112rem]'>
        <div className='flex flex-wrap items-end justify-between gap-4'>
          <div className='space-y-1'>
            <h1 className='text-2xl font-semibold tracking-tight'>
              {t('navigation.documents', 'Documents')}
            </h1>
            <p className='max-w-2xl text-sm text-muted-foreground'>
              {t(
                'documents.subtitle',
                'Collected e-invoices and curated files from your archive'
              )}
            </p>
          </div>
          <div className='flex flex-wrap items-center gap-2'>
            <Button
              variant='outline'
              size='icon'
              className='h-8 w-8'
              onClick={() => listQuery.refetch()}
              disabled={listQuery.isFetching}
              aria-label={t('documents.refresh', 'Refresh')}
              title={t('documents.refresh', 'Refresh')}>
              <RefreshCw
                className={cn(
                  'h-4 w-4',
                  listQuery.isFetching && 'animate-spin'
                )}
              />
            </Button>
            <div
              role='group'
              className='flex items-center gap-0.5 rounded-md border bg-card p-0.5'>
              <button
                type='button'
                aria-pressed={view === 'table'}
                aria-label={t('documents.tableView', 'Table view')}
                title={t('documents.tableView', 'Table view')}
                onClick={() => changeView('table')}
                className={cn(
                  'inline-flex h-7 w-7 items-center justify-center rounded-sm transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
                  view === 'table'
                    ? 'bg-muted text-foreground'
                    : 'text-muted-foreground hover:text-foreground'
                )}>
                <List className='h-4 w-4' />
              </button>
              <button
                type='button'
                aria-pressed={view === 'cards'}
                aria-label={t('documents.cardView', 'Card view')}
                title={t('documents.cardView', 'Card view')}
                onClick={() => changeView('cards')}
                className={cn(
                  'inline-flex h-7 w-7 items-center justify-center rounded-sm transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
                  view === 'cards'
                    ? 'bg-muted text-foreground'
                    : 'text-muted-foreground hover:text-foreground'
                )}>
                <LayoutGrid className='h-4 w-4' />
              </button>
            </div>
            <Button
              variant='outline'
              size='sm'
              disabled={!canManageAny}
              onClick={() => openManage('types')}>
              <Settings2 className='h-4 w-4' />
              {t('documents.manage', 'Manage library')}
            </Button>
            <Button
              variant='outline'
              size='sm'
              onClick={() => setExportOpen(true)}
              disabled={items.length === 0}>
              <Download className='h-4 w-4' />
              {t('exports.export')}
            </Button>
          </div>
        </div>

        <div className='mt-6 grid items-start gap-6 lg:grid-cols-[248px_minmax(0,1fr)]'>
          {/* ── filter rail ─────────────────────────────────────────────── */}
          <aside className='rounded-lg border bg-card lg:sticky lg:top-20'>
            <div className='space-y-5 p-4'>
              <div className='relative'>
                <Search className='pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-muted-foreground' />
                <Input
                  value={qInput}
                  onChange={(e) => setQInput(e.target.value)}
                  placeholder={t('common.search')}
                  aria-label={t(
                    'documents.searchPlaceholder',
                    'Search title, number, counterparty or note'
                  )}
                  className='h-9 pl-8 pr-8'
                />
                {qInput && (
                  <button
                    type='button'
                    aria-label={t('common.clear')}
                    onClick={() => setQInput('')}
                    className='absolute right-2 top-1/2 -translate-y-1/2 rounded-sm p-0.5 text-muted-foreground hover:text-foreground'>
                    <X className='h-3.5 w-3.5' />
                  </button>
                )}
              </div>

              <div className='space-y-1.5'>
                <Label className='text-xs font-medium text-muted-foreground'>
                  {t('common.account')}
                </Label>
                <VirtualizedSelect
                  options={accountOptions}
                  value={accountId}
                  onSelectOption={(selected) => {
                    const next = selected[0]
                    if (next === undefined) return
                    setAccountId(next)
                    setTypeId('all')
                    setCorrespondentId('all')
                    setTagId('all')
                    setPage(1)
                  }}
                  isLoading={false}
                  placeholder={t('documents.allAccounts', 'All accounts')}
                  searchPlaceholder={t(
                    'mailboxView.searchAccounts',
                    'Search accounts...'
                  )}
                  className='h-9 w-full text-xs font-normal'
                  inputClassName='text-xs'
                  itemClassName='text-xs'
                  itemHeight={35}
                  height={accountListHeight}
                  scrollArea
                  tooltipOnOverflow
                  noItemsComponent={
                    <div className='py-2 text-center text-xs text-muted-foreground'>
                      {t(
                        'mailboxView.noAccountsFound',
                        'No matching accounts.'
                      )}
                    </div>
                  }
                />
              </div>

              <div className='space-y-1.5'>
                <Label className='text-xs font-medium text-muted-foreground'>
                  {t('documents.counterparty', 'Counterparty')}
                </Label>
                <VirtualizedSelect
                  options={correspondentOptions}
                  value={correspondentId}
                  onSelectOption={(selected) => {
                    const next = selected[0]
                    if (next === undefined) return
                    setCorrespondentId(next)
                    setPage(1)
                  }}
                  isLoading={false}
                  placeholder={t('common.all')}
                  searchPlaceholder={t('common.search')}
                  className='h-9 w-full text-xs font-normal'
                  inputClassName='text-xs'
                  itemClassName='text-xs'
                  itemHeight={correspondentRowHeight}
                  height={correspondentListHeight}
                  scrollArea
                  tooltipOnOverflow
                  noItemsComponent={
                    <div className='py-2 text-center text-xs text-muted-foreground'>
                      {t('common.noData')}
                    </div>
                  }
                />
              </div>

              <div className='space-y-1.5'>
                <Label className='text-xs font-medium text-muted-foreground'>
                  {t('accounts.type')}
                </Label>
                <Select
                  value={typeId}
                  onValueChange={(v) => {
                    setTypeId(v)
                    setPage(1)
                  }}>
                  <SelectTrigger className='h-9 text-xs'>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value='all' className='text-xs'>
                      {t('documents.allTypes', 'All types')}
                    </SelectItem>
                    {types.map((item) => (
                      <SelectItem
                        key={item.id}
                        value={String(item.id)}
                        className='text-xs'>
                        {item.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>

              <div className='space-y-1.5'>
                <Label className='text-xs font-medium text-muted-foreground'>
                  {t('documents.status', 'Status')}
                </Label>
                <Select
                  value={status}
                  onValueChange={(v) => {
                    setStatus(v)
                    setPage(1)
                  }}>
                  <SelectTrigger className='h-9 text-xs'>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value='all' className='text-xs'>
                      {t('documents.allStatuses', 'All statuses')}
                    </SelectItem>
                    {(['pending', 'processed', 'ignored'] as const).map(
                      (s) => (
                        <SelectItem key={s} value={s} className='text-xs'>
                          {typeLabel(s)}
                        </SelectItem>
                      )
                    )}
                  </SelectContent>
                </Select>
              </div>

              <div className='space-y-1.5'>
                <Label className='text-xs font-medium text-muted-foreground'>
                  {t('documents.documentDate', 'Document date')}
                </Label>
                <DocumentDateRangeFilter
                  from={dateFrom}
                  to={dateTo}
                  onChange={(from, to) => {
                    setDateFrom(from)
                    setDateTo(to)
                    setPage(1)
                  }}
                />
              </div>

              <div className='space-y-2'>
                <div className='flex items-center justify-between'>
                  <Label className='text-xs font-medium text-muted-foreground'>
                    {t('analytics.tags')}
                  </Label>
                  {canManageAny && (
                    <button
                      type='button'
                      onClick={() => openManage('tags')}
                      className='inline-flex items-center gap-1 text-xs text-primary hover:underline focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring'>
                      <Plus className='h-3 w-3' />
                      {t('documents.newTag', 'New tag')}
                    </button>
                  )}
                </div>
                {tags.length === 0 ? (
                  <p className='text-xs text-muted-foreground'>
                    {t('documents.noTags', 'No tags')}
                  </p>
                ) : tags.length <= 10 ? (
                  <div className='flex flex-wrap gap-1.5'>
                    <button
                      type='button'
                      aria-pressed={tagId === 'all'}
                      onClick={() => {
                        setTagId('all')
                        setPage(1)
                      }}
                      className={cn(
                        'rounded-full border px-2 py-0.5 text-xs transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
                        tagId === 'all'
                          ? 'border-primary/60 bg-primary/10 font-medium text-foreground'
                          : 'border-input text-muted-foreground hover:bg-accent hover:text-foreground'
                      )}>
                      {t('documents.allTags', 'All tags')}
                    </button>
                    {tags.map((tag) => {
                      const active = tagId === String(tag.id)
                      return (
                        <button
                          key={tag.id}
                          type='button'
                          aria-pressed={active}
                          onClick={() => {
                            setTagId(active ? 'all' : String(tag.id))
                            setPage(1)
                          }}
                          className={cn(
                            'inline-flex max-w-full items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring',
                            active
                              ? 'border-primary/60 bg-primary/10 font-medium text-foreground'
                              : 'border-input text-muted-foreground hover:bg-accent hover:text-foreground'
                          )}>
                          <TagDot color={tag.color} />
                          <span className='truncate'>{tag.name}</span>
                        </button>
                      )
                    })}
                  </div>
                ) : (
                  <VirtualizedSelect
                    options={tagOptions}
                    value={tagId}
                    onSelectOption={(selected) => {
                      const next = selected[0]
                      if (next === undefined) return
                      setTagId(next)
                      setPage(1)
                    }}
                    isLoading={false}
                    placeholder={t('documents.allTags', 'All tags')}
                    searchPlaceholder={t('common.search')}
                    className='h-9 w-full text-xs font-normal'
                    inputClassName='text-xs'
                    itemClassName='text-xs'
                    itemHeight={35}
                    height={tagListHeight}
                    scrollArea
                    tooltipOnOverflow
                    noItemsComponent={
                      <div className='py-2 text-center text-xs text-muted-foreground'>
                        {t('common.noData')}
                      </div>
                    }
                  />
                )}
              </div>

              <label
                htmlFor='show-hidden-documents'
                className='flex cursor-pointer items-center gap-2 text-xs text-muted-foreground'>
                <Checkbox
                  id='show-hidden-documents'
                  checked={showHidden}
                  onCheckedChange={(value) => {
                    setShowHidden(Boolean(value))
                    setPage(1)
                  }}
                />
                {t('documents.hidden', 'Hidden')}
              </label>

              {hasActiveFilters && (
                <button
                  type='button'
                  onClick={clearFilters}
                  className='inline-flex items-center gap-1 text-xs text-muted-foreground underline-offset-4 hover:text-foreground hover:underline'>
                  <X className='h-3 w-3' />
                  {t('documents.clearFilters', 'Clear filters')}
                </button>
              )}
            </div>
          </aside>

          {/* ── ledger ──────────────────────────────────────────────────── */}
          <section className='min-w-0 space-y-3'>
            {selectedKeys.size > 0 && (
              <div
                role='region'
                aria-label={t('documents.batchActions', 'Batch actions')}
                className='flex flex-wrap items-center gap-2 rounded-lg border border-primary/30 bg-primary/5 px-3 py-2 text-xs'>
                <span className='font-medium'>
                  {t('documents.selectedCount', {
                    count: selectedKeys.size,
                    defaultValue: '{{count}} selected',
                  })}
                </span>
                {selectedKeys.size < total && (
                  <Button
                    type='button'
                    variant='outline'
                    size='sm'
                    className='h-7 text-xs'
                    disabled={selectAllBusy || batchMutation.isPending}
                    onClick={selectAllMatching}>
                    {selectAllBusy && (
                      <Loader2 className='h-3 w-3 animate-spin' />
                    )}
                    {t('documents.selectAllMatching', {
                      count: total,
                      defaultValue: 'Select all {{count}} matching',
                    })}
                  </Button>
                )}
                <span
                  className='mx-1 hidden h-4 w-px bg-border sm:inline-block'
                  aria-hidden='true'
                />
                {singleSelectedAccount !== undefined ? (
                  <>
                    <Select
                      key={`batch-add-tag-${batchEpoch}`}
                      onValueChange={(value) =>
                        batchMutation.mutate({ add_tags: [Number(value)] })
                      }>
                      <SelectTrigger
                        className='h-7 w-[150px] text-xs'
                        disabled={
                          batchMutation.isPending || batchTags.length === 0
                        }
                        aria-label={t(
                          'documents.batchAddTag',
                          'Add tag to selected'
                        )}>
                        <SelectValue
                          placeholder={t('documents.batchAddTag', 'Add tag')}
                        />
                      </SelectTrigger>
                      <SelectContent>
                        {batchTags.map((tag) => (
                          <SelectItem
                            key={tag.id}
                            value={String(tag.id)}
                            className='text-xs'>
                            {tag.name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <Select
                      key={`batch-remove-tag-${batchEpoch}`}
                      onValueChange={(value) =>
                        batchMutation.mutate({ remove_tags: [Number(value)] })
                      }>
                      <SelectTrigger
                        className='h-7 w-[150px] text-xs'
                        disabled={
                          batchMutation.isPending || batchTags.length === 0
                        }
                        aria-label={t(
                          'documents.batchRemoveTag',
                          'Remove tag from selected'
                        )}>
                        <SelectValue
                          placeholder={t(
                            'documents.batchRemoveTag',
                            'Remove tag'
                          )}
                        />
                      </SelectTrigger>
                      <SelectContent>
                        {batchTags.map((tag) => (
                          <SelectItem
                            key={tag.id}
                            value={String(tag.id)}
                            className='text-xs'>
                            {tag.name}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  </>
                ) : (
                  <span className='text-muted-foreground'>
                    {t(
                      'documents.batchSingleAccountOnly',
                      'Tags and correspondents apply to one account at a time'
                    )}
                  </span>
                )}
                <Select
                  key={`batch-type-${batchEpoch}`}
                  onValueChange={(value) =>
                    batchMutation.mutate({
                      set: {
                        type_id: value === 'clear' ? null : Number(value),
                      },
                    })
                  }>
                  <SelectTrigger
                    className='h-7 w-[170px] text-xs'
                    disabled={batchMutation.isPending}
                    aria-label={t('documents.batchSetType', 'Set type')}>
                    <SelectValue
                      placeholder={t('documents.batchSetType', 'Set type')}
                    />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value='clear' className='text-xs'>
                      {t('documents.batchClearType', 'Automatic type')}
                    </SelectItem>
                    {batchTypes.map((item) => (
                      <SelectItem
                        key={item.id}
                        value={String(item.id)}
                        className='text-xs'>
                        {item.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                {singleSelectedAccount !== undefined && (
                  <Select
                    key={`batch-correspondent-${batchEpoch}`}
                    onValueChange={(value) =>
                      batchMutation.mutate({
                        set: {
                          correspondent_id:
                            value === 'clear' ? null : Number(value),
                        },
                      })
                    }>
                    <SelectTrigger
                      className='h-7 w-[170px] text-xs'
                      disabled={batchMutation.isPending}
                      aria-label={t(
                        'documents.batchSetCorrespondent',
                        'Set counterparty'
                      )}>
                      <SelectValue
                        placeholder={t(
                          'documents.batchSetCorrespondent',
                          'Set counterparty'
                        )}
                      />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value='clear' className='text-xs'>
                        {t(
                          'documents.batchClearCorrespondent',
                          'Automatic counterparty'
                        )}
                      </SelectItem>
                      {batchCorrespondents.map((item) => (
                        <SelectItem
                          key={item.id}
                          value={String(item.id)}
                          className='text-xs'>
                          {item.name}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
                <Select
                  key={`batch-status-${batchEpoch}`}
                  onValueChange={(value) =>
                    batchMutation.mutate({
                      set: {
                        status: value as 'pending' | 'processed' | 'ignored',
                      },
                    })
                  }>
                  <SelectTrigger
                    className='h-7 w-[140px] text-xs'
                    disabled={batchMutation.isPending}
                    aria-label={t('documents.batchSetStatus', 'Set status')}>
                    <SelectValue
                      placeholder={t('documents.batchSetStatus', 'Set status')}
                    />
                  </SelectTrigger>
                  <SelectContent>
                    {(['pending', 'processed', 'ignored'] as const).map((s) => (
                      <SelectItem key={s} value={s} className='text-xs'>
                        {typeLabel(s)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  type='button'
                  variant='outline'
                  size='sm'
                  className='h-7 text-xs'
                  disabled={batchMutation.isPending}
                  onClick={() =>
                    batchMutation.mutate({ set: { hidden: true } })
                  }>
                  {t('documents.batchHide', 'Hide')}
                </Button>
                <Button
                  type='button'
                  variant='outline'
                  size='sm'
                  className='h-7 text-xs'
                  disabled={batchMutation.isPending}
                  onClick={() =>
                    batchMutation.mutate({ set: { hidden: false } })
                  }>
                  {t('documents.batchShow', 'Show')}
                </Button>
                <Button
                  type='button'
                  variant='ghost'
                  size='sm'
                  className='h-7 text-xs'
                  disabled={batchMutation.isPending}
                  onClick={() => setSelectedKeys(new Set())}>
                  {t('documents.clearSelection', 'Clear selection')}
                </Button>
                {batchMutation.isPending && (
                  <Loader2 className='h-3.5 w-3.5 animate-spin text-muted-foreground' />
                )}
              </div>
            )}
            {view === 'cards' &&
            !listQuery.isError &&
            (listQuery.isLoading || items.length > 0) ? (
              listQuery.isLoading ? (
                <div className='grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-4'>
                  {Array.from({ length: 12 }).map((_, index) => (
                    <div
                      key={index}
                      className='flex h-full flex-col overflow-hidden rounded-md border border-border bg-card shadow-sm'>
                      <div className='h-[180px] animate-pulse border-b bg-muted/60' />
                      <div className='space-y-2 bg-muted/50 px-2.5 py-2'>
                        <div className='h-3.5 w-3/4 animate-pulse rounded bg-muted' />
                        <div className='h-3 w-1/2 animate-pulse rounded bg-muted' />
                      </div>
                      <div className='flex-1 space-y-1.5 border-t border-border/60 bg-muted/30 px-2 pb-2 pt-1.5'>
                        <div className='h-3 w-1/2 animate-pulse rounded bg-muted' />
                        <div className='h-3 w-2/3 animate-pulse rounded bg-muted' />
                        <div className='mt-2 h-7 w-full animate-pulse rounded bg-muted' />
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <div className='grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-4'>
                  {items.map((entry) => (
                    <DocumentCard
                      key={`${entry.account_id}-${entry.content_hash}`}
                      entry={entry}
                      tags={tagsByAccount[entry.account_id] ?? []}
                      canManage={require_any_permission(
                        ['data:manage', 'data:manage:all'],
                        entry.account_id
                      )}
                      selected={selectedKeys.has(entryKey(entry))}
                      onToggleSelect={() =>
                        toggleKey(
                          entryKey(entry),
                          !selectedKeys.has(entryKey(entry))
                        )
                      }
                      onOpen={() =>
                        setSelected({
                          accountId: entry.account_id,
                          contentHash: entry.content_hash,
                        })
                      }
                      onTagClick={(id) => {
                        setTagId(String(id))
                        setPage(1)
                      }}
                      onTypeClick={(id) => {
                        setTypeId(String(id))
                        setPage(1)
                      }}
                    />
                  ))}
                </div>
              )
            ) : (
            <div className='overflow-hidden rounded-lg border bg-card'>
              {listQuery.isLoading ? (
                <div className='divide-y'>
                  {Array.from({ length: 8 }).map((_, index) => (
                    <div
                      key={index}
                      className='flex items-center gap-4 px-4 py-3.5'>
                      <div className='h-9 w-9 animate-pulse rounded-md bg-muted' />
                      <div className='flex-1 space-y-1.5'>
                        <div className='h-3.5 w-1/3 animate-pulse rounded bg-muted' />
                        <div className='h-3 w-1/5 animate-pulse rounded bg-muted' />
                      </div>
                      <div className='hidden h-3 w-20 animate-pulse rounded bg-muted sm:block' />
                      <div className='h-3 w-16 animate-pulse rounded bg-muted' />
                    </div>
                  ))}
                </div>
              ) : listQuery.isError ? (
                <div className='p-6 text-sm text-destructive'>
                  {t('documents.updateFailed', 'Failed to load documents')}
                </div>
              ) : items.length === 0 ? (
                <div className='flex flex-col items-center justify-center px-6 py-16 text-center'>
                  {hasActiveFilters ? (
                    <>
                      <p className='text-sm font-medium'>
                        {t(
                          'documents.noMatches',
                          'No documents match these filters'
                        )}
                      </p>
                      <p className='mt-1 max-w-sm text-xs text-muted-foreground'>
                        {t(
                          'documents.noMatchesHint',
                          'Clear a filter or try a different search.'
                        )}
                      </p>
                      <Button
                        variant='outline'
                        size='sm'
                        className='mt-4'
                        onClick={clearFilters}>
                        {t('documents.clearFilters', 'Clear filters')}
                      </Button>
                    </>
                  ) : (
                    <>
                      <div className='mb-3 flex h-10 w-10 items-center justify-center rounded-lg border bg-muted/40 text-muted-foreground'>
                        <ReceiptText className='h-5 w-5' />
                      </div>
                      <p className='text-sm font-medium'>
                        {t('documents.noDocuments', 'No documents yet')}
                      </p>
                      <p className='mt-1 max-w-md text-xs text-muted-foreground'>
                        {t(
                          'documents.noDocumentsHint',
                          'E-invoices are added automatically; other files can be added from the attachment view.'
                        )}
                      </p>
                    </>
                  )}
                </div>
              ) : (
                <div className='overflow-x-auto'>
                  <table className='w-full table-fixed caption-bottom text-xs'>
                    <thead>
                      <tr className='border-b'>
                        <th className='h-10 w-9 px-3 text-left'>
                          <Checkbox
                            checked={
                              allPageSelected
                                ? true
                                : somePageSelected
                                  ? 'indeterminate'
                                  : false
                            }
                            disabled={pageSelectableKeys.length === 0}
                            className='data-[state=indeterminate]:bg-primary data-[state=indeterminate]:text-primary-foreground'
                            onCheckedChange={(value) =>
                              togglePage(Boolean(value))
                            }
                            aria-label={t(
                              'documents.selectPage',
                              'Select all on this page'
                            )}
                          />
                        </th>
                        <th
                          aria-sort={ariaSort('title')}
                          className='h-10 px-4 text-left text-xs font-medium text-muted-foreground'>
                          {sortHeader(
                            t('documents.title', 'Title'),
                            'title',
                            'asc'
                          )}
                        </th>
                        <th
                          aria-sort={ariaSort('type')}
                          className='hidden h-10 w-[112px] px-3 text-left text-xs font-medium text-muted-foreground md:table-cell'>
                          {sortHeader(t('accounts.type'), 'type', 'asc')}
                        </th>
                        <th
                          aria-sort={ariaSort('document_date')}
                          className='hidden h-10 w-[108px] px-3 text-left text-xs font-medium text-muted-foreground sm:table-cell'>
                          {sortHeader(
                            t('attachment.date'),
                            'document_date',
                            'desc'
                          )}
                        </th>
                        <th
                          aria-sort={ariaSort('amount_gross')}
                          className='h-10 w-[128px] px-3 text-right text-xs font-medium text-muted-foreground'>
                          {sortHeader(
                            t('documents.amountGross', 'Gross'),
                            'amount_gross',
                            'desc',
                            true
                          )}
                        </th>
                        <th
                          aria-sort={ariaSort('status')}
                          className='hidden h-10 w-[104px] px-3 text-left text-xs font-medium text-muted-foreground lg:table-cell'>
                          {sortHeader(
                            t('documents.status', 'Status'),
                            'status',
                            'asc'
                          )}
                        </th>
                        <th className='hidden h-10 w-[200px] px-4 text-left text-xs font-medium text-muted-foreground sm:table-cell'>
                          {t('analytics.tags')}
                        </th>
                        <th className='h-10 w-[84px] px-3 text-right text-xs font-medium text-muted-foreground'>
                          {t('common.actions')}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {items.map((entry) => {
                        const invoice = entry.invoice
                        const type = entry.effective?.type
                        const title = effectiveTitle(entry)
                        const manageEntry = require_any_permission(
                          ['data:manage', 'data:manage:all'],
                          entry.account_id
                        )
                        return (
                          <tr
                            key={`${entry.account_id}-${entry.content_hash}`}
                            className='cursor-pointer border-b transition-colors last:border-b-0 hover:bg-muted/40'
                            onClick={() =>
                              setSelected({
                                accountId: entry.account_id,
                                contentHash: entry.content_hash,
                              })
                            }>
                            <td
                              className='px-3 py-2.5'
                              onClick={(e) => e.stopPropagation()}>
                              <Checkbox
                                checked={selectedKeys.has(entryKey(entry))}
                                disabled={!manageEntry}
                                onCheckedChange={(value) =>
                                  toggleKey(entryKey(entry), Boolean(value))
                                }
                                aria-label={t(
                                  'documents.selectDocument',
                                  'Select document'
                                )}
                              />
                            </td>
                            <td className='px-4 py-2.5'>
                              <div className='flex items-start gap-2.5'>
                                <span className='mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md border bg-muted/40 text-muted-foreground'>
                                  {invoice ? (
                                    <ReceiptText className='h-3.5 w-3.5' />
                                  ) : (
                                    <FileText className='h-3.5 w-3.5' />
                                  )}
                                </span>
                                <div className='min-w-0'>
                                  <button
                                    type='button'
                                    title={title}
                                    aria-label={`${t('documents.openDetails', 'Open details')}: ${title}`}
                                    onClick={(e) => {
                                      e.stopPropagation()
                                      setSelected({
                                        accountId: entry.account_id,
                                        contentHash: entry.content_hash,
                                      })
                                    }}
                                    className='block max-w-full truncate text-left font-medium underline-offset-4 hover:underline focus-visible:underline focus-visible:outline-none'>
                                    {title}
                                  </button>
                                  <div className='mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground'>
                                    {entry.effective?.correspondent_name && (
                                      <span className='max-w-[18rem] truncate'>
                                        {entry.effective.correspondent_name}
                                      </span>
                                    )}
                                    {entry.effective?.correspondent_vat && (
                                      <span className='font-mono'>
                                        {entry.effective.correspondent_vat}
                                      </span>
                                    )}
                                    {entry.hidden && (
                                      <span className='text-destructive'>
                                        {t('documents.hidden', 'Hidden')}
                                      </span>
                                    )}
                                  </div>
                                </div>
                              </div>
                            </td>
                            <td className='hidden px-3 py-2.5 text-xs md:table-cell'>
                              {type ? (
                                type.name
                              ) : (
                                <span className='text-muted-foreground'>—</span>
                              )}
                            </td>
                            <td className='hidden whitespace-nowrap px-3 py-2.5 text-xs tabular-nums sm:table-cell'>
                              {entry.effective?.document_date ?? (
                                <span className='text-muted-foreground'>—</span>
                              )}
                            </td>
                            <td className='whitespace-nowrap px-3 py-2.5 text-right text-xs font-medium tabular-nums'>
                              {formatMoney(
                                invoice?.amount_gross_minor,
                                invoice?.currency
                              )}
                            </td>
                            <td className='hidden px-3 py-2.5 lg:table-cell'>
                              <StatusPill status={entry.status} />
                            </td>
                            <td
                              className='hidden px-4 py-2.5 sm:table-cell'
                              onClick={(e) => e.stopPropagation()}>
                              <div className='flex min-w-[10rem] max-w-[16rem] flex-wrap items-center gap-1'>
                                {(entry.tags ?? []).map((tag) => (
                                  <TagChip key={tag.id} tag={tag} />
                                ))}
                                {manageEntry && (
                                  <TagPicker
                                    accountId={entry.account_id}
                                    contentHash={entry.content_hash}
                                    tags={
                                      tagsByAccount[entry.account_id] ?? []
                                    }
                                    attachedIds={(entry.tags ?? []).map(
                                      (tag) => tag.id
                                    )}
                                    onChanged={() => undefined}
                                    trigger={
                                      <Button
                                        type='button'
                                        variant='ghost'
                                        size='icon'
                                        aria-label={t(
                                          'documents.addTag',
                                          'Add tag'
                                        )}
                                        title={t('documents.addTag', 'Add tag')}
                                        onClick={(e) => e.stopPropagation()}
                                        className='h-6 w-6 rounded-full text-muted-foreground hover:text-foreground'>
                                        <Plus className='h-3.5 w-3.5' />
                                      </Button>
                                    }
                                  />
                                )}
                              </div>
                            </td>
                            <td
                              className='px-3 py-2.5 text-right'
                              onClick={(e) => e.stopPropagation()}>
                              <div className='flex items-center justify-end gap-1'>
                                <Button
                                  type='button'
                                  variant='ghost'
                                  size='icon'
                                  className='h-7 w-7 text-muted-foreground hover:text-foreground'
                                  aria-label={t('attachment.preview')}
                                  title={t('attachment.preview')}
                                  onClick={() => handlePreviewRow(entry)}>
                                  <Eye className='h-3.5 w-3.5' />
                                </Button>
                                <Button
                                  type='button'
                                  variant='ghost'
                                  size='icon'
                                  className='h-7 w-7 text-muted-foreground hover:text-foreground'
                                  aria-label={t('attachment.download')}
                                  title={t('attachment.download')}
                                  onClick={() => handleDownloadRow(entry)}>
                                  <Download className='h-3.5 w-3.5' />
                                </Button>
                              </div>
                            </td>
                          </tr>
                        )
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
            )}

            {total > 0 && (
              <TablePagination
                pageSize={pageSize}
                pageIndex={page - 1}
                totalItems={total}
                hasNextPage={() => page < totalPages}
                setPageIndex={(index) => setPage(index + 1)}
                setPageSize={handlePageSizeChange}
                pageSizeOptions={PAGE_SIZE_OPTIONS}
              />
            )}
          </section>
        </div>
      </div>

      {previewOcc && (
        <AttachmentPreview
          open
          onOpenChange={(open) => !open && setPreviewOcc(null)}
          accountId={previewOcc.account_id}
          envelopeId={previewOcc.envelope_id}
          contentHash={previewOcc.content_hash}
          contentType={previewOcc.content_type}
          fileName={previewOcc.filename ?? previewOcc.attachment_id}
        />
      )}
      {selected && (
        <DocumentDetailSheet
          accountId={selected.accountId}
          contentHash={selected.contentHash}
          accountEmail={accounts.find((a) => a.id === selected.accountId)?.email}
          canManage={require_any_permission(
            ['data:manage', 'data:manage:all'],
            selected.accountId
          )}
          onClose={() => setSelected(null)}
        />
      )}
      {manageOpen && (
        <ManageDocumentsDialog
          open={manageOpen}
          onOpenChange={setManageOpen}
          accounts={accounts}
          initialAccountId={selectedAccount}
          initialTab={manageTab}
        />
      )}
      <Dialog open={exportOpen} onOpenChange={setExportOpen}>
        <DialogContent
          aria-describedby={undefined}
          className='w-full sm:max-w-md'>
          <DialogHeader>
            <DialogTitle>
              {t('documents.exportTitle', 'Export documents')}
            </DialogTitle>
            <DialogDescription>
              {t(
                'documents.exportScope',
                'Exports the entire filtered selection, not just the current page.'
              )}
            </DialogDescription>
          </DialogHeader>
          <div className='space-y-3'>
            <div className='rounded-lg border bg-muted/30 px-3 py-2.5'>
              {activeFilters.length === 0 ? (
                <p className='text-sm'>
                  {t(
                    'documents.exportAll',
                    'All visible documents (no filters)'
                  )}
                </p>
              ) : (
                <div className='space-y-1.5'>
                  <p className='text-xs text-muted-foreground'>
                    {t('documents.exportFilters', 'Included filters')}
                  </p>
                  <div className='space-y-1'>
                    {activeFilters.map((item) => (
                      <div
                        key={item.label}
                        className='flex items-baseline justify-between gap-3 text-xs'>
                        <span className='shrink-0 text-muted-foreground'>
                          {item.label}
                        </span>
                        <span className='min-w-0 truncate font-medium text-foreground'>
                          {item.value}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
            <p className='text-sm font-medium'>
              {exportCount === undefined
                ? t('common.loading')
                : exportCount === 1
                  ? t('documents.resultCountOne', {
                      count: exportCount,
                      defaultValue: '{{count}} document',
                    })
                  : t('documents.resultCount', {
                      count: exportCount,
                      defaultValue: '{{count}} documents',
                    })}
            </p>
            <p className='text-xs leading-relaxed text-muted-foreground'>
              {t(
                'documents.exportContents',
                'The ZIP contains every original file, an invoices.csv index and a manifest.json with SHA-256 checksums and source mail metadata.'
              )}
            </p>
            <p className='text-xs text-muted-foreground'>
              {t(
                'documents.exportHiddenNote',
                'Hidden documents are never included.'
              )}
            </p>
          </div>
          <DialogFooter>
            <Button variant='outline' onClick={() => setExportOpen(false)}>
              {t('common.cancel')}
            </Button>
            <Button
              onClick={() => exportMutation.mutate()}
              disabled={
                exportMutation.isPending ||
                exportCountQuery.isLoading ||
                exportCount === 0
              }>
              {exportMutation.isPending ? (
                <Loader2 className='h-4 w-4 animate-spin' />
              ) : (
                <Download className='h-4 w-4' />
              )}
              {exportMutation.isPending
                ? t('exports.exporting')
                : t('documents.exportAction', 'Download ZIP')}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      </Main>
    </>
  )
}
