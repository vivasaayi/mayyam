// Inventory access is bound to the live gateway session, not a local JWT.
export async function signOutPasskey(post, replace) {
  await post('/_passkey/logout', {})
  replace('/oauth2/sign_out')
}
