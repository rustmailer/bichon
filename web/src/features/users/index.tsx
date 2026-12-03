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


import { Outlet, useLocation } from '@tanstack/react-router'
import { Main } from '@/components/layout/main'
import {
  UsersMobileNav,
  UsersRail,
  type UsersNavItem,
} from './components/sidebar-nav'
import { Users, ShieldCheck, Key } from "lucide-react";

import { FixedHeader } from '@/components/layout/fixed-header'
import { useTranslation } from 'react-i18next'
import { ScrollArea } from '@/components/ui/scroll-area'
import { useIsTopNav } from '@/context/nav-layout-context'

export default function UsersAndTokens() {
  const { t } = useTranslation()
  const { pathname } = useLocation()
  const topNav = useIsTopNav()

  const sidebarNavItems: UsersNavItem[] = [
    {
      title: t('users.nav.users'),
      icon: <Users size={16} />,
      href: '/users',
    },
    {
      title: t('users.nav.roles'),
      icon: <ShieldCheck size={16} />,
      href: '/users/roles',
    },
    {
      title: t('users.nav.api_tokens'),
      icon: <Key size={16} />,
      href: '/users/api-tokens',
    },
  ]

  const activeItem =
    sidebarNavItems.find((item) => item.href === pathname) ??
    sidebarNavItems.find(
      (item) => item.href !== '/users' && pathname.startsWith(`${item.href}/`)
    ) ??
    sidebarNavItems[0]

  return (
    <>
      <FixedHeader />
      {/* The route scroll area wraps its children in a display:table div, so
          `flex-grow` alone never gives this page a height to clip against.
          Pin the screen to the viewport and scroll the panel below the title. */}
      <Main
        fixed
        style={{ height: topNav ? 'calc(100svh - 3.5rem)' : 'calc(100svh - 4rem)' }}
      >
        <div className='mx-auto flex min-h-0 w-full max-w-6xl flex-1 flex-col overflow-hidden'>
          <div className='flex min-h-0 flex-1 overflow-hidden rounded-xl border border-border/70'>
            <UsersRail items={sidebarNavItems} activeHref={activeItem.href} />

            <div className='flex min-w-0 flex-1 flex-col'>
              <div className='hidden h-14 shrink-0 items-center border-b border-border/70 xl:flex'>
                <div className='mx-auto flex h-full w-full max-w-5xl items-center px-6 sm:px-8'>
                  <h1 className='truncate text-lg font-semibold'>
                    {activeItem.title}
                  </h1>
                </div>
              </div>
              <UsersMobileNav
                items={sidebarNavItems}
                activeHref={activeItem.href}
              />

              <ScrollArea
                className='min-h-0 flex-1'
                viewportClassName='[&>div]:!block'
              >
                <div className='mx-auto w-full max-w-5xl px-6 py-6 sm:px-8 sm:py-8'>
                  <Outlet />
                </div>
              </ScrollArea>
            </div>
          </div>
        </div>
      </Main>
    </>
  )
}
