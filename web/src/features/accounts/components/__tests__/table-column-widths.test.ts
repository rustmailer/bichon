import { describe, expect, it } from 'vitest'
import { distribute_column_widths } from '../table-column-widths'

const sum = (values: number[]) => values.reduce((total, value) => total + value, 0)

describe('distribute_column_widths', () => {
  it('uses weighted shares when every header fits', () => {
    const { widths, totalWidth } = distribute_column_widths([1, 2, 1], [0, 0, 0], 400)
    expect(widths.map(Math.round)).toEqual([100, 200, 100])
    expect(totalWidth).toBe(400)
  })

  it('ignores a header floor that is below the weighted share', () => {
    const { widths, totalWidth } = distribute_column_widths([1, 2, 1], [0, 0, 70], 400)
    expect(widths.map(Math.round)).toEqual([100, 200, 100])
    expect(totalWidth).toBe(400)
  })

  it('lifts a narrow header and takes the excess from columns with room', () => {
    // Shares are 100/200/100, but the third header needs 150px. The extra 50px
    // comes back from the first two columns in proportion to their slack
    // (100 and 200), so the table still fits the 400px container.
    const { widths, totalWidth } = distribute_column_widths([1, 2, 1], [0, 0, 150], 400)
    expect(widths[2]).toBe(150)
    expect(widths[0]).toBeCloseTo(100 - (100 / 300) * 50, 5)
    expect(widths[1]).toBeCloseTo(200 - (200 / 300) * 50, 5)
    expect(sum(widths)).toBeCloseTo(400, 5)
    expect(totalWidth).toBe(400)
  })

  it('never squeezes a column below its floor', () => {
    // Two columns are lifted (120 and 100) against a 180px container. The
    // remaining column has 63.3px of slack, not enough to absorb the 103.3px
    // overflow, so the table grows to the sum of the floors and scrolls.
    const { widths, totalWidth } = distribute_column_widths(
      [1, 1, 1],
      [120, 100, 50],
      180,
    )
    expect(widths).toEqual([120, 100, 50])
    expect(totalWidth).toBe(270)
    widths.forEach((width, index) => {
      expect(width).toBeGreaterThanOrEqual([120, 100, 50][index])
    })
  })

  it('keeps floors intact when the container is wider than the sum of floors', () => {
    // 400px container, floors total 150px: the lifted column keeps its floor
    // and the remaining space is still distributed by weight.
    const { widths, totalWidth } = distribute_column_widths(
      [0.7, 2.0, 0.55],
      [80, 0, 70],
      400,
    )
    expect(widths[0]).toBeGreaterThanOrEqual(80)
    expect(widths[2]).toBeGreaterThanOrEqual(70)
    expect(sum(widths)).toBeCloseTo(400, 5)
    expect(totalWidth).toBe(400)
  })
})
