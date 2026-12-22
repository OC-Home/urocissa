import { afterEach, describe, expect, it, vi } from 'vitest'
import { errorDisplay, STALE_GENERATION_REFRESH_MESSAGE } from './errorDisplay'

function axiosErrorWithServerMessage(message: string): unknown {
  return {
    isAxiosError: true,
    message: 'Request failed with status code 409',
    response: {
      data: { message }
    }
  }
}

describe('errorDisplay', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('asks the user to refresh when a selection generation is stale', () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)

    expect(
      errorDisplay(axiosErrorWithServerMessage('selection index 4 has a stale generation'))
    ).toBe(STALE_GENERATION_REFRESH_MESSAGE)
  })

  it('preserves unrelated server error messages', () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)

    expect(errorDisplay(axiosErrorWithServerMessage('Unexpected decoder state'))).toBe('Unexpected decoder state')
  })

  it('localizes a missing media error while keeping the requested ID', () => {
    vi.spyOn(console, 'error').mockImplementation(() => undefined)
    const id = 'a'.repeat(64)

    expect(errorDisplay(axiosErrorWithServerMessage(`Item not found for id '${id}'`))).toBe(
      `找不到 ID 为 ${id} 的媒体。`
    )
  })
})
