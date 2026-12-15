import axiosInstance from '@/api/axiosInstance'

export interface McpPolicy {
  /** `null` = every account the token owner can read; otherwise shared ids. */
  account_ids: number[] | null
  allow_body: boolean
  allow_attachment_text: boolean
  allow_analytics: boolean
}

export interface McpConfigView {
  enabled: boolean
  allow_remote: boolean
  rate_limit_per_min: number
  server_url: string
}

export interface McpConnection {
  user_id: number
  token_id: string
  token_prefix: string
  name?: string | null
  token_type: 'WebUI' | 'Api' | 'Mcp'
  created_at: number
  updated_at: number
  expire_at?: number | null
  last_access_at: number
  user_name: string
  user_email: string
  metrics_only?: boolean
  mcp_policy?: McpPolicy | null
}

export interface McpCreateRequest {
  name?: string
  expire_in?: number
  policy: McpPolicy
}

export interface McpRecentAccess {
  ts_ms: number
  tool: string | null
  connection_name: string | null
  account_ids: number[] | null
  detail: Record<string, unknown> | null
  ip: string | null
  outcome?: 'ok' | 'denied'
  reason?: string | null
}

export async function getMcpConfig(): Promise<McpConfigView> {
  const { data } = await axiosInstance.get<McpConfigView>('api/v1/mcp/config')
  return data
}

export async function updateMcpConfig(payload: {
  enabled: boolean
  allow_remote: boolean
  rate_limit_per_min: number
}): Promise<McpConfigView> {
  const { data } = await axiosInstance.put<McpConfigView>(
    'api/v1/mcp/config',
    payload
  )
  return data
}

export async function listMcpConnections(): Promise<McpConnection[]> {
  const { data } = await axiosInstance.get<McpConnection[]>(
    'api/v1/mcp/connections'
  )
  return data
}

export async function createMcpConnection(
  payload: McpCreateRequest
): Promise<{ token: string }> {
  const { data } = await axiosInstance.post<{ token: string }>(
    'api/v1/mcp/connections',
    payload
  )
  return data
}

export async function deleteMcpConnection(tokenId: string): Promise<void> {
  await axiosInstance.delete(`api/v1/mcp/connections/${tokenId}`)
}

export async function getMcpRecentAccess(
  tokenId: string,
  limit = 50
): Promise<McpRecentAccess[]> {
  const { data } = await axiosInstance.get<McpRecentAccess[]>(
    `api/v1/mcp/connections/${tokenId}/recent`,
    { params: { limit } }
  )
  return data
}
