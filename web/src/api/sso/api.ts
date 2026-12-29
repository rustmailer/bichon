import axiosInstance from '@/api/axiosInstance'

// OIDC SSO configuration (Pro). Mirrors the scrubbed `SsoConfigView` returned
// by GET /api/v1/sso — the client secret never leaves the server.

export interface SsoConfigView {
  enabled: boolean
  issuer_url: string | null
  client_id: string | null
  client_secret_set: boolean
  redirect_uri: string | null
  allowed_email_domains: string[]
  /** Absolute path to a PEM bundle or directory of extra CAs for SSO HTTP. */
  ca_path: string | null
  /** Trust the platform certificate store for outbound SSO HTTP. */
  use_system_ca: boolean
  /** Certificates read from the custom bundle; absent when it cannot be read. */
  ca_certificates?: number | null
  /** Certificates read from the platform store; absent when it cannot be read. */
  system_ca_certificates?: number | null
  /** Every required field is present, regardless of `enabled`. */
  configured: boolean
  /** Enabled + configured + licensed: what the login page uses. */
  active: boolean
  updated_at: number
}

// Partial update. Secret semantics: omit or send "********" to keep the stored
// secret, "" to clear it, anything else to replace it. A CA path behaves the
// same way: omit to keep, "" to clear.
export interface SsoUpdate {
  enabled?: boolean
  issuer_url?: string | null
  client_id?: string | null
  client_secret?: string
  redirect_uri?: string | null
  allowed_email_domains?: string[]
  ca_path?: string | null
  use_system_ca?: boolean
}

export interface SsoTestRequest {
  issuer_url?: string | null
  ca_path?: string | null
  use_system_ca?: boolean | null
}

export interface SsoTestResult {
  ok: boolean
  /** Error category: dns, connection_refused, timeout, tls, not_found… */
  kind?: string
  /** The URL that was probed (shown in the technical details). */
  url?: string
  /** HTTP status when the server answered. */
  status?: number | null
  /** Plain-language fallback sentence from the server. */
  hint?: string
  issuer?: string
  authorization_endpoint?: string
  token_endpoint?: string
  userinfo_endpoint?: string | null
  jwks_uri?: string
  end_session_endpoint?: string | null
  error?: string
}

/** Live availability of the configured provider, for the sign-in page. The
 *  server caches the probe, so opening the page does not hit the IdP every
 *  time. Public endpoint — the page needs it before a session exists. */
export interface SsoStatus {
  configured: boolean
  available: boolean
  /** `discovery_<kind>` when unavailable — the same codes as `?oidc_error=`. */
  code: string | null
  checked_at: number
}

export async function get_sso_config(): Promise<SsoConfigView> {
  const { data } = await axiosInstance.get<SsoConfigView>('api/v1/sso')
  return data
}

export async function get_sso_status(): Promise<SsoStatus> {
  const { data } = await axiosInstance.get<SsoStatus>('api/auth/oidc/status')
  return data
}

export async function update_sso_config(
  payload: SsoUpdate,
): Promise<SsoConfigView> {
  const { data } = await axiosInstance.put<SsoConfigView>('api/v1/sso', payload)
  return data
}

/** Resolve the issuer's discovery document. The request carries the issuer
 *  and CA trust values currently in the form, so they can be tested before
 *  saving. */
export async function test_sso_config(
  request: SsoTestRequest,
): Promise<SsoTestResult> {
  const { data } = await axiosInstance.post<SsoTestResult>(
    'api/v1/sso/test',
    {
      issuer_url: request.issuer_url || null,
      ca_path: request.ca_path || null,
      use_system_ca: request.use_system_ca ?? null,
    },
  )
  return data
}
