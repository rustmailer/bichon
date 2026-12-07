import axiosInstance from '@/api/axiosInstance'

export interface UpdatesConfig {
  enabled: boolean
}

/** Pro/Enterprise only: whether the server may contact GitHub for releases. */
export async function get_updates_config(): Promise<UpdatesConfig> {
  const { data } = await axiosInstance.get<UpdatesConfig>('api/v1/updates')
  return data
}

export async function update_updates_config(
  enabled: boolean
): Promise<UpdatesConfig> {
  const { data } = await axiosInstance.put<UpdatesConfig>('api/v1/updates', {
    enabled,
  })
  return data
}
