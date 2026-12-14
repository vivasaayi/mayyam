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

test('AG Grid renders the database connection columns', async ({ page }) => {
  await page.goto('/databases');
  const grid = page.locator('.ag-root-wrapper');
  await expect(grid).toBeVisible();
  for (const label of ['Name', 'Type', 'Host']) {
    await expect(grid.getByText(label, { exact: true })).toBeVisible();
  }
});

test('CoreUI renders the header, cards and actions', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('.header').getByText('NaduMayyam', { exact: true })).toBeVisible();
  await expect(page.locator('.card').getByText('Resource Usage')).toBeVisible();
  await expect(page.getByText('Manage', { exact: true }).first()).toBeVisible();
});

test('resource usage chart has a visible drawing area', async ({ page }) => {
  await page.goto('/');
  const canvas = page.locator('.card').filter({ hasText: 'Resource Usage' }).locator('canvas');
  await expect(canvas).toBeVisible();
  const box = await canvas.boundingBox();
  expect(box?.width).toBeGreaterThan(0);
  expect(box?.height).toBeGreaterThan(0);
});

test('cancel the database connection dialog without saving', async ({ page }) => {
  await page.goto('/databases');
  await page.getByRole('button', { name: /Add Connection/ }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByText('Create New Connection', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
});

test('cluster registration reports missing fields', async ({ page }) => {
  await page.goto('/manage-kubernetes-clusters');
  const name = page.getByLabel(/Cluster Name/);
  await page.getByRole('button', { name: 'Add Cluster', exact: true }).click();
  await expect(name).toBeFocused();
  await expect(name).toHaveJSProperty('required', true);
});

test('mobile users can open navigation and reach cost analytics', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 667 });
  await page.goto('/');
  const menu = page.getByRole('button', { name: 'Toggle navigation' });
  await expect(menu).toBeInViewport();
  await followSidebarLink(page, 'Cost Analytics', '/cost-analytics');
  await expect(page.getByRole('heading', { name: 'AWS Cost Analytics' })).toBeInViewport();
  await expect(menu).toHaveAttribute('aria-expanded', 'false');
});
