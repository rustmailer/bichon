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

import { useCallback, useEffect, useRef, useState } from 'react'
import { Link, useLocation } from '@tanstack/react-router'
import { useBranding } from '@/hooks/use-branding'
import { useBrandLogo } from '@/hooks/use-brand-logo'
import { editionBrandName, useEdition } from '@/hooks/use-edition'
import {
  NavigationMenu,
  NavigationMenuContent,
  NavigationMenuItem,
  NavigationMenuLink,
  NavigationMenuList,
  NavigationMenuTrigger,
} from '@/components/ui/navigation-menu'
import { cn } from '@/lib/utils'
import { useSidebarData } from './data/sidebar-data'
import { HeaderActions } from './fixed-header'
import type { NavItem, NavLink } from './types'

const HOVER_OPEN_DELAY_MS = 120
const HOVER_CLOSE_DELAY_MS = 150
/**
 * A touch panel that reports itself as a mouse can deliver a duplicate click
 * or a pointer leave as part of the same tap. Clicks and leaves inside this
 * window after a menu opened are not treated as "close the menu": otherwise
 * the dropdown vanished before a sub-item could be tapped (#424).
 */
const TAP_GRACE_MS = 500

/** Collapsible entries are flattened: a top bar has no room for a third level. */
function visibleLinks(items: NavItem[]): NavLink[] {
  const links: NavLink[] = []
  for (const item of items) {
    if (item.visible === false) continue
    if ('items' in item && item.items) {
      for (const nested of item.items) {
        if (nested.visible === false) continue
        links.push({ ...nested, title: `${item.title} · ${nested.title}` })
      }
    } else {
      links.push(item as NavLink)
    }
  }
  return links
}

function isActive(pathname: string, url?: string) {
  if (!url) return false
  if (url === '/') return pathname === '/'
  const base = url.endsWith('/') ? url.slice(0, -1) : url
  return pathname === base || pathname.startsWith(`${base}/`)
}

