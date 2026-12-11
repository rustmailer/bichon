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


import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/utils'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@/components/ui/tooltip'

interface Props {
  children: React.ReactNode
  className?: string
  contentClassName?: string
  /** What the tooltip/popover shows; defaults to the truncated children. */
  content?: React.ReactNode
}

export default function LongText({
  children,
  className = '',
  contentClassName = '',
  content,
}: Props) {
  const detail = content ?? children
  // Two refs because the overflow branch renders a desktop tooltip trigger and
  // a mobile popover trigger at the same time; only one of them has a layout
  // box (`display:none` on the other), so measurement must pick the visible
  // one instead of assuming the last mounted ref is the right element.
  const desktopRef = useRef<HTMLDivElement>(null)
  const mobileRef = useRef<HTMLDivElement>(null)
  const [isOverflown, setIsOverflown] = useState(false)

  const measure = useCallback(() => {
    const visible = [desktopRef.current, mobileRef.current].find(
      (element) =>
        element !== null &&
        (element.offsetWidth > 0 || element.offsetHeight > 0)
    )
    setIsOverflown(checkOverflow(visible ?? null))
  }, [])

  // Content can arrive after mount (search results) and the column can be
  // narrowed later (window resize, column picker). Both change the answer.
  useLayoutEffect(() => {
    measure()
  }, [measure, children])

  useEffect(() => {
    measure()
    if (typeof ResizeObserver === 'undefined') {
      window.addEventListener('resize', measure)
      return () => window.removeEventListener('resize', measure)
    }
    const observer = new ResizeObserver(measure)
    for (const element of [desktopRef.current, mobileRef.current]) {
      if (element) observer.observe(element)
    }
    return () => observer.disconnect()
    // Re-attach when the branch changes: the visible trigger is a different
    // element before and after `isOverflown` flips.
  }, [measure, isOverflown])

  if (!isOverflown)
    return (
      <div ref={desktopRef} className={cn('truncate', className)}>
        {children}
      </div>
    )

  return (
    <>
      <div className='hidden min-w-0 w-full sm:block'>
        <TooltipProvider delayDuration={0}>
          <Tooltip>
            <TooltipTrigger asChild>
              <div ref={desktopRef} className={cn('truncate', className)}>
                {children}
              </div>
            </TooltipTrigger>
            <TooltipContent>
              <p className={contentClassName}>{detail}</p>
            </TooltipContent>
          </Tooltip>
        </TooltipProvider>
      </div>
      <div className='min-w-0 w-full sm:hidden'>
        <Popover>
          <PopoverTrigger asChild>
            <div ref={mobileRef} className={cn('truncate', className)}>
              {children}
            </div>
          </PopoverTrigger>
          <PopoverContent className={cn('w-fit', contentClassName)}>
            <p>{detail}</p>
          </PopoverContent>
        </Popover>
      </div>
    </>
  )
}

const checkOverflow = (textContainer: HTMLDivElement | null) => {
  if (textContainer) {
    return (
      textContainer.offsetHeight < textContainer.scrollHeight ||
      textContainer.offsetWidth < textContainer.scrollWidth
    )
  }
  return false
}
