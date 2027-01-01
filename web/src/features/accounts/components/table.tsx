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


import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import {
  ColumnDef,
  ColumnFiltersState,
  RowData,
  SortingState,
  VisibilityState,
  flexRender,
  getCoreRowModel,
  getFacetedRowModel,
  getFacetedUniqueValues,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
} from '@tanstack/react-table'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { DataTablePagination } from '@/components/data-table-pagination'
import { cn } from '@/lib/utils'
import { loadPageSize } from '@/lib/pagination'
import { DataTableToolbar } from './data-table-toolbar'
import { useTranslation } from 'react-i18next'
import { AccountModel } from '@/api/account/api'
import { useFavoriteAccount } from '@/context/favorite-account-context'
import { distribute_column_widths } from './table-column-widths'

declare module '@tanstack/react-table' {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  interface ColumnMeta<TData extends RowData, TValue> {
    className: string
    /** Relative share of the table width; columns are never wider than fit. */
    weight?: number
    /**
     * Minimum pixel width for columns whose cells carry no header title to
     * measure (the favourite star and the row-action menu).
     */
    minWidth?: number
  }
}

interface DataTableProps {
  columns: ColumnDef<AccountModel>[]
  data: AccountModel[]
}

function initialPageSize(): number {
  return loadPageSize('bichon_accounts_page_size', 10)
}

/**
 * Minimum column width (in px) a header cell needs to show its title without
 * clipping or ellipsizing it. Returns 0 for headers that render no title
 * (the star / action columns). Sortable headers also carry the button padding
 * and the sort icon, which the title span alone does not include.
 */
function measure_header_min_width(th: Element): number {
  const title = th.querySelector<HTMLElement>('[data-header-title]')
  if (!title) return 0
  const px = (value: string) => parseFloat(value) || 0
  const thStyle = window.getComputedStyle(th)
  let content = title.scrollWidth
  const button = title.closest('button')
  if (button) {
    const buttonStyle = window.getComputedStyle(button)
    const children = Array.from(button.children)
    content = px(buttonStyle.paddingLeft) + px(buttonStyle.paddingRight)
    children.forEach((child, index) => {
      if (index > 0) content += px(buttonStyle.columnGap)
      if (child === title) {
        // scrollWidth is the full (unclipped) title width even while the
        // span is truncated by its narrower column.
        content += title.scrollWidth
      } else {
        const style = window.getComputedStyle(child)
        content +=
          child.getBoundingClientRect().width +
          px(style.marginLeft) +
          px(style.marginRight)
      }
    })
  }
  // +1 guards against fractional text widths rounding down into an ellipsis.
  return Math.ceil(px(thStyle.paddingLeft) + px(thStyle.paddingRight) + content) + 1
}


