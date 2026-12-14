// Copyright (c) 2025 Rajan Panneer Selvam
//
// Licensed under the Business Source License 1.1 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.mariadb.com/bsl11
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.


import { test, expect } from '@playwright/test';
import { credentials } from '../utils/session';

test('protected pages require sign-in', async ({ page }) => {
  await page.goto('/cost-analytics');
  await expect(page).toHaveURL('/login');
  await expect(page).toHaveTitle('NaduMayyam');
});

test('login requires both fields', async ({ page }) => {
  await page.goto('/login');
  await page.getByRole('button', { name: 'Login' }).click();
  await expect(page.locator('input[autocomplete=username]')).toBeFocused();
  await page.locator('input[autocomplete=username]').fill(credentials.username);
  await page.getByRole('button', { name: 'Login' }).click();
  await expect(page.locator('input[type=password]')).toBeFocused();
});

test('sign-in opens the dashboard and logout protects it again', async ({ page }) => {
  await page.goto('/login');
  await page.locator('input[autocomplete=username]').fill(credentials.username);
  await page.locator('input[type=password]').fill(credentials.password);
  await page.getByRole('button', { name: 'Login' }).click();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(page).toHaveURL('/');
  if (process.env.KUBE_FIXTURE_HOST) {
    expect(await page.evaluate(() => localStorage.getItem('token'))).toBeNull();
    await page.evaluate(() => localStorage.setItem('token', 'obsolete-development-token'));
    await page.reload();
    await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('token'))).toBeNull();
  }
  await page.getByRole('link', { name: /Logout/ }).click();
  await expect(page).toHaveURL('/login');
  await page.goto('/');
  await expect(page).toHaveURL('/login');
});
