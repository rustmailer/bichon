import { describe, expect, it } from 'vitest'
import {
  errorMessage,
  isTooManyRequests,
  retryAfterSeconds,
} from '../error'

const axiosError = (status: number, message: string) =>
  Object.assign(new Error(`Request failed with status code ${status}`), {
    response: { status, data: { message, code: status } },
  })

describe('errorMessage', () => {
  it('prefers the message the API returned over the axios text', () => {
    expect(
      errorMessage(
        axiosError(
          429,
          'A batch deletion is already running (job abc). Wait for it to finish or cancel it first.'
        )
      )
    ).toBe(
      'A batch deletion is already running (job abc). Wait for it to finish or cancel it first.'
    )
  })

  it('falls back to the client error when the response has no message', () => {
    expect(errorMessage(new Error('Network Error'))).toBe('Network Error')
    expect(
      errorMessage(Object.assign(new Error('boom'), { response: { status: 500 } }))
    ).toBe('boom')
  })

  it('ignores a non-string message body', () => {
    expect(
      errorMessage(
        Object.assign(new Error('fallback'), {
          response: { data: { message: { nested: true } } },
        })
      )
    ).toBe('fallback')
  })

  it('stringifies values that are not errors', () => {
    expect(errorMessage('plain')).toBe('plain')
    expect(errorMessage(undefined)).toBe('undefined')
  })

  it('prefers a plain-text body', () => {
    expect(
      errorMessage(
        Object.assign(new Error('Request failed with status code 429'), {
          response: { data: 'Too many login attempts. Try again in 42 seconds.' },
        })
      )
    ).toBe('Too many login attempts. Try again in 42 seconds.')
  })
})

describe('retryAfterSeconds', () => {
  const withHeaders = (headers: Record<string, unknown>) =>
    Object.assign(new Error('429'), { response: { status: 429, headers } })

  it('reads Retry-After as whole seconds', () => {
    expect(retryAfterSeconds(withHeaders({ 'retry-after': '42' }))).toBe(42)
    expect(retryAfterSeconds(withHeaders({ 'retry-after': '0.4' }))).toBe(1)
  })

  it('reads an AxiosHeaders instance', () => {
    const get = (name: string) => (name === 'retry-after' ? '7' : undefined)
    expect(
      retryAfterSeconds(
        Object.assign(new Error('429'), { response: { headers: { get } } })
      )
    ).toBe(7)
  })

  it('is undefined when absent or invalid', () => {
    expect(retryAfterSeconds(new Error('x'))).toBeUndefined()
    expect(retryAfterSeconds(withHeaders({ 'retry-after': 'later' }))).toBeUndefined()
    expect(retryAfterSeconds(withHeaders({ 'retry-after': '0' }))).toBeUndefined()
  })
})

describe('isTooManyRequests', () => {
  it('is true only for a 429 response', () => {
    expect(isTooManyRequests(axiosError(429, 'busy'))).toBe(true)
    expect(isTooManyRequests(axiosError(409, 'conflict'))).toBe(false)
    expect(isTooManyRequests(new Error('Network Error'))).toBe(false)
    expect(isTooManyRequests(undefined)).toBe(false)
  })
})
