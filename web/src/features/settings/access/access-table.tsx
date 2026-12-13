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

import { useMemo, useState } from 'react'
import {
  type Column,
  type ColumnDef,
  type ColumnFiltersState,
  type SortingState,
  flexRender,
  getCoreRowModel,
  getFilteredRowModel,
  getPaginationRowModel,
  getSortedRowModel,
  useReactTable,
} from '@tanstack/react-table'
import {
  ArrowDown,
  ArrowUp,
  ChevronsUpDown,
  Search,
  X,
} from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { DataTablePagination } from '@/components/data-table-pagination'
import { loadPageSize } from '@/lib/pagination'

export interface AccessRow {
  accountId: number
  email: string
  role?: string
}

function SortHeader<TData, TValue>({
  column,
  title,
}: {
  column: Column<TData, TValue>
  title: string
}) {
  const sorted = column.getIsSorted()
  return (
    <Button
      variant='ghost'
      size='sm'
      className='-ml-2 h-8 gap-1.5 px-2 text-xs font-medium text-muted-foreground hover:text-foreground'
      onClick={column.getToggleSortingHandler()}
    >
      {title}
      {sorted === 'asc' ? (
        <ArrowUp className='size-3.5' />
      ) : sorted === 'desc' ? (
        <ArrowDown className='size-3.5' />
      ) : (
        <ChevronsUpDown className='size-3.5 opacity-40' />
      )}
    </Button>
  )
}

const columnWidth = (id: string) =>
  id === 'account' ? 'w-[54%]' : id === 'role' ? 'w-[22%]' : 'w-[24%]'

interface AccessTableProps {
  rows: AccessRow[]
  onPermissions: (accountId: number) => void
}

export function AccessTable({ rows, onPermissions }: AccessTableProps) {
  const { t } = useTranslation()
  const [globalFilter, setGlobalFilter] = useState('')
  const [sorting, setSorting] = useState<SortingState>([
    { id: 'account', desc: false },
  ])
  const [columnFilters, setColumnFilters] = useState<ColumnFiltersState>([])

  const roles = useMemo(
    () =>
      Array.from(
        new Set(
          rows
            .map((row) => row.role)
            .filter((role): role is string => Boolean(role))
        )
      ).sort((a, b) => a.localeCompare(b)),
    [rows]
  )

  const columns = useMemo<ColumnDef<AccessRow>[]>(
    () => [
      {
        id: 'account',
        accessorFn: (row) => row.email,
        header: ({ column }) => (
          <SortHeader column={column} title={t('common.account')} />
        ),
        cell: ({ row }) => (
          <div className='flex min-w-0 items-center gap-3'>
            <div className='flex size-7 shrink-0 items-center justify-center rounded-full bg-muted text-[11px] font-semibold text-muted-foreground'>
              {row.original.email.charAt(0).toUpperCase()}
            </div>
            <div className='min-w-0'>
              <div
                className='truncate text-xs font-medium'
                title={row.original.email}
              >
                {row.original.email}
              </div>
              <div className='truncate text-xs text-muted-foreground'>
                {t('settings.profile.account.id', {
                  id: row.original.accountId,
                })}
              </div>
            </div>
          </div>
        ),
      },
      {
        id: 'role',
        accessorFn: (row) => row.role ?? '',
        header: ({ column }) => (
          <SortHeader
            column={column}
            title={t('settings.profile.section.roles')}
          />
        ),
        filterFn: 'equals',
        cell: ({ row }) =>
          row.original.role ? (
            <Badge variant='secondary' className='font-normal'>
              {row.original.role}
            </Badge>
          ) : (
            <span className='text-sm text-muted-foreground'>—</span>
          ),
      },
      {
        id: 'actions',
        header: () => (
          <div className='text-right'>{t('common.actions')}</div>
        ),
        enableSorting: false,
        cell: ({ row }) => (
          <div className='flex justify-end'>
            <Button
              variant='outline'
              size='sm'
              onClick={() => onPermissions(row.original.accountId)}
            >
              {t('settings.profile.button.permissions')}
            </Button>
          </div>
        ),
      },
    ],
    [onPermissions, t]
  )

  const table = useReactTable({
    data: rows,
    columns,
    state: {
      sorting,
      globalFilter,
      columnFilters,
    },
    initialState: {
      pagination: {
        pageIndex: 0,
        pageSize: loadPageSize('bichon_access_page_size', 20),
      },
    },
    globalFilterFn: (row, _columnId, filterValue) => {
      const query = String(filterValue ?? '')
        .trim()
        .toLowerCase()
      if (!query) return true
      return (
        row.original.email.toLowerCase().includes(query) ||
        String(row.original.accountId).includes(query)
      )
    },
    onSortingChange: setSorting,
    onGlobalFilterChange: setGlobalFilter,
    onColumnFiltersChange: setColumnFilters,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getPaginationRowModel: getPaginationRowModel(),
  })

  const roleColumn = table.getColumn('role')
  const roleFilter = (roleColumn?.getFilterValue() as string | undefined) ?? 'all'
  const shown = table.getFilteredRowModel().rows.length

  return (
    <div className='space-y-4'>
      <div className='flex flex-col gap-3 sm:flex-row sm:items-center'>
        <div className='relative w-full sm:max-w-sm'>
          <Search className='pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground' />
          <Input
            value={globalFilter}
            onChange={(event) => setGlobalFilter(event.target.value)}
            placeholder={t('accessTokens.filterByEmailAddressOrAccountId')}
            className='h-8 pl-8 pr-8'
            aria-label={t('common.search')}
          />
          {globalFilter && (
            <button
              type='button'
              onClick={() => setGlobalFilter('')}
              aria-label={t('common.search')}
              className='absolute right-1.5 top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-sm text-muted-foreground hover:text-foreground'
            >
              <X className='size-3.5' />
            </button>
          )}
        </div>

        {roles.length > 0 && (
          <Select
            value={roleFilter}
            onValueChange={(value) =>
              roleColumn?.setFilterValue(value === 'all' ? undefined : value)
            }
          >
            <SelectTrigger
              className='h-8 w-full text-sm sm:w-[180px]'
              aria-label={t('settings.profile.section.roles')}
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value='all'>{t('common.all')}</SelectItem>
              {roles.map((role) => (
                <SelectItem key={role} value={role}>
                  {role}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}

        <span className='text-xs tabular-nums text-muted-foreground sm:ml-auto'>
          {shown} / {rows.length}
        </span>
      </div>

      <div className='overflow-x-auto rounded-md border'>
        <Table className='w-full min-w-[540px] table-fixed'>
          <TableHeader>
            {table.getHeaderGroups().map((headerGroup) => (
              <TableRow key={headerGroup.id}>
                {headerGroup.headers.map((header) => (
                  <TableHead
                    key={header.id}
                    colSpan={header.colSpan}
                    className={columnWidth(header.column.id)}
                  >
                    {header.isPlaceholder
                      ? null
                      : flexRender(
                          header.column.columnDef.header,
                          header.getContext()
                        )}
                  </TableHead>
                ))}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {table.getRowModel().rows.length ? (
              table.getRowModel().rows.map((row) => (
                <TableRow key={row.id}>
                  {row.getVisibleCells().map((cell) => (
                    <TableCell
                      key={cell.id}
                      className={`py-2.5 ${columnWidth(cell.column.id)}`}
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
                  className='h-24 text-center text-sm text-muted-foreground'
                >
                  {t('common.table.noResults')}
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </div>

      {rows.length > 0 && (
        <DataTablePagination
          table={table}
          storageKey='bichon_access_page_size'
          allowAll
        />
      )}
    </div>
  )
}
