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


import { useState } from 'react'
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
import { ScrollArea } from '@/components/ui/scroll-area'
import type { SettingsNavGroup } from './nav-model'

function NavList({
  groups,
  activeHref,
  label,
  onNavigate,
}: {
  groups: SettingsNavGroup[]
  activeHref: string
  label: string
  onNavigate?: () => void
}) {
  return (
    <nav aria-label={label} className='flex flex-col px-3 pb-4 pt-1'>
      {groups.map((group, groupIndex) => (
        <div key={group.name || groupIndex}>
          {group.name && (
            <p
              className={cn(
                'px-2 pb-1 text-xs font-medium text-muted-foreground',
                groupIndex === 0 ? 'pt-2' : 'pt-5'
              )}
            >
              {group.name}
            </p>
          )}
          <div className='flex flex-col gap-0.5'>
            {group.items.map((item) => {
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
                  {item.badge && (
                    <span className='ml-auto shrink-0 rounded-full border px-1.5 py-0.5 text-[10px] font-medium text-muted-foreground'>
                      {item.badge}
                    </span>
                  )}
                </Link>
              )
            })}
          </div>
        </div>
      ))}
    </nav>
  )
}

/** The persistent index on wide screens: every settings page is visible at
 *  once, grouped, instead of revealing one group at a time. */
export function SettingsRail({
  groups,
  activeHref,
}: {
  groups: SettingsNavGroup[]
  activeHref: string
}) {
  const { t } = useTranslation()
  return (
    <aside className='hidden w-56 shrink-0 flex-col border-r border-border/70 bg-muted/30 xl:flex'>
      <div className='flex h-14 shrink-0 items-center border-b border-border/70 px-5'>
        <span className='text-sm font-semibold'>{t('settings.title')}</span>
      </div>
      <ScrollArea
        className='min-h-0 flex-1'
        viewportClassName='[&>div]:!block'
      >
        <NavList
          groups={groups}
          activeHref={activeHref}
          label={t('settings.title')}
        />
      </ScrollArea>
    </aside>
  )
}

/** Narrow screens get the same index in a sheet, behind the page title. */
export function SettingsMobileNav({
  groups,
  activeHref,
}: {
  groups: SettingsNavGroup[]
  activeHref: string
}) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const activeItem =
    groups.flatMap((group) => group.items).find((item) => item.href === activeHref) ??
    groups[0]?.items[0]

  return (
    <div className='flex h-14 shrink-0 items-center gap-3 border-b border-border/70 px-6 xl:hidden'>
      <h1 className='min-w-0 flex-1 truncate text-lg font-semibold'>
        {activeItem?.title}
      </h1>
      <button
        type='button'
        onClick={() => setOpen(true)}
        aria-label={t('settings.title')}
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
            <SheetTitle className='text-sm'>{t('settings.title')}</SheetTitle>
          </SheetHeader>
          <ScrollArea
            className='min-h-0 flex-1'
            viewportClassName='[&>div]:!block'
          >
            <NavList
              groups={groups}
              activeHref={activeHref}
              label={t('settings.title')}
              onNavigate={() => setOpen(false)}
            />
          </ScrollArea>
        </SheetContent>
      </Sheet>
    </div>
  )
}
