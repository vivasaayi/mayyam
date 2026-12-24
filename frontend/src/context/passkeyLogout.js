// Do not follow Google redirects or treat a sign-in page as a gateway acknowledgement.
export async function signOutPasskey(request, replace, notify = notifyPeers) {
  const options = { cache: 'no-store', credentials: 'same-origin', redirect: 'error' }
  const result = await request('/_passkey/logout', {
    ...options, method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}',
  })
  if (result.status !== 200 || JSON.stringify(await result.json()) !== '{}') {
    throw new Error('Logout acknowledgement missing')
  }
  const profile = await request('/api/auth/profile', options)
  if (profile.status !== 401) throw new Error('Session revocation unconfirmed')
  notify()
  replace('/oauth2/sign_out')
}

function notifyPeers() {
  try {
    localStorage.setItem('mayyam.logout', String(Date.now()))
  } catch {
    // Storage may be unavailable. Server-side revocation still applies.
  }
}
