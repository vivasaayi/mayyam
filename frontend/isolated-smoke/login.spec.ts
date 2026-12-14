import { test, expect } from '@playwright/test';
import { randomUUID } from 'crypto';

test('a registered user can sign in and access their persisted profile', async ({ page, request }) => {
  const username = `smoke-${randomUUID()}`;
  const password = 'local-smoke-password';
  const registered = await request.post('/api/auth/register', {
    data: { username, email: `${username}@example.test`, password },
  });
  expect(registered.ok(), `registration failed: ${registered.status()} ${await registered.text()}`).toBeTruthy();

  await page.goto('/');
  await expect(page).toHaveURL(/\/login$/);
  await page.getByPlaceholder('Username').fill(username);
  await page.getByPlaceholder('Password').fill(password);
  const login = page.waitForResponse(response => response.url().endsWith('/api/auth/login') && response.request().method() === 'POST');
  await page.getByRole('button', { name: 'Login' }).click();
  expect((await login).ok()).toBeTruthy();
  await expect(page).toHaveURL(/\/$/);
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(page.getByText(`Welcome, ${username}!`)).toBeVisible();

  const profile = await page.evaluate(async () => {
    const response = await fetch('/api/auth/profile', {
      headers: { Authorization: `Bearer ${localStorage.getItem('token')}` },
    });
    return { status: response.status, body: await response.json() };
  });
  expect(profile.status).toBe(200);
  expect(profile.body.username).toBe(username);
});
