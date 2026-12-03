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

import { type ReactNode, useState } from 'react'
import { Link } from '@tanstack/react-router'
import { ChevronsUpDown } from 'lucide-react'
import { cn } from '@/lib/utils'
import {
  Sheet,
  SheetContent,
  SheetHeader,
  SheetTitle,
} from '@/components/ui/sheet'
import { useTranslation } from 'react-i18next'

export interface UsersNavItem {
  href: string
  title: string
  icon: ReactNode
}

function NavList({
  items,
  activeHref,
  label,
  onNavigate,
}: {
  items: UsersNavItem[]
  activeHref: string
  label: string
  onNavigate?: () => void
}) {
  return (
    <nav aria-label={label} className='flex flex-col gap-0.5 px-3 py-3'>
      {items.map((item) => {
        const active = item.href === activeHref
        return (
          <Link
            key={item.href}
            to={item.href}
            onClick={onNavigate}
            aria-current={active ? 'page' : undefined}
            className={cn(
              'group flex h-8 items-center gap-2.5 rounded-md px-2 text-sm outline-none transition-colors',
              'focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background',
              active
                ? 'bg-background font-medium text-foreground shadow-sm ring-1 ring-border/60'
                : 'text-muted-foreground hover:bg-accent/60 hover:text-foreground'
            )}
          >
            <span
              className={cn(
                'flex size-4 shrink-0 items-center justify-center',
                active
                  ? 'text-primary'
                  : 'text-muted-foreground group-hover:text-foreground'
              )}
            >
              {item.icon}
            </span>
            <span className='truncate'>{item.title}</span>
          </Link>
        )
      })}
    </nav>
  )
}

/** The persistent index on wide screens, matching the settings workspace. */
export function UsersRail({
  items,
  activeHref,
}: {
  items: UsersNavItem[]
  activeHref: string
}) {
  const { t } = useTranslation()
  return (
    <aside className='hidden w-56 shrink-0 flex-col border-r border-border/70 bg-muted/30 xl:flex'>
      <div className='flex h-14 shrink-0 items-center border-b border-border/70 px-5'>
        <span className='text-sm font-semibold'>{t('navigation.users')}</span>
      </div>
      <div className='min-h-0 flex-1 overflow-y-auto'>
        <NavList
          items={items}
          activeHref={activeHref}
          label={t('navigation.users')}
        />
      </div>
    </aside>
  )
}

/** Narrow screens get the same index in a sheet, behind the page title. */
export function UsersMobileNav({
  items,
  activeHref,
}: {
  items: UsersNavItem[]
  activeHref: string
}) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const activeItem =
    items.find((item) => item.href === activeHref) ?? items[0]

  return (
    <div className='flex h-14 shrink-0 items-center gap-3 border-b border-border/70 px-6 xl:hidden'>
      <h1 className='min-w-0 flex-1 truncate text-lg font-semibold'>
        {activeItem?.title}
      </h1>
      <button
        type='button'
        onClick={() => setOpen(true)}
        aria-label={t('navigation.users')}
        className='flex size-9 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring'
      >
        <ChevronsUpDown className='size-4' />
      </button>
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetContent
          side='left'
          hideFullscreen
          aria-describedby={undefined}
          className='w-[min(20rem,85vw)] gap-0 p-0'
        >
          <SheetHeader className='border-b border-border/70 px-4 py-4 text-left'>
            <SheetTitle className='text-sm'>{t('navigation.users')}</SheetTitle>
          </SheetHeader>
          <div className='min-h-0 flex-1 overflow-y-auto pt-1'>
            <NavList
              items={items}
              activeHref={activeHref}
              label={t('navigation.users')}
              onNavigate={() => setOpen(false)}
            />
          </div>
        </SheetContent>
      </Sheet>
    </div>
  )
}
