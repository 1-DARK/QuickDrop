// Only the hosted shell is simulated. Chrome talks to the real Rust LAN API.
const { chromium } = require('playwright-core')
const assert = require('node:assert/strict')
const path = require('node:path')
;(async () => {
  const browser = await chromium.launch({ channel: 'chrome' })
  try {
    const url = process.env.SAMPLE_QR
    const viewer = 'https://1-dark.github.io/QuickDrop/receive/'
    const upload = url.startsWith(viewer + '#send.lan.')
    const prefix = viewer + (upload ? '#send.lan.' : '#lan.')
    assert(url.startsWith(prefix))
    const base = 'http://' + url.slice(prefix.length).split(/\.[\w-]{43}\./)[0]
    const ctx = await browser.newContext()
    await ctx.grantPermissions(['local-network-access'], { origin: new URL(viewer).origin })
    const page = await ctx.newPage()
    page.setDefaultTimeout(15000)
    assert.equal((await ctx.request.get(base)).status(), 404)
    const actions = []
    await ctx.route('**/*', route => {
      const req = route.request()
      if (req.url().startsWith(viewer)) {
        const file = req.url().slice(viewer.length) || 'index.html'
        assert(['index.html','receiver.js','offline.js','nacl-fast.min.js'].includes(file))
        return route.fulfill({ path: path.join(__dirname,'../../docs/receive',file) })
      }
      if (!req.url().startsWith(base + '/')) return route.abort()
      assert(!req.headers().referer)
      if (req.method() === 'POST') {
        assert(!req.postDataBuffer().includes('QuickDrop private sample'))
        assert(!req.postDataBuffer().includes(url.split('.').pop()))
        actions.push(req.url().slice(base.length))
      }
      return route.continue()
    })
    await page.goto(url)
    if (upload) {
      await page.waitForSelector('#upload:not([hidden])')
      assert.equal(page.url(), viewer)
      await page.setInputFiles('#phone-files', [
        { name:'sample.png', mimeType:'image/png', buffer:require('node:fs').readFileSync(path.join(__dirname,'../tests/fixtures/alpha.png')) },
        { name:'sample.txt', mimeType:'text/plain', buffer:Buffer.from('QuickDrop private sample') }
      ])
      assert.deepEqual(actions, [])
      await page.click('#send')
      await page.waitForSelector('text=Received by computer')
      await page.waitForSelector('p[role="status"]:visible')
      assert.match(await page.textContent('p[role="status"]'), /Nothing was saved automatically/)
      assert.deepEqual(actions, ['/upload'])
      console.log('Encrypted LAN files received; phone verified the acknowledgement')
      return
    }
    await page.waitForSelector('section:not([hidden])')
    assert.equal(page.url(), viewer)
    assert.equal(await page.inputValue('textarea'), 'LAN test 🍃')
    await page.waitForFunction(() => !document.querySelector('form').dataset.busy)
    assert.deepEqual(actions, ['/claim?n=1','/receipt'])
    console.log('LAN QR decrypted and acknowledged; no local HTML or referrer')
  } finally { await browser.close() }
})().catch(e => { console.error(e.message.split('Call log:')[0]); process.exitCode = 1 })