export function TopNav() {
  const { navGroups } = useSidebarData()
  const { pathname } = useLocation()
  const { edition, version } = useEdition()
  const { companyName } = useBranding()
  const logo = useBrandLogo()
  const displayName = companyName || editionBrandName(edition)

  // The menu is controlled here because Radix's built-in hover handling
  // treats touch hardware that emits mouse-style pointer events as "hover
  // left" right after a tap, closing the menu again (#424). Opening is split
  // by input: mouse hover opens and leave closes, while click/tap toggles and
  // stays open until an explicit close (outside tap, Esc, link selection).
  const [openId, setOpenId] = useState('')
  const openedByHover = useRef(false)
  const openedAt = useRef(0)
  const hoverOpenTimer = useRef<number | undefined>(undefined)
  const hoverCloseTimer = useRef<number | undefined>(undefined)

  const clearHoverTimers = useCallback(() => {
    window.clearTimeout(hoverOpenTimer.current)
    window.clearTimeout(hoverCloseTimer.current)
  }, [])

  useEffect(() => clearHoverTimers, [clearHoverTimers])

  const handleValueChange = useCallback(
    (next: string) => {
      clearHoverTimers()
      if (next !== '') {
        openedByHover.current = false
        openedAt.current = Date.now()
      } else {
        openedByHover.current = false
      }
      setOpenId(next)
    },
    [clearHoverTimers]
  )

  return (
    <header className='relative z-40 flex h-14 shrink-0 items-center gap-4 border-b bg-background px-4'>
      <Link to='/' className='flex shrink-0 items-center gap-2'>
        <img
          src={logo}
          alt={displayName}
          className='h-7 w-7 rounded-md object-contain'
        />
        <span className='hidden text-sm font-semibold md:inline'>
          {displayName}
        </span>
      </Link>

      <NavigationMenu
        viewport={false}
        activationMode='manual'
        value={openId}
        onValueChange={handleValueChange}
        className='max-w-full justify-start'
      >
        <NavigationMenuList className='justify-start'>
          {navGroups.map((group) => {
            const links = visibleLinks(group.items)
            if (links.length === 0) return null
            const groupActive = links.some((link) => isActive(pathname, link.url))
            const open = openId === group.id

            return (
              <NavigationMenuItem
                key={group.id}
                value={group.id}
                className='relative'
                onPointerEnter={(event) => {
                  if (event.pointerType !== 'mouse') return
                  window.clearTimeout(hoverCloseTimer.current)
                  window.clearTimeout(hoverOpenTimer.current)
                  if (open) return
                  hoverOpenTimer.current = window.setTimeout(() => {
                    openedByHover.current = true
                    openedAt.current = Date.now()
                    setOpenId(group.id)
                  }, HOVER_OPEN_DELAY_MS)
                }}
                onPointerLeave={(event) => {
                  if (event.pointerType !== 'mouse') return
                  window.clearTimeout(hoverOpenTimer.current)
                  window.clearTimeout(hoverCloseTimer.current)
                  // Only hover-opened menus close on leave: a click/tap-opened
                  // menu stays until an explicit close, so the stray leave of a
                  // touch panel cannot dismiss it.
                  if (!openedByHover.current) return
                  hoverCloseTimer.current = window.setTimeout(() => {
                    openedByHover.current = false
                    setOpenId((prev) => (prev === group.id ? '' : prev))
                  }, HOVER_CLOSE_DELAY_MS)
                }}
              >
                <NavigationMenuTrigger
                  className={cn(
                    'h-9 bg-transparent',
                    groupActive && 'bg-accent text-accent-foreground'
                  )}
                  onPointerDown={(event) => {
                    window.clearTimeout(hoverOpenTimer.current)
                    if (event.pointerType !== 'mouse') {
                      window.clearTimeout(hoverCloseTimer.current)
                    }
                  }}
                  onClick={(event) => {
                    const state = (event.currentTarget as HTMLElement).dataset.state
                    if (state !== 'open') return
                    if (openedByHover.current) {
                      // Clicking a hover-opened menu pins it open instead of
                      // closing it (and protects a touch panel whose press
                      // lasted long enough to trigger the hover-open).
                      window.clearTimeout(hoverCloseTimer.current)
                      openedByHover.current = false
                      event.preventDefault()
                      return
                    }
                    // Keyboard activation reports detail 0 and always toggles.
                    const fromPointer = event.detail > 0
                    if (fromPointer && Date.now() - openedAt.current < TAP_GRACE_MS) {
                      event.preventDefault()
                    }
                  }}
                >
                  {group.title}
                </NavigationMenuTrigger>
                {/* Anchored to its own trigger: each group's list opens right
                    below that group instead of at one shared panel position. */}
                <NavigationMenuContent className='top-full mt-1 w-64 rounded-md border bg-popover p-2 shadow-md md:w-64'>
                  <ul className='grid gap-1'>
                    {links.map((link) => {
                      const Icon = link.icon
                      const active = isActive(pathname, link.url)
                      return (
                        <li key={`${String(link.url)}-${link.title}`}>
                          <NavigationMenuLink asChild active={active}>
                            <Link
                              to={link.url}
                              className={cn(
                                'flex select-none items-center gap-2 rounded-md p-2 text-sm no-underline outline-none transition-colors hover:bg-accent hover:text-accent-foreground focus:bg-accent focus:text-accent-foreground',
                                active && 'bg-accent text-accent-foreground'
                              )}
                            >
                              {Icon ? <Icon className='h-4 w-4 shrink-0' /> : null}
                              <span className='truncate'>{link.title}</span>
                              {link.badge ? (
                                <span className='ml-auto shrink-0 rounded-full bg-primary px-1.5 py-0 text-[10px] font-bold uppercase leading-4 tracking-wide text-primary-foreground'>
                                  {link.badge}
                                </span>
                              ) : null}
                            </Link>
                          </NavigationMenuLink>
                        </li>
                      )
                    })}
                  </ul>
                </NavigationMenuContent>
              </NavigationMenuItem>
            )
          })}
        </NavigationMenuList>
      </NavigationMenu>

      <div className='flex-1' />
      {edition ? (
        <span className='hidden shrink-0 items-center gap-1 rounded-full border border-primary/30 bg-primary/10 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-primary xl:inline-flex'>
          {edition}
          {version ? (
            <span className='font-normal normal-case tracking-normal opacity-80'>
              v{version}
            </span>
          ) : null}
        </span>
      ) : null}
      <HeaderActions />
    </header>
  )
}
