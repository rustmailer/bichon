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


import { useState, MouseEvent as ReactMouseEvent, useEffect } from 'react'
import {
  ColumnDef,
  ColumnFiltersState,
  Row,
  RowData,
  flexRender,
  getCoreRowModel,
  getFacetedRowModel,
  getFacetedUniqueValues,
  getFilteredRowModel,
  getSortedRowModel,
  useReactTable,
} from '@tanstack/react-table'
import { type Table } from '@tanstack/react-table'
import {
  Table as ShadcnTable,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { useTranslation } from 'react-i18next'
import { EmailEnvelope } from '@/api'
import { cn } from '@/lib/utils'
import { useSearchContext } from '../context'
import { ScrollArea } from '@/components/ui/scroll-area'



declare module '@tanstack/react-table' {
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  interface ColumnMeta<TData extends RowData, TValue> {
    className: string
    /** Relative share of the table width; columns are never wider than fit. */
    weight?: number
  }
}

interface DataTableProps {
  columns: ColumnDef<EmailEnvelope>[]
  data: EmailEnvelope[]
  onRowClick: (e: ReactMouseEvent<HTMLTableRowElement, MouseEvent>, row: Row<EmailEnvelope>) => void
  setSortBy: (sortBy: "DATE" | "SIZE" | "RELEVANCE") => void
  setSortOrder: (value: "desc" | "asc") => void
  children?: (table: Table<EmailEnvelope>) => React.ReactNode
}

export function SearchTable({ columns, data, onRowClick, setSortBy, setSortOrder, children }: DataTableProps) {
  const { sorting, setSorting } = useSearchContext()
  const { t } = useTranslation()
  const [rowSelection, setRowSelection] = useState({})
  const [columnFilters, setColumnFilters] = useState<ColumnFiltersState>([])

  useEffect(() => {
    // With no column sorted we leave the URL sort params unset, so the
    // backend default applies (RELEVANCE when the query has a text term,
    // DATE otherwise).
    const [value] = sorting
    if (!value) return
    setSortBy(value.id.toUpperCase() as "DATE" | "SIZE")
    setSortOrder(value.desc ? "desc" : "asc")
  }, [sorting])

  const table = useReactTable({
    data,
    columns,
    state: {
      sorting,
      rowSelection,
      columnFilters,
    },
    enableRowSelection: true,
    onRowSelectionChange: setRowSelection,
    onSortingChange: setSorting,
    onColumnFiltersChange: setColumnFilters,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getFacetedRowModel: getFacetedRowModel(),
    getFacetedUniqueValues: getFacetedUniqueValues(),
  })

  // Fixed layout, with each visible column taking a share of the window
  // instead of its intrinsic width. Long content truncates inside the cell;
  // the table itself never scrolls sideways.
  const visibleColumns = table.getVisibleLeafColumns()
  const weights = visibleColumns.map(
    (column) => Math.max(column.columnDef.meta?.weight ?? 1, 0.1)
  )
  const totalWeight = weights.reduce((sum, weight) => sum + weight, 0)

  return (
    <div className="flex flex-1 flex-col gap-0.5">
      {children && (<>{children(table)}</>)}
      <ScrollArea
        className='h-[calc(100vh-17rem)] rounded-md border'
        orientation='both'
      >
        <ShadcnTable className='w-full min-w-[860px] table-fixed text-xs lg:min-w-0'>
          <colgroup>
            {visibleColumns.map((column, index) => (
              <col
                key={column.id}
                style={{ width: `${(weights[index] / totalWeight) * 100}%` }}
              />
            ))}
          </colgroup>
          <TableHeader>
            {table.getHeaderGroups().map((headerGroup) => (
              <TableRow key={headerGroup.id} className='group/row h-6'>
                {headerGroup.headers.map((header) => {
                  return (
                    <TableHead
                      key={header.id}
                      colSpan={header.colSpan}
                      className={cn('h-6 overflow-hidden py-0.5', header.column.columnDef.meta?.className ?? '')}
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
                  className="group/row cursor-pointer transition-colors hover:bg-accent/50 h-6"
                  onClick={(e) => onRowClick(e, row)}
                >
                  {row.getVisibleCells().map((cell) => (
                    <TableCell
                      key={cell.id}
                      className={cn('overflow-hidden py-0.5 px-2', cell.column.columnDef.meta?.className ?? '')}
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
        </ShadcnTable>
      </ScrollArea>
    </div>
  )
}
