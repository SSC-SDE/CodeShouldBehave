'use strict';
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs/promises');
const path = require('node:path');
const {chromium} = require(process.argv[2]);
const site = process.argv[3], out = process.argv[4];
const expected = '5f200290d9ce426013eac2363cd14f3b1713708bf2ca5bf75c947c19e1b549cd';
const report = 'c908fdd87490c9788033e6005b3069ba681a9517014bcc0df7b813581ba31347';
const base = 'http://127.0.0.1:18729/';
const sha = data => createHash('sha256').update(data).digest('hex');
(async () => {
  const manifest = await fs.readFile(path.join(site, 'site-manifest.json'));
  assert.equal(sha(manifest), expected);
  for (const entry of JSON.parse(manifest).files) {
    assert.ok(entry.path.split('/').every(val => val && val !== '..' && val !== '.'));
    const file = await fs.readFile(path.join(site, entry.path));
    assert.equal(file.length, entry.bytes);
    assert.equal(sha(file), entry.sha256);
  }
  const service = spawn('/usr/bin/python3', ['-I','-B','-m','http.server','18729','--bind','127.0.0.1','--directory',site], {stdio:['ignore','ignore','ignore']});
  let browser;
  try {
    for (let i=0;i<40;i++) { try { if ((await fetch(base)).ok) break; } catch {} await new Promise(resolve=>setTimeout(resolve,50)); }
    assert.ok((await fetch(base)).ok);
    browser = await chromium.launch({channel:'chrome', chromiumSandbox:true});
    const receipt = {siteManifest:expected, report, browser:browser.version(), viewports:[]};
    for (const [width,height] of [[1440,1000],[390,844]]) {
      const page = await browser.newPage({ viewport:{width,height}, deviceScaleFactor:1, isMobile:width<500, hasTouch:width<500, serviceWorkers:'block' });
      const failures=[], issues=[], requests=[];
      page.on('pageerror', e=>issues.push(e.message));
      page.on('response', r=>{if(r.status()>=400)failures.push([r.status(),new URL(r.url()).pathname]);});
      await page.route('**/*', r=>{
        const url=new URL(r.request().url()); requests.push(url.origin);
        return url.origin === new URL(base).origin ? r.continue() : r.abort();
      });
      await page.goto(base);
      assert.match(await page.title(), /CodeShouldBehave/);
      await page.keyboard.press('Tab');
      assert.equal(await page.evaluate(()=>document.activeElement?.className),'skip-link');
      await page.keyboard.press('Enter');
      assert.equal(new URL(page.url()).hash,'#main');
      await page.screenshot({path:path.join(out,`landing-${width}.png`)});
      const link=page.getByRole('link',{name:'Explore the synthetic PR'});
      await link.focus();
      await page.keyboard.press('Enter');
      await page.waitForURL(url => new URLSearchParams(url.hash.slice(1)).get('bundle')===report);
      await page.locator('#view-overview:not([hidden]), #story-state:not([hidden])').first().waitFor();
      const detailed=page.getByRole('button',{name:'Detailed review',exact:true});
      if (await detailed.isVisible()) await detailed.click();
      const change=page.locator('.changed-file').first();
      await change.waitFor(); await change.click();
      await page.waitForFunction(()=>document.querySelector('#source-proposal code')?.textContent.trim().length>0);
      assert.notEqual(await page.locator('#source-proposal code').textContent(),await page.locator('#source-baseline code').textContent());
      await page.locator('#layout-architecture').click();
      await page.locator('#design-level-hld').click();
      await page.locator('#hld-compare').click();
      await page.waitForFunction(()=>document.querySelectorAll('#hld-diagrams svg').length===2);
      const deep=page.url();
      await page.reload();
      await page.waitForFunction(()=>document.querySelectorAll('#hld-diagrams svg').length===2);
      assert.equal(page.url(),deep);
      assert.equal((await page.context().cookies()).length,0);
      assert.deepEqual(issues,[]); assert.deepEqual(failures,[]);
      assert.ok(requests.every(origin=>origin===new URL(base).origin));
      const geometry=await page.evaluate(()=>({viewport:innerWidth,document:document.documentElement.scrollWidth}));
      assert.equal(geometry.viewport,width);
      assert.ok(geometry.document<=width+1,JSON.stringify(geometry));
      await page.screenshot({path:path.join(out,`overview-${width}.png`)});
      receipt.viewports.push({width,height,geometry,requests:requests.length,keyboardSkip:true,authorizedDeepLink:true,exactSourceComparison:true,hldCompare:true});
      await page.close();
    }
    await fs.writeFile(path.join(out,'acceptance.json'),JSON.stringify(receipt,null,2)+'\n');
    console.log(JSON.stringify(receipt));
  } finally {
    if (browser) await browser.close();
    if (service.exitCode === null) service.kill();
  }
})().catch(error=>{console.error(error);process.exitCode=1;});
