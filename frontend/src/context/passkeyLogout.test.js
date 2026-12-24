import { expect, test, vi } from 'vitest'
import { signOutPasskey } from './passkeyLogout'

test('requires revocation before notifying peers and leaving the Google proxy', async () => {
  const request = vi.fn().mockResolvedValueOnce({ status: 200, json: async () => ({}) })
    .mockResolvedValueOnce({status:401})
  const replace = vi.fn()
  const notify = vi.fn()
  await signOutPasskey(request, replace, notify)
  expect(request).toHaveBeenCalledWith('/_passkey/logout', expect.objectContaining({method:'POST', redirect:'error'}))
  expect(request).toHaveBeenCalledWith('/api/auth/profile', expect.objectContaining({cache:'no-store'}))
  expect(notify).toHaveBeenCalledOnce()
  expect(replace).toHaveBeenCalledWith('/oauth2/sign_out')
  expect(notify.mock.invocationCallOrder[0]).toBeLessThan(replace.mock.invocationCallOrder[0])
})

test.each([200,302,403,500])('never claims success when profile returns %i', async status => {
  const replace = vi.fn()
  const request = vi.fn().mockResolvedValueOnce({status:200,json:async()=>({})}).mockResolvedValueOnce({status})
  await expect(signOutPasskey(request, replace, vi.fn())).rejects.toThrow()
  expect(replace).not.toHaveBeenCalled()
})
