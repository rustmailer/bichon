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

export interface ColumnWidths {
  widths: number[]
  totalWidth: number
}

/**
 * Pixel widths for the fixed-layout accounts table.
 *
 * Every column starts at its weighted share of `containerWidth`, but never
 * shrinks below `minWidths` — the width its header needs (measured from the
 * rendered header) so short labels such as "Aktiviert", "Anmeldung" or a
 * sortable "Aktualisiert am" are not ellipsized or clipped to a sliver (#432).
 *
 * When lifting a narrow column above its share makes the row wider than the
 * container, the excess is taken back from the columns that still have room
 * above their own minimum, in proportion to that room. Columns already at
 * their minimum are never squeezed again, so wide text columns (email, dates)
 * give up space before any header label does.
 *
 * Only when the sum of the minimums itself exceeds the container does the
 * table outgrow it: `totalWidth` is then the sum of the minimums and the
 * surrounding `overflow-x-auto` wrapper scrolls instead of clipping headers.
 */
export function distribute_column_widths(
  weights: number[],
  minWidths: number[],
  containerWidth: number,
): ColumnWidths {
  const safeWeights = weights.map((weight) =>
    Number.isFinite(weight) && weight > 0 ? weight : 1,
  )
  const totalWeight = safeWeights.reduce((sum, weight) => sum + weight, 0)
  if (containerWidth <= 0 || totalWeight <= 0) {
    return { widths: safeWeights.map(() => 0), totalWidth: 0 }
  }
  const floors = safeWeights.map((_, index) =>
    Math.max(0, Math.ceil(minWidths[index] ?? 0)),
  )
  const shares = safeWeights.map(
    (weight) => (weight / totalWeight) * containerWidth,
  )
  let widths = shares.map((share, index) => Math.max(share, floors[index]))
  const used = widths.reduce((sum, width) => sum + width, 0)
  if (used <= containerWidth) {
    return { widths, totalWidth: containerWidth }
  }
  // Take the overflow back from the columns that have room above their floor.
  const slack = widths.map((width, index) => width - floors[index])
  const totalSlack = slack.reduce((sum, room) => sum + room, 0)
  const excess = used - containerWidth
  if (totalSlack >= excess && totalSlack > 0) {
    const ratio = excess / totalSlack
    widths = widths.map((width, index) => width - slack[index] * ratio)
    return { widths, totalWidth: containerWidth }
  }
  // The floors alone exceed the container: stay at the floors and let the
  // wrapper scroll.
  const floorTotal = floors.reduce((sum, floor) => sum + floor, 0)
  return { widths: floors, totalWidth: floorTotal }
}
