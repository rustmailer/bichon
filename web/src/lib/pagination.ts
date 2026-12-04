/**
 * Sentinel page size for the "All" option. Tables must map a persisted
 * `'all'` back to this value when they restore their initial page size.
 */
export const ALL_PAGE_SIZE = Number.MAX_SAFE_INTEGER

/**
 * Restore a page size from localStorage. The page-size selector persists
 * "All" as the literal string `'all'`, which `Number()` would turn into NaN
 * (and silently fall back to the default instead of restoring "All").
 */
export function loadPageSize(storageKey: string, fallback: number): number {
  const saved = localStorage.getItem(storageKey)
  return saved === 'all' ? ALL_PAGE_SIZE : Number(saved) || fallback
}
