import { describe, expect, it } from 'vitest'
import { getPermissions } from '@/api/users/api'
import { getPermissionCategories } from '../permission-categories'

const t = (key: string) => key

const labelSet = (isEnterprise: boolean) =>
  new Set(getPermissions(t, { isEnterprise }).map((p) => p.value))

const keysOf = (roleType: 'Global' | 'Account', isEnterprise: boolean) =>
  getPermissionCategories(roleType, isEnterprise).flatMap((c) => c.keys)

describe('permission categories', () => {
  it('labels every key it groups, so the dialogs cannot silently drop one', () => {
    const labels = labelSet(true)
    const unlabeled = [...keysOf('Global', true), ...keysOf('Account', true)].filter(
      (key) => !labels.has(key),
    )
    expect(unlabeled).toEqual([])
  })

  it('offers backup:manage in the global editor (#465)', () => {
    expect(keysOf('Global', false)).toContain('backup:manage')
    expect(labelSet(false).has('backup:manage')).toBe(true)
  })

  it('keeps enterprise permissions out of a community build', () => {
    expect(keysOf('Global', false)).not.toContain('legal:hold')
    expect(keysOf('Global', true)).toContain('legal:hold')
  })

  it('lists each permission exactly once', () => {
    const keys = keysOf('Global', true)
    expect(new Set(keys).size).toBe(keys.length)
  })
})
