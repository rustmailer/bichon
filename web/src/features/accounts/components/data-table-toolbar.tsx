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


import { Table } from '@tanstack/react-table'
import { Star } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { cn } from '@/lib/utils'

interface DataTableToolbarProps<TData> {
  table: Table<TData>
}

export function DataTableToolbar<TData>({
  table,
}: DataTableToolbarProps<TData>) {
  const { t } = useTranslation()
  const favoriteColumn = table.getColumn('favorite')
  const favoritesOnly = favoriteColumn?.getFilterValue() === 0

  return (
    <div className='flex items-center justify-between'>
      <div className='flex flex-1 flex-col-reverse items-start gap-y-2 sm:flex-row sm:items-center sm:space-x-2'>
        <Input
          placeholder={t('settings.filterAccount')}
          value={(table.getState().globalFilter as string) ?? ''}
          onChange={(event) => {
            table.setGlobalFilter(event.target.value);
          }}
          className='h-8 w-80'
        />
        <Button
          type='button'
          variant={favoritesOnly ? 'secondary' : 'outline'}
          size='sm'
          className='h-8 gap-1.5'
          aria-pressed={favoritesOnly}
          onClick={() =>
            favoriteColumn?.setFilterValue(favoritesOnly ? undefined : 0)
          }
        >
          <Star
            className={cn(
              'h-3.5 w-3.5',
              favoritesOnly && 'fill-amber-400 text-amber-500'
            )}
          />
          {t('accounts.favoritesOnly', 'Favorites only')}
        </Button>
      </div>
    </div>
  )
}
