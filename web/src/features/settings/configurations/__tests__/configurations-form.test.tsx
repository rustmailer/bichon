import { render, screen, waitFor } from '@/test/test-utils'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import ServerConfigurationsPage from '../index'

const fixtures = vi.hoisted(() => ({
  runtime: {
    smtp_enabled: false,
    smtp_port: 2525,
    smtp_encryption: 'starttls' as const,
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
    imap_ca_certificates: null as number | null,
    imap_system_ca_certificates: null as number | null,
    locked_by_startup: [] as string[],
  },
  server: {
    bichon_log_level: 'info',
    bichon_http_port: 15630,
    bichon_bind_ip: '0.0.0.0',
    bichon_base_url: 'http://localhost:15630',
    bichon_public_url: 'http://localhost:15630',
    bichon_enable_rest_https: false,
    bichon_http_compression_enabled: true,
    bichon_cors_origins: null as string[] | null,
    bichon_cors_max_age: 600,
    bichon_ansi_logs: false,
    bichon_log_to_file: false,
    bichon_json_logs: false,
    bichon_max_server_log_files: 7,
    bichon_encrypt_password_set: true,
    bichon_webui_token_expiration_hours: 12,
    bichon_root_dir: '/data/bichon',
    bichon_index_dir: null as string | null,
    bichon_data_dir: null as string | null,
    bichon_metadata_cache_size: 10,
    bichon_envelope_cache_size: 10,
    bichon_sync_concurrency: null as number | null,
    bichon_enable_smtp: false,
    bichon_smtp_port: 2525,
    bichon_smtp_encryption: 'starttls' as const,
    bichon_smtp_auth_required: true,
    bichon_smtp_tls_key_path: null as string | null,
    bichon_smtp_tls_cert_path: null as string | null,
    bichon_upload_body_limit_mb: 25,
    bichon_web_mbox_upload_limit_mb: 2048,
    bichon_web_pst_upload_limit_mb: 4096,
  },
  update: vi.fn(),
}))

vi.mock('@/api/system/api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/system/api')>()
  return {
    ...actual,
    get_runtime_settings: vi.fn(async () => fixtures.runtime),
    get_system_configurations: vi.fn(async () => fixtures.server),
    reset_runtime_settings: vi.fn(async () => ({
      restart_required: false,
      settings: fixtures.runtime,
    })),
    update_runtime_settings: fixtures.update,
  }
})

const CA_PATH_PLACEHOLDER = '/etc/bichon/ca.d or /etc/bichon/corp-ca.pem'

async function renderPage() {
  const user = userEvent.setup()
  render(<ServerConfigurationsPage />)
  const input = await screen.findByPlaceholderText(CA_PATH_PLACEHOLDER)
  return { user, input }
}

function saveButton() {
  return screen.getByRole('button', { name: i18n.t('common.save') })
}

beforeEach(() => {
  fixtures.update.mockReset()
  fixtures.update.mockImplementation(
    async (payload: Record<string, unknown>) => ({
      restart_required: false,
      settings: { ...fixtures.runtime, ...payload },
    }),
  )
})

describe('runtime settings form validation', () => {
  it('blocks saving a relative CA path and flags the field', async () => {
    const { user, input } = await renderPage()

    await user.type(input, 'certs/ca.pem')
    expect(input).toHaveAttribute('aria-invalid', 'true')

    await user.click(saveButton())
    expect(fixtures.update).not.toHaveBeenCalled()
  })

  it('sends an absolute CA path and only the editable fields', async () => {
    const { user, input } = await renderPage()

    await user.type(input, '/etc/bichon/ca.pem')
    expect(input).toHaveAttribute('aria-invalid', 'false')

    await user.click(saveButton())
    await waitFor(() => expect(fixtures.update).toHaveBeenCalledTimes(1))

    expect(fixtures.update).toHaveBeenCalledWith({
      smtp_enabled: false,
      smtp_port: 2525,
      smtp_encryption: 'starttls',
      smtp_auth_required: true,
      webui_token_expiration_hours: 12,
      sync_concurrency: null,
      imap_timeout_seconds: 30,
      web_mbox_upload_limit_mb: 2048,
      web_pst_upload_limit_mb: 4096,
      sanitize_email_html: true,
      trusted_proxies: [],
      imap_ca_path: '/etc/bichon/ca.pem',
      imap_use_system_ca: false,
    })
  })
})
