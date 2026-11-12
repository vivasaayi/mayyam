import { test, expect } from '@playwright/test';
import { randomUUID } from 'crypto';

test('collects and reloads a persisted PostgreSQL schema inventory', async ({ page, request }) => {
  test.setTimeout(90_000);
  const username = `inventory-${randomUUID()}`;
  const password = 'local-inventory-password';
  const registration = await request.post('/api/auth/register', {
    data: { username, email: `${username}@example.test`, password },
  });
  expect(registration.ok(), await registration.text()).toBeTruthy();

  await page.goto('/login');
  await page.getByPlaceholder('Username').fill(username);
  await page.getByPlaceholder('Password').fill(password);
  await page.getByRole('button', { name: 'Login' }).click();
  await expect(page).toHaveURL(/\/$/);
  await page.goto('/databases');
  await page.getByRole('button', { name: /Add Connection/ }).click();
  const connectionName = `inventory-${randomUUID()}`;
  await page.locator('#name').fill(connectionName);
  await page.locator('#type').selectOption('postgresql');
  await page.locator('#host').fill('postgres-inventory');
  await page.locator('#port').fill('5432');
  await page.locator('#username').fill('inventory');
  await page.locator('#password').fill('inventory-test-password');
  await page.locator('#database').fill('inventory_target');
  const created = page.waitForResponse(response => response.url().endsWith('/api/databases') && response.request().method() === 'POST');
  await page.getByRole('button', { name: 'Create', exact: true }).click();
  const createdResponse = await created;
  expect(createdResponse.status(), await createdResponse.text()).toBe(201);
  const connection = await createdResponse.json();
  const connectionTest = await page.evaluate(async (id) => {
    const response = await fetch(`/api/databases/${id}/test`, {
      method: 'POST', headers: { Authorization: `Bearer ${localStorage.getItem('token')}` },
    });
    return { status: response.status, body: await response.json() };
  }, connection.id);
  expect(connectionTest.status).toBe(200);
  expect(connectionTest.body.success).toBe(true);

  await page.getByText(connectionName, { exact: true }).click();
  await page.getByText('📋 Schema', { exact: true }).click();
  await expect(page.getByText('No inventory collected yet')).toBeVisible();
  const collected = page.waitForResponse(response => response.url().endsWith(`/api/databases/${connection.id}/inventory`) && response.request().method() === 'POST');
  await page.getByRole('button', { name: 'Collect inventory' }).click();
  const collectedResponse = await collected;
  expect(collectedResponse.status(), await collectedResponse.text()).toBe(200);
  await expect(page.getByText('observed_orders', { exact: true })).toBeVisible();

  const snapshot = await page.evaluate(async (id) => {
    const response = await fetch(`/api/databases/${id}/inventory`, {
      headers: { Authorization: `Bearer ${localStorage.getItem('token')}` },
    });
    return { status: response.status, body: await response.json() };
  }, connection.id);
  expect(snapshot.status).toBe(200);
  expect(snapshot.body.collected_at).toBeTruthy();
  expect(snapshot.body.tables).toEqual(expect.arrayContaining([
    expect.objectContaining({ name: 'observed_orders', schema: 'public', columns: expect.arrayContaining([
      expect.objectContaining({ name: 'order_total', type: 'numeric', nullable: false }),
    ]) }),
  ]));

  const otherUsername = `other-${randomUUID()}`;
  const otherRegistration = await request.post('/api/auth/register', {
    data: { username: otherUsername, email: `${otherUsername}@example.test`, password },
  });
  expect(otherRegistration.ok(), await otherRegistration.text()).toBeTruthy();
  const otherLogin = await request.post('/api/auth/login', { data: { username: otherUsername, password } });
  expect(otherLogin.ok()).toBeTruthy();
  const otherToken = (await otherLogin.json()).token;
  for (const method of ['GET', 'POST']) {
    const forbidden = await request.fetch(`/api/databases/${connection.id}/inventory`, {
      method, headers: { Authorization: `Bearer ${otherToken}` },
    });
    expect(forbidden.status()).toBe(401);
  }

  // Use an invalid password on this disposable connection to prove a failed
  // collection cannot replace the previous snapshot and GET does not recollect.
  const token = await page.evaluate(() => localStorage.getItem('token'));
  const connectionData = {
    name: connectionName, connection_type: 'postgresql', host: 'postgres-inventory', port: 5432,
    username: 'inventory', password: 'incorrect-test-password',
    database_name: 'inventory_target', ssl_mode: 'disable',
  };
  const updated = await request.put(`/api/databases/${connection.id}`, {
    headers: { Authorization: `Bearer ${token}` }, data: connectionData,
  });
  expect(updated.ok()).toBeTruthy();
  const failedCollection = await request.post(`/api/databases/${connection.id}/inventory`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  expect(failedCollection.ok()).toBeFalsy();
  const retained = await request.get(`/api/databases/${connection.id}/inventory`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  expect(retained.status()).toBe(200);
  expect(await retained.json()).toEqual(snapshot.body);

  await page.reload();
  await page.getByText(connectionName, { exact: true }).click();
  await page.getByText('📋 Schema', { exact: true }).click();
  await expect(page.getByText('observed_orders', { exact: true })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByText('observed_orders', { exact: true }).scrollIntoViewIfNeeded();
  await expect(page.getByText('observed_orders', { exact: true })).toBeInViewport();
  const restored = await request.put(`/api/databases/${connection.id}`, {
    headers: { Authorization: `Bearer ${token}` },
    data: { ...connectionData, password: 'inventory-test-password' },
  });
  expect(restored.ok()).toBeTruthy();
});
