import { afterEach, describe, expect, it, vi } from 'vitest'

async function loadResolveApiUrl(base?: string) {
  vi.resetModules()
  const win = window as unknown as { __BICHON_BASE__?: string }
  delete win.__BICHON_BASE__
  if (base !== undefined) win.__BICHON_BASE__ = base
  const { resolveApiUrl } = await import('../api')
  return resolveApiUrl
}

describe('resolveApiUrl', () => {
  afterEach(() => {
    delete (window as unknown as { __BICHON_BASE__?: string }).__BICHON_BASE__
  })

  it('keeps paths rooted when deployed at /', async () => {
    const resolve = await loadResolveApiUrl('/')
    expect(resolve('/api/v1/branding/logo')).toBe('/api/v1/branding/logo')
  })

  it('prefixes a sub-path deployment', async () => {
    const resolve = await loadResolveApiUrl('/bichon')
    expect(resolve('/api/auth/oidc/login')).toBe('/bichon/api/auth/oidc/login')
    expect(resolve('/assets/favicon.svg')).toBe('/bichon/assets/favicon.svg')
  })

  it('tolerates a trailing slash on the configured base', async () => {
    const resolve = await loadResolveApiUrl('/bichon/')
    expect(resolve('/oauth2/callback')).toBe('/bichon/oauth2/callback')
  })

  it('keeps paths rooted in dev when no base is injected', async () => {
    const resolve = await loadResolveApiUrl(undefined)
    expect(resolve('/api/v1/branding')).toBe('/api/v1/branding')
  })
})
