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


import { test, expect } from '../utils/kubernetes';

test.beforeEach(async ({ page, clusters }) => {
  await page.goto('/kubernetes');
  await page.getByLabel('Cluster:', { exact: true }).selectOption(clusters[0]);
});

test('load the Kubernetes dashboard', async ({ page }) => {
  await expect(page.getByRole('heading', { name: 'Kubernetes Dashboard' })).toBeVisible();
});

test('select a registered cluster', async ({ page, clusters }) => {
  const selector = page.getByLabel('Cluster:', { exact: true });
  await expect(selector).toHaveValue(clusters[0]);
  await expect(selector.locator('option:checked')).toHaveText(/^e2e-east-/);
});

test('list namespaces reported by the cluster', async ({ page }) => {
  await expect(page.getByLabel('Namespace:').locator('option')).toHaveText([
    'All Namespaces', 'orders', 'billing',
  ]);
});

test('show resource tabs', async ({ page }) => {
  for (const name of ['Deployments', 'Pods', 'Services', 'Nodes', 'Namespaces']) {
    await expect(page.getByRole('button', { name, exact: true })).toBeVisible();
  }
});

test('display deployment names, namespaces and replicas', async ({ page }) => {
  const table = page.getByRole('table');
  await expect(table.locator('th').filter({ hasText: /^Replicas$/ })).toBeVisible();
  const row = table.getByRole('row').filter({ hasText: 'east-orders' });
  await expect(row.getByText('orders', { exact: true })).toBeVisible();
  await expect(row.locator('td').nth(2)).toHaveText('1');
  await expect(table.getByText('east-billing', { exact: true })).toBeVisible();
});

test('show pods in the selected namespace', async ({ page }) => {
  await page.getByLabel('Namespace:').selectOption('orders');
  await page.getByRole('button', { name: 'Pods', exact: true }).click();
  await expect(page.getByText('east-orders-pod', { exact: true })).toBeVisible();
  await expect(page.getByText('east-billing-pod', { exact: true })).toHaveCount(0);
});

test('switch clusters and replace the visible workloads', async ({ page, clusters }) => {
  await expect(page.getByText('east-orders', { exact: true })).toBeVisible();
  await page.getByLabel('Cluster:', { exact: true }).selectOption(clusters[1]);
  await expect(page.getByText('west-orders', { exact: true })).toBeVisible();
  await expect(page.getByText('east-orders', { exact: true })).toHaveCount(0);
});

test('filter deployments by namespace and restore all', async ({ page }) => {
  const selector = page.getByLabel('Namespace:');
  const orders = page.getByText('east-orders', { exact: true });
  const billing = page.getByText('east-billing', { exact: true });
  await expect(billing).toBeVisible();
  await selector.selectOption('orders');
  await expect(billing).toHaveCount(0);
  await expect(orders).toBeVisible();
  await selector.selectOption('');
  await expect(billing).toBeVisible();
});
