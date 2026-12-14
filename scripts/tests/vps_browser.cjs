// Simulate only the external MFA gateway. Requests reach the real worktree app.
const { chromium, expect } = require('/app/node_modules/@playwright/test');
const { readFileSync } = require('node:fs');
const https = require('node:https');
const http = require('node:http');
const { sign } = require('node:crypto');

const key = readFileSync('/fixtures/test-key');
const origin = 'https://staging.invalid';
function assertion() {
  const encode = part => Buffer.from(JSON.stringify(part)).toString('base64url');
  const now = Math.floor(Date.now() / 1000);
  const payload = encode({ alg: 'RS256' }) + '.' + encode({
    iat: now, exp: now + 90, sub: 'operator', amr: ['mfa'],
    iss: 'https://issuer.invalid', aud: 'mayyam-staging',
  });
  return payload + '.' + sign('sha256', Buffer.from(payload), key).toString('base64url');
}

const proxy = https.createServer({ key, cert: readFileSync('/fixtures/cert.pem') }, (req, res) => {
  const upstream = http.request({
    hostname: process.env.APP_HOST, port: 8080, path: req.url, method: req.method,
    headers: { ...req.headers, host: 'staging.invalid', 'x-mayyam-identity': assertion() },
  }, response => {
    res.writeHead(response.statusCode, response.headers);
    response.pipe(res);
  });
  upstream.on('error', () => res.writeHead(502).end());
  req.pipe(upstream);
});

async function run() {
  const browser = await chromium.launch({
    args: ['--host-resolver-rules=MAP staging.invalid 127.0.0.1', '--no-proxy-server'],
  });
  try {
    for (const width of [390, 1440]) {
      const page = await browser.newPage({ ignoreHTTPSErrors: true, viewport: { width, height: 850 } });
      await page.goto(origin);
      await page.locator('input[autocomplete=username]').fill('admin');
      await page.locator('input[type=password]').fill(readFileSync('/fixtures/password', 'utf8').trim());
      await page.getByRole('button', {name: 'Login'}).click();
      await expect(page.getByRole('heading', {name: 'Private inventory'})).toBeVisible();
      await expect(page.getByRole('heading', {name: /Database connections/})).toBeVisible();
      await page.reload();
      await expect(page.getByRole('heading', {name: /Cloud resources/})).toBeVisible();
      expect(await page.evaluate(() => localStorage.getItem('token'))).toBeNull();
      await page.getByRole('button', {name:'Sign out'}).click();
      await expect(page.locator('input[type=password]')).toBeVisible();
      await page.close();
    }
    console.log('Private HTTPS inventory, reload and logout passed on mobile and desktop.');
  } finally {
    await browser.close();
  }
}
proxy.listen(443, '127.0.0.1', () => run().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
}).finally(() => proxy.close()));
