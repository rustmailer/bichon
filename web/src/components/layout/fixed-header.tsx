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


import { ThemeSwitch } from "../theme-switch";
import { ProfileDropdown } from "../profile-dropdown";
import { Header } from "./header";
import { NotificationPopover } from "./notification";
import { GithubLinkButton } from "./github";
import { DocsLinkButton } from "./docs";
import { LanguageSwitch } from "../language-switch";
import { useEdition } from '@/hooks/use-edition';
import { DesktopLicenseStatus } from '@/components/desktop-license-status';
import { useIsTopNav } from '@/context/nav-layout-context';
import { TooltipProvider } from '@/components/ui/tooltip';

/** The utility cluster shared by the fixed page header and the top bar. */
export const HeaderActions = () => {
    const { isDesktop } = useEdition();
    return (
        <TooltipProvider delayDuration={300}>
            <div className='ml-auto flex items-center space-x-4'>
                {isDesktop && <DesktopLicenseStatus />}
                <NotificationPopover />
                {!isDesktop && <GithubLinkButton />}
                <DocsLinkButton />
                <LanguageSwitch />
                <ThemeSwitch />
                {!isDesktop && <ProfileDropdown />}
            </div>
        </TooltipProvider>
    );
};

export const FixedHeader = () => {
    // With a top navigation bar these actions live in that bar instead, and
    // a fixed page header would only cover the bar's dropdowns.
    const topNav = useIsTopNav();
    if (topNav) return null;
    return (
        <Header fixed>
            <HeaderActions />
        </Header>
    );
};