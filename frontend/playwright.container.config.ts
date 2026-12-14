import base from './playwright.config';

export default {
  ...base,
  webServer: undefined,
  use: { ...base.use, baseURL: process.env.API_URL, trace: 'off' },
  outputDir: '/tmp/results',
  reporter: 'list',
  workers: 1,
  retries: 0,
};
