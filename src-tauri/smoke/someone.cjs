// Opt-in live test. Only the Rust test's generated file is transferred.
const { chromium } = require('playwright-core')
const assert = require('node:assert/strict')
const fs = require('node:fs')
let phase = 'opening the hosted receiver'
;(async () => {
  const [url, code, size] = fs.readFileSync(0, 'utf8').trim().split(' ')
  const viewer = 'https://1-dark.github.io/QuickDrop/receive/'
  assert(url.startsWith(viewer + '#v2.'))
  const [, host, path] = new URL(url).hash.split('.')
  const base = `https://${host}.trycloudflare.com/${path}/`
  const browser = await chromium.launch({ channel: 'chrome' })
  try {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, serviceWorkers: 'block' })
    page.setDefaultTimeout(45000)
    const posts = []
    page.on('request', req => {
      if (req.method() === 'POST' && req.url().startsWith(base)) posts.push(req.url().slice(base.length))
    })
    await page.goto(url)
    await page.waitForSelector('#code:visible')
    assert(page.url() === viewer)
    const submit = async otp => {
      await page.fill('#code', otp)
      await page.click('form button')
    }
    phase = 'checking the incorrect OTP response'
    await submit(code === '000000' ? '111111' : '000000')
    await page.getByText('Incorrect code. 1 attempt left.').waitFor()
    phase = 'receiving the encrypted file'
    const start = Date.now()
    await submit(code)
    await page.waitForSelector('#files a:visible')
    await page.waitForFunction(() => !document.querySelector('form').dataset.busy)
    phase = 'checking the receipt and file contents'
    // A current receiver adds ?n=1 to say it understands original names.
    assert.deepEqual(posts.map(post => post.replace(/\?n=1$/, '')), ['claim', 'claim', 'part', 'part', 'receipt'])
    const [download] = await Promise.all([page.waitForEvent('download'), page.click('#files a')])
    assert.equal(download.suggestedFilename(), 'QuickDrop-1.txt')
    assert(fs.readFileSync(await download.path()).equals(Buffer.alloc(Number(size), 'k')))
    console.log(`Chrome verified wrong OTP, correct OTP, ${size} bytes and receipt; ${Date.now()-start} ms from submitting correct code`)
  } finally { await browser.close() }
})().catch(() => {
  // Playwright errors may include the full URL. Do not log them.
  console.error('Live browser check failed while ' + phase)
  process.exitCode = 1
})
