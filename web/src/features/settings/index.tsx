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
  groupNavItems,
  resolveActiveHref,
  type SettingsNavItem,
} from './components/nav-model'
import { SettingsMobileNav, SettingsRail } from './components/settings-nav'
import { BadgeCheck, Bot, Brush, Building2, FileCode2, FileText, Fingerprint, Inbox, KeyRound, Layers, LockKeyhole, Palette, Radar, RefreshCw, SettingsIcon, ShieldCheck, UserCog, Users, Waypoints } from 'lucide-react'
import { FixedHeader } from '@/components/layout/fixed-header'
import { useCurrentUser } from '@/hooks/use-current-user'
import { useEdition } from '@/hooks/use-edition'
import { useTranslation } from 'react-i18next'
import { ScrollArea } from '@/components/ui/scroll-area'
import { cn } from '@/lib/utils'
import { useIsTopNav } from '@/context/nav-layout-context'

const iconSize = 16

export default function Settings() {
  const { t } = useTranslation()
  const { canGlobal } = useCurrentUser()
  const { isPro, isEnterprise, isDesktop, canManageLicense, serverEdition } =
    useEdition()
  const { pathname } = useLocation()
  const topNav = useIsTopNav()

  // Grouped so the growing list stays scannable. Every entry lands in
  // exactly one group; the order inside a group is the order shown.
  const groups = {
    account: t('settings.sidebarGroups.account', 'Account'),
    authentication: t('settings.sidebarGroups.authentication', 'Authentication'),
    integrations: t('settings.sidebarGroups.integrations', 'Integrations'),
    administration: t('settings.sidebarGroups.administration', 'Administration'),
    developer: t('settings.sidebarGroups.developer', 'Developer'),
  }

  const sidebarNavItems: SettingsNavItem[] = [
    {
      title: t('settings.sidebar.profile'),
      href: '/settings/profile',
      icon: <UserCog size={iconSize} />,
      group: groups.account,
      visible: !isDesktop,
    },
    {
      title: t('settings.sidebar.access'),
      href: '/settings/access',
      icon: <ShieldCheck size={iconSize} />,
      group: groups.account,
      wide: true,
      visible: !isDesktop,
    },
    {
      // Per-user security setting: every user manages their own authenticator.
      title: t('settings.sidebar.mfa', 'Two-factor Auth'),
      href: '/settings/mfa',
      icon: <LockKeyhole size={iconSize} />,
      group: groups.account,
      visible: !isDesktop,
    },
    {
      title: t('settings.appearance.title'),
      href: '/settings/appearance',
      icon: <Palette size={iconSize} />,
      group: groups.account,
    },
    {
      title: t('settings.sidebar.apiTokens'),
      href: '/settings/api-tokens',
      icon: <KeyRound size={iconSize} />,
      group: groups.account,
      visible: !isDesktop,
    },
    {
      title: t('settings.sidebar.sso', 'Single Sign-On'),
      href: '/settings/sso',
      icon: <Fingerprint size={iconSize} />,
      group: groups.authentication,
      visible: isPro && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('settings.sidebar.ldap', 'LDAP'),
      href: '/settings/ldap',
      icon: <Building2 size={iconSize} />,
      group: groups.authentication,
      visible: isPro && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('settings.sidebar.mcp', 'AI access (MCP)'),
      href: '/settings/mcp',
      icon: <Bot size={iconSize} />,
      group: groups.integrations,
      wide: true,
      badge: isDesktop ? 'Pro' : undefined,
      visible: (isPro || isDesktop) && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('settings.sidebar.siem', 'SIEM'),
      href: '/settings/siem',
      icon: <Radar size={iconSize} />,
      group: groups.integrations,
      wide: true,
      visible: isEnterprise && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      // The mirror of SIEM: SIEM forwards audit events out, journaling takes
      // the tenant's mail in. Both are admin-configured server integrations,
      // and both need system:root — which is why this lives here and not in
      // the compliance console, where a read-only compliance officer would
      // see an entry they cannot open.
      title: t('settings.sidebar.journal', 'SMTP journaling'),
      href: '/settings/journal',
      icon: <Inbox size={iconSize} />,
      group: groups.integrations,
      visible: isEnterprise && canGlobal('system:root'),
    },
    {
      title: t('settings.sidebar.proxy'),
      icon: <Waypoints size={iconSize} />,
      href: '/settings/proxy',
      group: groups.integrations,
      wide: true,
    },
    {
      title: t('settings.sidebar.branding', 'Branding'),
      href: '/settings/branding',
      icon: <Brush size={iconSize} />,
      group: groups.administration,
      visible: isPro && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('settings.sidebar.approvals', 'Dual control'),
      href: '/settings/approvals',
      icon: <Users size={iconSize} />,
      group: groups.administration,
      wide: true,
      visible: isEnterprise && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('settings.sidebar.configurations'),
      icon: <SettingsIcon size={iconSize} />,
      href: '/settings/configurations',
      group: groups.administration,
      wide: true,
      visible: !isDesktop && canGlobal('system:root'),
    },
    {
      title: t('settings.sidebar.documents', 'Documents'),
      href: '/settings/documents',
      icon: <FileText size={iconSize} />,
      group: groups.administration,
      visible: (isPro || isDesktop) && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      // Pro-only: Community always checks for updates and has no switch.
      title: t('settings.sidebar.updates', 'Update checks'),
      href: '/settings/updates',
      icon: <RefreshCw size={iconSize} />,
      group: groups.administration,
      visible: isPro && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      // Stays visible on a Pro/Enterprise server even after the trial expires
      // (when `isPro` is false), so an admin can see the status and install a
      // license instead of silently losing the page.
      title: t('navigation.license'),
      href: '/settings/license',
      icon: <BadgeCheck size={iconSize} />,
      group: groups.administration,
      visible: canManageLicense && (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      // Community servers only: a factual, admin-only overview of the
      // commercial editions. Hidden on Pro/Enterprise binaries (their admins
      // already have the License page) and in the single-user Desktop build.
      title: t('navigation.editions', 'Editions'),
      href: '/settings/editions',
      icon: <Layers size={iconSize} />,
      group: groups.administration,
      wide: true,
      visible:
        !isDesktop &&
        serverEdition === 'community' &&
        (canGlobal('system:root') || canGlobal('user:manage')),
    },
    {
      title: t('navigation.apiDocs'),
      href: '/settings/api-docs',
      icon: <FileCode2 size={iconSize} />,
      group: groups.developer,
      wide: true,
      visible: !isDesktop,
    },
  ].filter((item) => item.visible !== false)

  const navGroups = groupNavItems(sidebarNavItems)
  const activeHref = resolveActiveHref(pathname)
  const activeItem =
    sidebarNavItems.find((item) => item.href === activeHref) ??
    sidebarNavItems[0]

  return (
    <>
      <FixedHeader />
      {/* A fixed-height workspace: the index and the page title stay put and
          only the panel scrolls. Without `fixed`, `overflow-hidden` below had
          nothing to constrain and the whole page scrolled. */}
      {/* The route scroll area wraps its children in a display:table div, so
          `flex-grow` alone never gives this page a height to clip against.
          Pin the settings screen to the viewport instead: the fixed page
          header takes 4rem, the top bar 3.5rem, and Main carries the rest.
          Without this the panel scrolls the whole document. */}
      <Main
        fixed
        style={{ height: topNav ? 'calc(100svh - 3.5rem)' : 'calc(100svh - 4rem)' }}
      >
        <div className='mx-auto flex min-h-0 w-full max-w-6xl flex-1 flex-col overflow-hidden'>
          <div className='flex min-h-0 flex-1 overflow-hidden rounded-lg border border-border/70'>
            <SettingsRail groups={navGroups} activeHref={activeHref} />

            <div className='flex min-w-0 flex-1 flex-col'>
              <div className='hidden h-14 shrink-0 items-center border-b border-border/70 xl:flex'>
                <div
                  className={cn(
                    'mx-auto flex h-full w-full items-center px-6 sm:px-8',
                    activeItem?.wide ? 'max-w-5xl' : 'max-w-3xl'
                  )}
                >
                  <h1 className='truncate text-lg font-semibold'>
                    {activeItem?.title}
                  </h1>
                </div>
              </div>
              <SettingsMobileNav groups={navGroups} activeHref={activeHref} />

              <ScrollArea
                className='min-h-0 flex-1'
                viewportClassName='[&>div]:!block'
              >
                <div
                  className={cn(
                    'mx-auto w-full px-6 py-6 sm:px-8 sm:py-8',
                    activeItem?.wide ? 'max-w-5xl' : 'max-w-3xl'
                  )}
                >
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
