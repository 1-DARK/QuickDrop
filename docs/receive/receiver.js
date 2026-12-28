'use strict'
const $ = s => document.querySelector(s)
const form = $('form'), message = $('p'), note = $('textarea')

function destination() {
  const local = $('meta[name="local-key"]').content
  const hash = location.hash.slice(1)
  history.replaceState(null, '', location.pathname)
  if (location.protocol !== 'https:' && location.hostname !== '127.0.0.1') throw Error()
  if (local) {
    // Only the desktop declares its protocol. Neither path nor fragment selects it.
    const v2 = $('meta[name="local-key"]').dataset.protocol === '2'
    const scan = /^v([12])\.([\w-]{43})\.([a-f0-9]{32})$/.exec(hash)
    if (hash && (scan?.[2] !== local || scan[1] !== (v2 ? '2' : '1'))) throw Error()
    return { base: location.pathname.replace(/\/$/, ''), key: local, token: scan?.[3], v2 }
  }
  if (hash.startsWith('lan.')) {
    // Accept only a canonical private IPv4 and generated path, never arbitrary URLs.
    const match = /^lan\.(\d{1,3}(?:\.\d{1,3}){3}):(\d{1,5})\/([a-f0-9]{16})\.([\w-]{43})(?:\.([a-f0-9]{32}))?$/.exec(hash)
    if (!match || location.origin !== 'https://1-dark.github.io') throw Error()
    const [, ip, port, path, key, token] = match
    const octets = ip.split('.').map(Number)
    const [a,b] = octets
    if (octets.join('.') !== ip || octets.some(n => n > 255) || Number(port) < 1024 || Number(port) > 65535 ||
        !(a === 10 || (a === 172 && b >= 16 && b < 32) || (a === 192 && b === 168))) throw Error()
    return { base: `http://${ip}:${port}/${path}`, key, token, v2: true, lan: true }
  }
  // Keep the existing v0.1.4 receiver protocol working during upgrades.
  const remote = /^v([12])\.([a-z0-9-]{1,63})\.([a-f0-9]{32})\.([\w-]{43})$/.exec(hash)
  if (location.protocol !== 'https:' || !remote) throw Error()
  return { base: `https://${remote[2]}.trycloudflare.com/${remote[3]}`, key: remote[4], v2: remote[1] === '2', relay: true }
}

function request(url, body, timeout) {
  return fetch(url, {
    ...(url.startsWith('http://') ? { targetAddressSpace: 'local' } : {}),
    method: body ? 'POST' : 'GET', body, credentials: 'omit', redirect: 'error',
    referrerPolicy: 'no-referrer', cache: 'no-store', signal: AbortSignal.timeout(timeout)
  })
}

async function ready(target) {
  if (!target.v2 || !target.relay) return true
  for (let i = 0; i < 4; i++) {
    try {
      if ((await request(target.base + '/ready', null, 4000)).status === 204) return true
    } catch { /* The tunnel's DNS record may not be visible here yet. */ }
    await new Promise(resolve => setTimeout(resolve, 1000 * (i + 1)))
  }
  return false
}

function clearFiles() {
  const list = $('#files')
  for (const a of list.querySelectorAll('a')) URL.revokeObjectURL(a.href)
  list.replaceChildren()
  list.hidden = true
}

async function displayFiles(data) {
  const list = $('#files')
  const extensions = ['', '', 'jpeg', 'png', 'webp', 'pdf', 'txt', 'csv', 'md', 'docx', 'xlsx', 'pptx']
  let count = 0
  try {
    while (data.length) {
      const kind = data[0], ext = extensions[kind]
      if (!ext || data.length < 5 || ++count > 10) throw Error()
      const size = new DataView(data.buffer, data.byteOffset + 1, 4).getUint32(0)
      if (!size || size > data.length - 5) throw Error()
      const photo = kind <= 4
      const blob = new Blob([data.subarray(5, 5 + size)], { type: photo ? `image/${ext}` : 'application/octet-stream' })
      data = data.subarray(5 + size)
      const a = document.createElement('a')
      a.href = URL.createObjectURL(blob)
      a.download = `QuickDrop-${count}.${ext}`
      a.textContent = `Download ${count} · ${ext.toUpperCase()} · ${Math.ceil(size / 1024)} KiB`
      a.style.cssText = 'display:block;margin:18px 0;padding:14px;background:#08765b;color:white;border-radius:12px'
      list.append(a)
      if (photo) {
        const img = new Image()
        img.alt = `Photo ${count}`
        img.style.cssText = 'display:block;width:100%;max-height:35vh;object-fit:contain;margin-bottom:10px'
        a.prepend(img)
        img.src = a.href
        await img.decode()
      }
    }
    if (!count) throw Error()
    $('#title').textContent = count === 1 ? 'Your file' : `${count} files`
    message.textContent = 'Save each file before leaving. Only open documents from someone you trust.'
    list.hidden = false
  } catch (error) { clearFiles(); throw error }
}

