import { z } from 'zod'

/**
 * Light pre-check only: the server parses the full IP/CIDR grammar (and
 * rejects a list that would drop the proxy the admin is connected through).
 */
const proxyEntrySchema = z
  .string()
  .refine(
    (entry) => entry === '*' || /^[0-9a-fA-F:.]+(\/\d{1,3})?$/.test(entry),
    'Invalid proxy entry',
  )

/**
 * Absolute-path pre-check only: the server also verifies that the path
 * exists, is a PEM bundle or directory, parses, and contains a CA.
 * An empty value is valid and disables the custom bundle.
 */
const absolutePathSchema = z.string().refine((raw) => {
  const value = raw.trim()
  return (
    value === '' ||
    value.startsWith('/') ||
    /^[A-Za-z]:[\\/]/.test(value) ||
    value.startsWith('\\\\')
  )
}, 'Must be an absolute path')

/**
 * Validation for one runtime-settings save. The bounds mirror
 * `apply_runtime_settings` in the server so a bad value is caught before the
 * request; anything structural about the CA path or proxy grammar is still
 * decided server-side.
 */
export const runtimeSettingsSchema = z.object({
  smtp_enabled: z.boolean(),
  smtp_port: z.number().int().min(1).max(65535),
  smtp_encryption: z.enum(['none', 'starttls', 'tls']),
  smtp_auth_required: z.boolean(),
  webui_token_expiration_hours: z.number().int().min(1).max(8760),
  /** `null` or `0` mean automatic. */
  sync_concurrency: z.number().int().min(0).max(1024).nullable().optional(),
  imap_timeout_seconds: z.number().int().min(0).max(86400),
  web_mbox_upload_limit_mb: z.number().int().min(1).max(102400),
  web_pst_upload_limit_mb: z.number().int().min(1).max(102400),
  sanitize_email_html: z.boolean(),
  trusted_proxies: z.array(proxyEntrySchema),
  imap_ca_path: absolutePathSchema,
  imap_use_system_ca: z.boolean(),
})

export type RuntimeSettingsValues = z.infer<typeof runtimeSettingsSchema>
