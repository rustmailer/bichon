import { describe, expect, it } from 'vitest'
import { runtimeSettingsSchema } from '../schema'

const base = () => ({
  smtp_enabled: false,
  smtp_port: 2525,
  smtp_encryption: 'starttls',
  smtp_auth_required: true,
  webui_token_expiration_hours: 12,
  sync_concurrency: null as number | null,
  imap_timeout_seconds: 30,
  web_mbox_upload_limit_mb: 2048,
  web_pst_upload_limit_mb: 4096,
  sanitize_email_html: true,
  trusted_proxies: [] as string[],
  imap_ca_path: '',
  imap_use_system_ca: false,
})

const parse = (patch: Record<string, unknown> = {}) =>
  runtimeSettingsSchema.safeParse({ ...base(), ...patch })

/** Top-level field names of the issues, the way the page derives its flags. */
function invalidPaths(patch: Record<string, unknown> = {}): string[] {
  const result = runtimeSettingsSchema.safeParse({ ...base(), ...patch })
  if (result.success) {
    throw new Error('expected validation to fail')
  }
  return result.error.issues.map((issue) => String(issue.path[0]))
}

describe('runtimeSettingsSchema', () => {
  it('accepts a complete payload', () => {
    expect(parse().success).toBe(true)
  })

  it('strips response-only fields from the payload sent to the server', () => {
    const result = runtimeSettingsSchema.safeParse({
      ...base(),
      locked_by_startup: ['smtp_port'],
      imap_ca_certificates: 3,
      imap_system_ca_certificates: 120,
    })
    expect(result.success).toBe(true)
    if (!result.success) return
    expect(result.data).not.toHaveProperty('locked_by_startup')
    expect(result.data).not.toHaveProperty('imap_ca_certificates')
    expect(result.data).not.toHaveProperty('imap_system_ca_certificates')
  })

  it('reports one issue per offending top-level field', () => {
    expect(
      invalidPaths({ smtp_port: 0, imap_ca_path: 'relative/ca.pem' }),
    ).toEqual(['smtp_port', 'imap_ca_path'])
  })

  describe('imap_ca_path', () => {
    it('accepts an empty path to disable the custom bundle', () => {
      expect(parse({ imap_ca_path: '' }).success).toBe(true)
    })

    it.each([
      '   ',
      '/etc/bichon/ca.d',
      '/etc/bichon/corp-ca.pem',
      'C:\\certs\\ca.pem',
      'C:/certs/ca.pem',
      '\\\\fileserver\\certs\\ca.pem',
    ])('accepts %j', (value) => {
      expect(parse({ imap_ca_path: value }).success).toBe(true)
    })

    it.each([
      'certs/ca.pem',
      'ca.pem',
      '~/.bichon/ca.pem',
      'C:relative\\ca.pem',
    ])('rejects %j', (value) => {
      expect(invalidPaths({ imap_ca_path: value })).toEqual(['imap_ca_path'])
    })
  })

  describe('numeric bounds', () => {
    it.each([
      ['smtp_port', 0],
      ['smtp_port', 65536],
      ['smtp_port', 1.5],
      ['webui_token_expiration_hours', 0],
      ['webui_token_expiration_hours', 8761],
      ['sync_concurrency', -1],
      ['sync_concurrency', 1025],
      ['imap_timeout_seconds', -1],
      ['imap_timeout_seconds', 86401],
      ['web_mbox_upload_limit_mb', 0],
      ['web_mbox_upload_limit_mb', 102401],
      ['web_pst_upload_limit_mb', 0],
      ['web_pst_upload_limit_mb', 102401],
    ] as const)('rejects %s=%s', (field, value) => {
      expect(invalidPaths({ [field]: value })).toContain(field)
    })

    it.each([
      ['smtp_port', 1],
      ['smtp_port', 65535],
      ['webui_token_expiration_hours', 1],
      ['webui_token_expiration_hours', 8760],
      ['sync_concurrency', null],
      ['sync_concurrency', 0],
      ['sync_concurrency', 1024],
      ['imap_timeout_seconds', 0],
      ['imap_timeout_seconds', 86400],
      ['web_mbox_upload_limit_mb', 1],
      ['web_mbox_upload_limit_mb', 102400],
      ['web_pst_upload_limit_mb', 1],
      ['web_pst_upload_limit_mb', 102400],
    ] as const)('accepts %s=%s', (field, value) => {
      expect(parse({ [field]: value }).success).toBe(true)
    })

    it('treats an omitted sync concurrency as automatic', () => {
      expect(parse({ sync_concurrency: undefined }).success).toBe(true)
    })
  })

  describe('trusted_proxies', () => {
    it.each([
      [[]],
      [['127.0.0.1']],
      [['10.0.0.0/8']],
      [['::1']],
      [['2001:db8::/32']],
      [['*']],
      [['127.0.0.1', '10.0.0.0/8']],
    ])('accepts %j', (entries) => {
      expect(parse({ trusted_proxies: entries }).success).toBe(true)
    })

    it.each([[['localhost']], [['10.0.0.0/8 ']], [['']]])(
      'rejects %j',
      (entries) => {
        expect(invalidPaths({ trusted_proxies: entries })).toEqual([
          'trusted_proxies',
        ])
      },
    )
  })

  it('rejects an unknown SMTP encryption mode', () => {
    expect(invalidPaths({ smtp_encryption: 'ssl' })).toEqual([
      'smtp_encryption',
    ])
  })
})
