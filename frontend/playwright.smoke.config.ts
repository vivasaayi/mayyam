import { defineConfig } from '@playwright/test';

const baseURL = process.env.MAYYAM_E2E_URL;
if (!baseURL) throw new Error('MAYYAM_E2E_URL must point to the isolated test frontend');

export default defineConfig({
  testDir: './isolated-smoke',
  workers: 1,
  retries: 0,
  reporter: 'list',
  use: {
    baseURL,
    trace: 'retain-on-failure',
    launchOptions: process.env.MAYYAM_E2E_CHROMIUM
      ? { executablePath: process.env.MAYYAM_E2E_CHROMIUM }
      : {},
  },
});
