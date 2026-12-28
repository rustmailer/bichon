/**
 * Extract the human-readable message from an API failure.
 *
 * Bichon's API errors are JSON `{ message, code }` (some compatibility paths
 * return `error_message`). Axios' own `error.message` is only the generic
 * "Request failed with status code 400", so prefer the server message.
 */
export function getApiErrorMessage(error: unknown, fallback?: string): string {
  if (error && typeof error === 'object') {
    const candidate = error as {
      response?: { data?: unknown }
      message?: string
    }
    const data = candidate.response?.data
    if (typeof data === 'string' && data.trim()) return data.trim()
    if (data && typeof data === 'object') {
      const body = data as Record<string, unknown>
      for (const key of ['message', 'error_message', 'error']) {
        const value = body[key]
        if (typeof value === 'string' && value.trim()) return value.trim()
      }
    }
    if (
      typeof candidate.message === 'string' &&
      candidate.message.trim() &&
      !/^Request failed with status code \d+$/.test(candidate.message)
    ) {
      return candidate.message
    }
  }
  if (typeof error === 'string' && error.trim()) return error.trim()
  return fallback ?? 'Request failed'
}
