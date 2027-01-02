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

import type { ReactNode } from 'react'
import { createFileRoute, Navigate, Outlet } from '@tanstack/react-router'
import { Loader2 } from 'lucide-react'
import { cn } from '@/lib/utils'
import { SearchProvider } from '@/context/search-context'
import {
  NavLayoutProvider,
  useIsTopNav,
} from '@/context/nav-layout-context'
import { SidebarProvider } from '@/components/ui/sidebar'
import { ScrollArea } from '@/components/ui/scroll-area'
import { AppSidebar } from '@/components/layout/app-sidebar'
import { TopNav } from '@/components/layout/top-nav'
import { useCurrentUser } from '@/hooks/use-current-user'
import { FavoriteAccountProvider } from '@/context/favorite-account-context'
import { getToken } from '@/stores/authStore'

// Radix wraps a viewport's children in a `display: table` div so horizontal
// scroll areas can size to their content. On the page shell that is wrong: a
// page whose table is wider than the window (the search results) would grow
// the wrapper to its intrinsic width, and the vertical-only viewport would clip
// the right-hand columns instead of letting the table scroll inside itself.
// Force the wrapper back to a block exactly as wide as the viewport; nested
// scroll areas keep their own table wrapper and scroll independently.
const SHELL_VIEWPORT_CLASS =
  'flex h-full w-full flex-col [&>div]:!block [&>div]:!w-full [&>div]:!min-w-0'

export const Route = createFileRoute('/_authenticated')({
  component: RouteComponent,
})

function RouteComponent() {
  return (
    <AuthGate>
      <NavLayoutProvider>
        <FavoriteAccountProvider>
          <SearchProvider>
            <AuthenticatedShell />
          </SearchProvider>
        </FavoriteAccountProvider>
      </NavLayoutProvider>
    </AuthGate>
  )
}

/**
 * Do not mount the shell (and the pages inside it) until the stored token is
 * known to be valid. Those components fetch on mount — dashboard stats,
 * notifications, the account list — so with an expired or rotated token left
 * in localStorage they all fired at once and each came back 401 before the
 * first response could redirect to sign-in. Now `/current-user` is the only
 * request made up front; a 401 clears the session and lands on the sign-in
 * page, and a missing token redirects without a request at all.
 */
function AuthGate({ children }: { children: ReactNode }) {
  const token = getToken()
  const { user, isPending, isError } = useCurrentUser()

  if (!token) return <Navigate to='/sign-in' replace />
  if (isError || (!isPending && !user)) {
    return <Navigate to='/sign-in' replace />
  }
  if (isPending || !user) {
    return (
      <div className='flex h-svh items-center justify-center'>
        <Loader2
          className='h-6 w-6 animate-spin text-muted-foreground'
          aria-hidden
        />
      </div>
    )
  }
  return <>{children}</>
}

function AuthenticatedShell() {
  // Remember the collapsed/expanded state per profile, not per browser: this
  // is the one piece of the shell a user changes and expects to follow them
  // between the admin and a personal account. (`nav_layout` lives on the
  // profile; this toggle is too frequent for a server round-trip.)
  const { user } = useCurrentUser()
  const sidebarStorageKey = user
    ? `sidebar_state:${user.id}`
    : 'sidebar_state'
  // An unset key keeps the existing behaviour (collapsed). First visit on a
  // per-user key inherits the legacy shared value.
  const defaultOpen =
    (localStorage.getItem(sidebarStorageKey) ??
      localStorage.getItem('sidebar_state')) === 'true';
  const topNav = useIsTopNav()

  // Top navigation: a horizontal bar above the content, no sidebar rail. The
  // provider stays mounted because it also hosts the tooltip context the
  // pages rely on; `flex-col` turns its row wrapper into a column.
  if (topNav) {
    return (
      <SidebarProvider className='flex h-svh flex-col overflow-hidden'>
        <TopNav />
        <div id='content' className='flex min-h-0 w-full flex-1 flex-col'>
          <ScrollArea
            className='min-h-0 flex-1'
            viewportClassName={SHELL_VIEWPORT_CLASS}
          >
            <Outlet />
          </ScrollArea>
        </div>
      </SidebarProvider>
    )
  }

  return (
    <SidebarProvider defaultOpen={defaultOpen} storageKey={sidebarStorageKey}>
      {/* <SkipToMain /> */}
      <AppSidebar />
      <div
        id='content'
        className={cn(
          'max-w-full w-full ml-auto',
          // The fixed page header starts at the content edge, not at the
          // viewport edge. Its parent inside the scroll viewport has an auto
          // width, so `w-[inherit]` collapsed to the content width and the
          // header actions ended up on the left. Anchor the header with this
          // offset instead (0 on mobile, where the sidebar is an overlay).
          '[--bichon-content-left:0px]',
          'md:peer-data-[state=collapsed]:[--bichon-content-left:calc(var(--sidebar-width-icon)_+_1rem)]',
          'md:peer-data-[state=expanded]:[--bichon-content-left:var(--sidebar-width)]',
          'peer-data-[state=collapsed]:w-[calc(100%-var(--sidebar-width-icon)-1rem)]',
          'peer-data-[state=expanded]:w-[calc(100%-var(--sidebar-width))]',
          'transition-[width] ease-linear duration-200',
          // Keep the height fixed while a Radix overlay locks body scroll.
          // The old `group-data-[scroll-locked=1]/body:h-full` resolved
          // against an auto-height parent, so the shell grew to the page's
          // content height the moment a Select/Dialog opened — the scroll
          // viewport lost its overflow and reset to the top.
          'h-svh flex flex-col'
        )}
      >
        <ScrollArea
          className='min-h-0 flex-1'
          viewportClassName={SHELL_VIEWPORT_CLASS}
        >
          <Outlet />
        </ScrollArea>
      </div>
    </SidebarProvider>
  )
}
