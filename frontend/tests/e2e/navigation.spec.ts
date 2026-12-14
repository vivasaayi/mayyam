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


import { test, expect, followSidebarLink } from '../utils/session';

test('dashboard shows the signed-in application', async ({ page }) => {
  await page.goto('/');
  await expect(page).toHaveTitle('NaduMayyam');
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
  await expect(page.getByRole('link', { name: /Logout/ })).toBeVisible();
});

test('navigate between main sections', async ({ page }) => {
  await page.goto('/');
  for (const [name, path] of [
    ['Kafka', '/kafka'],
    ['Chaos Engineering', '/chaos'],
    ['Dashboard', '/'],
  ]) {
    await followSidebarLink(page, name, path);
    await expect(page.getByText('Page Not Found')).toHaveCount(0);
  }
});

test('unknown pages offer a way back to the dashboard', async ({ page }) => {
  await page.goto('/non-existent-page');
  await expect(page.getByRole('heading', { name: 'Page Not Found' })).toBeVisible();
  await page.getByRole('link', { name: 'Go to Dashboard' }).click();
  await expect(page.getByRole('heading', { name: 'Dashboard' })).toBeVisible();
});

test('navigate to the Kubernetes dashboard', async ({ page }) => {
  await page.goto('/');
  await followSidebarLink(page, 'Kubernetes', '/kubernetes');
  await expect(page.getByRole('heading', { name: 'Kubernetes Dashboard' })).toBeVisible();
});

test('navigate to Cloud Resources and load the inventory', async ({ page }) => {
  await page.goto('/');
  const result = page.waitForResponse(response => new URL(response.url()).pathname === '/api/cloud/resources');
  await followSidebarLink(page, 'Cloud Resources', '/cloud-resources');
  expect((await result).status()).toBe(200);
  await expect(page.locator('thead th').filter({ hasText: /^Region$/ })).toBeVisible();
});

test('navigate to database management', async ({ page }) => {
  await page.goto('/');
  await followSidebarLink(page, 'Databases', '/databases');
  await expect(page.getByRole('heading', { name: /Database Management Center/ })).toBeVisible();
});
