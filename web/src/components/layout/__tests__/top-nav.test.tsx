import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { act, fireEvent, render, screen } from '@testing-library/react'
import { TopNav } from '../top-nav'

vi.mock('@/hooks/use-branding', () => ({
  useBranding: () => ({ companyName: null }),
}))
vi.mock('@/hooks/use-brand-logo', () => ({
  useBrandLogo: () => '/logo.png',
}))
vi.mock('@/hooks/use-edition', () => ({
  editionBrandName: () => 'Bichon',
  useEdition: () => ({ edition: 'community', version: '2.5.0' }),
}))
vi.mock('../fixed-header', () => ({
  HeaderActions: () => null,
}))
vi.mock('../data/sidebar-data', () => ({
  useSidebarData: () => ({
    navGroups: [
      {
        id: 'accounts',
        title: 'Accounts',
        items: [
          { title: 'Accounts', url: '/accounts' },
          { title: 'Search', url: '/search' },
        ],
      },
      {
        id: 'settings',
        title: 'Settings',
        items: [{ title: 'Appearance', url: '/settings/appearance' }],
      },
    ],
  }),
}))
vi.mock('@tanstack/react-router', () => ({
  Link: ({
    children,
    to,
    ...rest
  }: {
    children: React.ReactNode
    to: string
  } & React.AnchorHTMLAttributes<HTMLAnchorElement>) => (
    <a href={to} {...rest}>
      {children}
    </a>
  ),
  useLocation: () => ({ pathname: '/' }),
}))

function triggerFor(name: string): HTMLElement {
  return screen.getByRole('button', { name })
}

function itemFor(name: string): HTMLElement {
  return triggerFor(name).closest('li') as HTMLElement
}

function click(el: HTMLElement) {
  fireEvent.click(el, { detail: 1 })
}

describe('TopNav opening and closing', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('toggles a group on click and ignores a duplicate click from the same tap', () => {
    render(<TopNav />)
    const trigger = triggerFor('Accounts')
    expect(trigger).toHaveAttribute('data-state', 'closed')

    click(trigger)
    expect(trigger).toHaveAttribute('data-state', 'open')
    expect(screen.getByText('Search')).toBeInTheDocument()

    // A touch panel can deliver a second click for the same tap (#424).
    click(trigger)
    expect(trigger).toHaveAttribute('data-state', 'open')

    act(() => {
      vi.advanceTimersByTime(600)
    })
    click(trigger)
    expect(trigger).toHaveAttribute('data-state', 'closed')
  })

  it('opens on mouse hover and closes when the mouse leaves', () => {
    render(<TopNav />)
    const item = itemFor('Accounts')
    const trigger = triggerFor('Accounts')

    fireEvent.pointerOver(item, { pointerType: 'mouse' })
    act(() => {
      vi.advanceTimersByTime(150)
    })
    expect(trigger).toHaveAttribute('data-state', 'open')

    fireEvent.pointerOut(item, { relatedTarget: document.body, pointerType: 'mouse' })
    act(() => {
      vi.advanceTimersByTime(200)
    })
    expect(trigger).toHaveAttribute('data-state', 'closed')
  })

  it('keeps a click/tap-opened menu open when a touch panel reports a pointer leave', () => {
    render(<TopNav />)
    const item = itemFor('Accounts')
    const trigger = triggerFor('Accounts')

    // Touch never opens on enter.
    fireEvent.pointerOver(item, { pointerType: 'touch' })
    act(() => {
      vi.advanceTimersByTime(300)
    })
    expect(trigger).toHaveAttribute('data-state', 'closed')

    click(trigger)
    expect(trigger).toHaveAttribute('data-state', 'open')

    // A panel that emulates a mouse sends a stray leave right after the tap.
    fireEvent.pointerOut(item, { relatedTarget: document.body, pointerType: 'mouse' })
    act(() => {
      vi.advanceTimersByTime(300)
    })
    expect(trigger).toHaveAttribute('data-state', 'open')
  })

  it('keeps a hover-opened menu open when the press is a long tap', () => {
    render(<TopNav />)
    const item = itemFor('Accounts')
    const trigger = triggerFor('Accounts')

    fireEvent.pointerOver(item, { pointerType: 'mouse' })
    act(() => {
      vi.advanceTimersByTime(150)
    })
    expect(trigger).toHaveAttribute('data-state', 'open')

    // Finger lifts: the emulated mouse leaves and then clicks.
    fireEvent.pointerOut(item, { relatedTarget: document.body, pointerType: 'mouse' })
    click(trigger)
    act(() => {
      vi.advanceTimersByTime(600)
    })
    expect(trigger).toHaveAttribute('data-state', 'open')
  })
})
