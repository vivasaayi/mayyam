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


import { test, expect, followSidebarLink } from './utils/session';

test.describe('Cost Analytics Page', () => {
  test('should load cost analytics page', async ({ page }) => {
    // Navigate to the cost analytics page
    await page.goto('/cost-analytics');

    // Check if the page title is present
    await expect(page.locator('h1').filter({ hasText: 'AWS Cost Analytics' })).toBeVisible();

    // Check if the description is present
    await expect(page.locator('text=Analyze AWS costs, detect anomalies, and get AI-powered insights')).toBeVisible();

    // Check if the form elements are present
    await expect(page.locator('label').filter({ hasText: 'AWS Account ID' })).toBeVisible();
    await expect(page.locator('label').filter({ hasText: 'Start Date' })).toBeVisible();
    await expect(page.locator('label').filter({ hasText: 'End Date' })).toBeVisible();
    await expect(page.locator('label').filter({ hasText: 'Granularity' })).toBeVisible();

    // Check if the fetch button is present
    await expect(page.locator('button').filter({ hasText: 'Fetch Cost Data' })).toBeVisible();
  });

  test('should show error when form is submitted without required fields', async ({ page }) => {
    await page.goto('/cost-analytics');

    // Click the fetch button without filling the form
    await page.locator('button').filter({ hasText: 'Fetch Cost Data' }).click();

    // Check if error message appears
    await expect(page.locator('text=Please fill in all required fields')).toBeVisible();
  });

  test('should allow filling the form', async ({ page }) => {
    await page.goto('/cost-analytics');

    // Fill the form fields
    await page.locator('input[placeholder="123456789012"]').fill('123456789012');
    await page.locator('input[type="date"]').first().fill('2024-01-01');
    await page.locator('input[type="date"]').last().fill('2024-02-28');

    // Select granularity
    await page.locator('select').selectOption('MONTHLY');

    await expect(page.getByRole('combobox')).toHaveValue('MONTHLY');
    await expect(page.locator('input[placeholder="123456789012"]')).toHaveValue('123456789012');
    await expect(page.locator('input[type="date"]').first()).toHaveValue('2024-01-01');
    await expect(page.locator('input[type="date"]').last()).toHaveValue('2024-02-28');
  });

  test('should have navigation link in sidebar', async ({ page }) => {
    await page.goto('/');

    await followSidebarLink(page, 'Cost Analytics', '/cost-analytics');
    await expect(page.getByRole('heading', { name: 'AWS Cost Analytics' })).toBeVisible();
  });
});
