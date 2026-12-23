import { expect, test, vi } from 'vitest'
import { signOutPasskey } from './passkeyLogout'

test('ends the passkey session before leaving the Google proxy', async () => {
  const post = vi.fn().mockResolvedValue({ status: 200 })
  const replace = vi.fn()
  await signOutPasskey(post, replace)
  expect(post).toHaveBeenCalledWith('/_passkey/logout', {})
  expect(replace).toHaveBeenCalledWith('/oauth2/sign_out')
  expect(post.mock.invocationCallOrder[0]).toBeLessThan(replace.mock.invocationCallOrder[0])
})

test('does not report logout when the gateway failed', async () => {
  const replace = vi.fn()
  await expect(signOutPasskey(async () => { throw Error('offline') }, replace)).rejects.toThrow('offline')
  expect(replace).not.toHaveBeenCalled()
})
