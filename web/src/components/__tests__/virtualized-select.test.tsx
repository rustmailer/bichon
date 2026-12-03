import type { ReactElement } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { fireEvent, render, screen, waitFor } from '@/test/test-utils'
import { VirtualizedSelect } from '../virtualized-select'

// jsdom reports zero heights, so the real virtualizer would render no rows.
// The component only needs an index -> row mapping; sizes are irrelevant here.
vi.mock('@tanstack/react-virtual', () => ({
  useVirtualizer: ({ count }: { count: number }) => ({
    getVirtualItems: () =>
      Array.from({ length: count }, (_, index) => ({
        index,
        start: index * 48,
        size: 48,
        key: index,
      })),
    getTotalSize: () => count * 48,
    scrollToIndex: vi.fn(),
  }),
}))

const options = [
  { value: 'a', label: 'Alpha', description: 'alpha@example.com' },
  { value: 'b', label: 'Beta', description: 'beta@example.com' },
  { value: 'c', label: 'Gamma', description: 'gamma@example.com' },
]

const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[cmdk-item]'))
const row = (label: string) => rows().find((el) => el.textContent?.includes(label))!
const labelOf = (el: HTMLElement) =>
  options.find((option) => el.textContent?.startsWith(option.label))?.label
const highlighted = () =>
  rows()
    // Token match: the base class carries `data-[selected=true]:bg-accent`,
    // which a substring check would count as a highlight.
    .filter((el) => el.className.split(/\s+/).includes('bg-accent'))
    .map(labelOf)

async function open(ui: ReactElement) {
  const utils = render(ui)
  fireEvent.click(screen.getByRole('combobox'))
  await waitFor(() => expect(rows().length).toBeGreaterThan(0))
  return utils
}

const single = (props: Record<string, unknown> = {}) => (
  <VirtualizedSelect
    options={options}
    isLoading={false}
    value='a'
    onSelectOption={vi.fn()}
    {...props}
  />
)

describe('VirtualizedSelect', () => {
  it('opens with no row highlighted and marks the current value with a check', async () => {
    await open(single())

    // cmdk must not auto-select the first row: that looked like a hover that
    // followed the pointer nowhere.
    expect(highlighted()).toEqual([])
    expect(document.querySelector('[cmdk-item][aria-selected="true"]')).toBeNull()

    // The current value is distinguished by the check instead of a background.
    expect(row('Alpha').querySelector('svg.lucide-check')).not.toBeNull()
    expect(row('Beta').querySelector('svg.lucide-check')).toBeNull()
  })

  it('highlights only the row under the pointer', async () => {
    await open(single())

    fireEvent.mouseOver(row('Beta'))
    expect(highlighted()).toEqual(['Beta'])

    fireEvent.mouseOut(row('Beta'))
    expect(highlighted()).toEqual([])
  })

  it('selects on click, reports the value and closes', async () => {
    const onSelectOption = vi.fn()
    await open(single({ onSelectOption }))

    fireEvent.click(row('Beta'))

    expect(onSelectOption).toHaveBeenCalledWith(['b'])
    await waitFor(() => expect(screen.getByRole('combobox')).toHaveTextContent('Beta'))
    expect(rows()).toHaveLength(0)
  })

  it('moves the highlight with the keyboard and selects with Enter', async () => {
    const onSelectOption = vi.fn()
    await open(single({ onSelectOption }))
    const input = document.querySelector<HTMLInputElement>('[cmdk-input]')!

    fireEvent.keyDown(input, { key: 'ArrowDown' })
    expect(highlighted()).toEqual(['Alpha'])

    fireEvent.keyDown(input, { key: 'ArrowDown' })
    expect(highlighted()).toEqual(['Beta'])

    fireEvent.keyDown(input, { key: 'Enter' })
    expect(onSelectOption).toHaveBeenCalledWith(['b'])
    await waitFor(() => expect(rows()).toHaveLength(0))
  })

  it('filters the rows while typing', async () => {
    const onSelectOption = vi.fn()
    await open(single({ onSelectOption }))
    const input = document.querySelector<HTMLInputElement>('[cmdk-input]')!

    fireEvent.change(input, { target: { value: 'gam' } })

    await waitFor(() => expect(rows()).toHaveLength(1))
    expect(row('Gamma')).toBeTruthy()

    fireEvent.click(row('Gamma'))
    expect(onSelectOption).toHaveBeenCalledWith(['c'])
  })

  it('toggles multiple selections without closing', async () => {
    const onSelectOption = vi.fn()
    await open(
      single({
        multiple: true,
        value: undefined,
        defaultValue: ['a'],
        onSelectOption,
      }),
    )

    fireEvent.click(row('Beta'))
    expect(onSelectOption).toHaveBeenLastCalledWith(['a', 'b'])
    expect(rows().length).toBeGreaterThan(0)

    fireEvent.click(row('Beta'))
    expect(onSelectOption).toHaveBeenLastCalledWith(['a'])
    expect(rows().length).toBeGreaterThan(0)
  })
})
