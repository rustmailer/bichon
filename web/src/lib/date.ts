/**
 * Local-date helpers for document date fields. Document dates are stored and
 * compared as `YYYY-MM-DD` strings; never round-trip them through `toISOString`
 * (which shifts by the local timezone).
 */
export function formatYmd(date: Date): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

export function parseYmd(value?: string | null): Date | undefined {
  if (!value) return undefined
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value.trim())
  if (!match) return undefined
  const y = Number(match[1])
  const m = Number(match[2])
  const d = Number(match[3])
  if (!y || !m || !d) return undefined
  return new Date(y, m - 1, d)
}