export function AccountTable({ columns, data }: DataTableProps) {
  const { t, i18n } = useTranslation()
  const { favoriteAccountIds } = useFavoriteAccount()
  // The star state reaches TanStack through the hidden `favorite` column's
  // accessor, but its filtered row model is memoized on the data identity.
  // Reusing the same array would leave it cached with the old star state, so
  // the favorites-only filter would not see a freshly starred account.
  const tableData = useMemo(
    () => data.slice(),
    // The id set is unused inside the callback on purpose: it only bumps the
    // data identity so TanStack recomputes the filtered row model.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [data, favoriteAccountIds]
  )
  const [rowSelection, setRowSelection] = useState({})
  // The synthetic `favorite` column feeds the toolbar's filter, but never
  // shows a header or cell.
  const [columnVisibility, setColumnVisibility] = useState<VisibilityState>({
    favorite: false,
  })
  const [columnFilters, setColumnFilters] = useState<ColumnFiltersState>([])
  const [sorting, setSorting] = useState<SortingState>(() => {
    const saved = localStorage.getItem('bichon_accounts_sorting');
    return saved ? JSON.parse(saved) : [];
  })

  // Persist sorting state to localStorage
  const prevSortingRef = useRef(sorting);
  useEffect(() => {
    if (prevSortingRef.current !== sorting) {
      localStorage.setItem('bichon_accounts_sorting', JSON.stringify(sorting));
      prevSortingRef.current = sorting;
    }
  }, [sorting]);

  const table = useReactTable({
    data: tableData,
    columns,
    state: {
      sorting,
      columnVisibility: { ...columnVisibility, favorite: false },
      rowSelection,
      columnFilters,
    },
    initialState: {
      pagination: {
        pageIndex: 0,
        pageSize: initialPageSize(),
      }
    },
    enableRowSelection: true,
    onRowSelectionChange: setRowSelection,
    onSortingChange: setSorting,
    onColumnFiltersChange: setColumnFilters,
    onColumnVisibilityChange: setColumnVisibility,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getFacetedRowModel: getFacetedRowModel(),
    getFacetedUniqueValues: getFacetedUniqueValues(),
  })

  const visibleColumns = table.getVisibleLeafColumns()
  const weights = visibleColumns.map(
    (column) => Math.max(column.columnDef.meta?.weight ?? 1, 0.1)
  )
  const totalWeight = weights.reduce((sum, weight) => sum + weight, 0)
  const visibleColumnKey = visibleColumns.map((column) => column.id).join('|')

  const scrollRef = useRef<HTMLDivElement>(null)
  const tableRef = useRef<HTMLTableElement>(null)
  const [containerWidth, setContainerWidth] = useState(0)
  const [headerMinWidths, setHeaderMinWidths] = useState<number[]>([])

  // The table fills its container, so its column widths depend on the width
  // available to the scroll wrapper.
  useLayoutEffect(() => {
    const el = scrollRef.current
    if (!el) return
    const update = () => setContainerWidth(el.clientWidth)
    update()
    if (typeof ResizeObserver === 'undefined') {
      window.addEventListener('resize', update)
      return () => window.removeEventListener('resize', update)
    }
    const observer = new ResizeObserver(update)
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  // Measure how much room each header title needs (#432). Re-run when the
  // visible columns or the language (which changes the titles) do, and once
  // web fonts finish loading since that changes the text width.
  useLayoutEffect(() => {
    const tableEl = tableRef.current
    if (!tableEl) return
    let cancelled = false
    const measure = () => {
      if (cancelled || !tableRef.current) return
      const headers = tableRef.current.querySelectorAll(
        'thead tr:first-child > th',
      )
      const widths = Array.from(headers, measure_header_min_width)
      setHeaderMinWidths((previous) =>
        previous.length === widths.length &&
        previous.every((value, index) => Math.abs(value - widths[index]) < 0.5)
          ? previous
          : widths,
      )
    }
    measure()
    if (typeof document !== 'undefined' && document.fonts?.ready) {
      document.fonts.ready.then(measure).catch(() => {})
    }
    return () => {
      cancelled = true
    }
  }, [visibleColumnKey, i18n.language])

  const layout =
    containerWidth > 0 && headerMinWidths.length === weights.length
      ? distribute_column_widths(
          weights,
          headerMinWidths.map((width, index) =>
            Math.max(
              width,
              visibleColumns[index].columnDef.meta?.minWidth ?? 0,
            ),
          ),
          containerWidth,
        )
      : null

  return (
    <div className='space-y-4'>
      <DataTableToolbar table={table} />
      <div ref={scrollRef} className='overflow-x-auto rounded-md border'>
        <Table
          ref={tableRef}
          className={cn('table-fixed', !layout && 'w-full min-w-[900px] lg:min-w-0')}
          style={layout ? { width: layout.totalWidth } : undefined}
        >
          <colgroup>
            {visibleColumns.map((column, index) => (
              <col
                key={column.id}
                style={{
                  width: layout
                    ? `${layout.widths[index]}px`
                    : `${(weights[index] / totalWeight) * 100}%`,
                }}
              />
            ))}
          </colgroup>
          <TableHeader>
            {table.getHeaderGroups().map((headerGroup) => (
              <TableRow key={headerGroup.id} className='group/row'>
                {headerGroup.headers.map((header) => {
                  return (
                    <TableHead
                      key={header.id}
                      colSpan={header.colSpan}
                      className={cn('overflow-hidden', header.column.columnDef.meta?.className)}
                    >
                      {header.isPlaceholder
                        ? null
                        : flexRender(
                          header.column.columnDef.header,
                          header.getContext()
                        )}
                    </TableHead>
                  )
                })}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {table.getRowModel().rows?.length ? (
              table.getRowModel().rows.map((row) => (
                <TableRow
                  key={row.id}
                  data-state={row.getIsSelected() && 'selected'}
                  className={row.original.deleting ? 'opacity-50' : 'group/row'}
                >
                  {row.getVisibleCells().map((cell) => (
                    <TableCell
                      key={cell.id}
                      className={cn('overflow-hidden', cell.column.columnDef.meta?.className)}
                    >
                      {flexRender(
                        cell.column.columnDef.cell,
                        cell.getContext()
                      )}
                    </TableCell>
                  ))}
                </TableRow>
              ))
            ) : (
              <TableRow>
                <TableCell
                  colSpan={columns.length}
                  className='h-24 text-center'
                >
                  {t('common.table.noResults')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </div>
      <DataTablePagination
        table={table}
        storageKey='bichon_accounts_page_size'
        allowAll
      />
    </div>
  )
}