async function display(kind, data) {
  if (kind === 5 && data.length <= 10 * 1048576 + 50) return displayFiles(data)
  if (kind === 1) {
    note.value = new TextDecoder('utf-8', { fatal: true }).decode(data)
    $('#title').textContent = 'Your note'
    $('section').hidden = false
    return
  }
  const type = { 2: 'image/jpeg', 3: 'image/png', 4: 'image/webp' }[kind]
  if (!type) throw Error()
  const url = URL.createObjectURL(new Blob([data], { type }))
  $('img').src = url
  try { await $('img').decode() } catch (error) { URL.revokeObjectURL(url); throw error }
  $('a').href = url
  $('a').download = 'QuickDrop.' + type.split('/')[1].replace('jpeg', 'jpg')
  $('#title').textContent = 'Your photo'
  $('#photo').hidden = false
  message.textContent = 'You can also press and hold the photo to save it.'
}

async function openTransfer(target, code) {
  if (form.dataset.busy) return
  form.dataset.busy = 'yes'
  form.hidden = true
  $('#code').value = ''
  $('#title').textContent = 'Opening…'
  message.textContent = ''
  let phone, clear, credential
  try {
    if (!await ready(target)) {
      $('#title').textContent = 'Connection not ready'
      message.textContent = 'No code was submitted. Wait a moment and try again.'
      form.hidden = false
      return
    }
    const sender = Uint8Array.from(atob(target.key.replace(/-/g, '+').replace(/_/g, '/') + '='), c => c.charCodeAt(0))
    phone = nacl.box.keyPair()
    const nonce = nacl.randomBytes(nacl.box.nonceLength)
    credential = new TextEncoder().encode('\0' + code)
    code = ''
    const claim = nacl.box(credential, nonce, sender, phone.secretKey)
    credential.fill(0)
    const body = new Uint8Array([...phone.publicKey, ...nonce, ...claim])
    const res = await request(target.base + '/claim', body, 90000)
    if (res.status === 403) {
      form.hidden = false
      $('#title').textContent = 'Check your code'
      $('#code').focus()
      message.textContent = 'Incorrect code. 1 attempt left.'
      return
    }
    if (res.status === 410) {
      $('#title').textContent = 'Transfer closed'
      message.textContent = 'This transfer is no longer available. Ask the sender to share again.'
      return
    }
    if (!res.ok) throw Error()
    const packet = new Uint8Array(await res.arrayBuffer())
    clear = nacl.box.open(packet.subarray(24), packet.subarray(0, 24), sender, phone.secretKey)
    if (!clear || (target.v2 && clear.length < 34)) throw Error()
    await display(target.v2 ? clear[0] - 0x10 : clear[0], clear.subarray(target.v2 ? 33 : 1))
    // Never resend a claim. Confirm only after authentication and decoding.
    if (target.v2) {
      const ack = await request(target.base + '/receipt', clear.subarray(1, 33), 8000).catch(() => null)
      if (ack?.status !== 204) message.textContent = 'Received, but the sender could not be notified.'
    }
  } catch {
    $('#title').textContent = 'Transfer unavailable'
    message.textContent = target.lan
      ? 'Use the same Wi-Fi, allow local network access in a compatible browser such as Chrome, and scan a fresh code. If blocked, use direct HTTPS or choose Someone on the desktop.'
      : 'Could not retrieve or verify this transfer. Ask the sender to share again.'
  } finally {
    phone?.secretKey.fill(0)
    credential?.fill(0)
    clear?.fill(0)
    delete form.dataset.busy
  }
}

window.addEventListener('pagehide', () => {
  clearFiles()
  note.value = $('#code').value = ''
  if ($('img').src) URL.revokeObjectURL($('img').src)
  $('img').removeAttribute('src')
  $('a').removeAttribute('href')
  $('section').hidden = $('#photo').hidden = true
})
$('#copy').onclick = async () => {
  note.focus(); note.select(); note.setSelectionRange(0, note.value.length)
  try {
    if (navigator.clipboard) await navigator.clipboard.writeText(note.value)
    else if (!document.execCommand('copy')) throw Error()
    message.textContent = 'Copied!'
  } catch { message.textContent = 'Use Copy in the selection menu.' }
}

try {
  if (location.origin === 'https://1-dark.github.io' && location.pathname === '/QuickDrop/receive/' && 'serviceWorker' in navigator) {
    navigator.serviceWorker.register('./offline.js', { scope: './' }).catch(() => {})
  }
  const target = destination()
  if (!window.nacl || !window.crypto?.getRandomValues) throw Error()
  form.onsubmit = e => { e.preventDefault(); openTransfer(target, $('#code').value) }
  if (target.token) {
    openTransfer(target, target.token)
    delete target.token
  } else {
    $('#title').textContent = 'Enter your code'
    form.hidden = false
  }
} catch {
  $('#title').textContent = 'Cannot open transfer'
  message.textContent = 'Use the full QuickDrop link in a current browser.'
}
