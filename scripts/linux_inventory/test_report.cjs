// Exercise the real offline snapshot without sending host data to a browser service.
const assert = require('node:assert/strict');
const {pathToFileURL} = require('node:url');
const {chromium} = require(require.resolve('playwright', {paths:[__dirname + '/../../frontend']}));

(async () => {
  const browser = await chromium.launch({channel: 'chrome'});
  try {
    for (const width of [375, 1440]) {
      const page = await browser.newPage({viewport:{width, height:860}, offline:true});
      page.setDefaultTimeout(5000);
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('request', req => {if (!req.url().startsWith('file:')) errors.push('external request');});
      await page.goto(pathToFileURL(process.argv[2]).href);
      const snapshot = JSON.parse(await page.locator('#sample').textContent());
      for (const [key, part] of Object.entries(snapshot.sections)) {
        if (!Array.isArray(part.data)) continue;
        await page.getByRole('button', {name:new RegExp('^'+key+' ', 'i')}).click();
        assert.equal(await page.locator('tbody tr').count(), part.data.length);
        assert.ok(await page.evaluate(()=>document.body.scrollWidth <= innerWidth));
        if (part.data.length) {
          await page.getByRole('searchbox').fill(String(part.data[0][0]));
          assert.ok(await page.locator('tbody tr').count() > 0);
          await page.getByRole('searchbox').fill('no_such_row_7cc413f9');
          assert.equal(await page.locator('tbody tr').count(), 0);
        }
      }
      assert.deepEqual(errors, []);
      await page.close();
      console.log(width, 'px: offline tables, search and layout passed');
    }
  } finally {
    await browser.close();
  }
})().catch(e => {console.error(e.message);process.exitCode=1;});
