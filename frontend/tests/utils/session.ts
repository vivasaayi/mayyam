import { expect, test as base, type APIRequestContext, type Page } from '@playwright/test';

// Use the local bootstrap account unless the test environment provides its own.
export const credentials = {
  username: process.env.E2E_USERNAME || 'admin',
  password: process.env.E2E_PASSWORD || 'admin123',
};

type Session = { token: string; api: APIRequestContext };

export const test = base.extend<{}, { session: Session }>({
  session: [async ({ playwright }, use) => {
    const baseURL = process.env.API_URL || 'http://localhost:8085';
    const client = await playwright.request.newContext({ baseURL });
    try {
      const login = await client.post('/api/auth/login', { data: credentials });
      await expect(login).toBeOK();
      const { token } = await login.json();
      expect(token).toBeTruthy();
      await use({ token, api: client });
    } finally {
      await client.dispose();
    }
  }, { scope: 'worker' }],

  storageState: async ({ session, baseURL }, use) => {
    await use({
      cookies: [],
      origins: [{
        origin: new URL(baseURL!).origin,
        localStorage: [{ name: 'token', value: session.token }],
      }],
    });
  },
});

export async function followSidebarLink(page: Page, name: string, path: string) {
  const link = page.getByRole('link', { name, exact: true });
  if ((page.viewportSize()?.width ?? 0) < 992) {
    await page.getByRole('button', { name: 'Toggle navigation' }).click();
  }
  await link.click();
  await expect(page).toHaveURL(path);
}

export { expect };
