'use strict'
const $ = s => document.querySelector(s)
const form = $('form'), message = $('p[role="status"]'), note = $('section textarea')

function destination() {
  const local = $('meta[name="local-key"]').content
  const upload = location.hash.startsWith('#send.')
  const hash = location.hash.slice(upload ? 6 : 1)
  if (upload && !hash) throw Error()
  history.replaceState(null, '', location.pathname)
  if (location.protocol !== 'https:' && location.hostname !== '127.0.0.1') throw Error()
  if (local) {
    // Only the desktop declares its protocol. Neither path nor fragment selects it.
    const v2 = $('meta[name="local-key"]').dataset.protocol === '2'
    const scan = /^v([12])\.([\w-]{43})\.([a-f0-9]{32})$/.exec(hash)
    if (hash && (scan?.[2] !== local || scan[1] !== (v2 ? '2' : '1'))) throw Error()
    if (upload && (!v2 || !scan)) throw Error()
    return { base: location.pathname.replace(/\/$/, ''), key: local, token: scan?.[3], v2, upload }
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
    if (upload && !token) throw Error()
    return { base: `http://${ip}:${port}/${path}`, key, token, v2: true, lan: true, upload }
  }
  // Keep the existing v0.1.4 receiver protocol working during upgrades.
  const remote = /^v([12])\.([a-z0-9-]{1,63})\.([a-f0-9]{32})\.([\w-]{43})$/.exec(hash)
  if (upload || location.protocol !== 'https:' || !remote) throw Error()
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

function prepareUpload(target) {
  const text = $('#phone-note'), picker = $('#phone-files'), send = $('#send'), remove = $('#remove-files')
  const types = new Map(Object.entries({ jpg:1, jpeg:1, png:1, webp:1, pdf:5, txt:6, csv:7, md:8, docx:9, xlsx:10, pptx:11 }))
  const kind = f => types.get(f.name.match(/\.([^.]+)$/)?.[1].toLowerCase())
  $('#title').textContent = 'Send to computer'
  $('#upload').hidden = false
  function validate() {
    const files = Array.from(picker.files)
    const size = files.reduce((n, f) => n + f.size, 0)
    const invalid = files.length > 10 || size > 10 * 1048576 || files.some(f => !f.size || !kind(f))
    remove.hidden = !files.length
    text.disabled = !!files.length
    picker.disabled = !!text.value.trim() || !target.token
    send.disabled = !target.token || invalid || (!files.length && !text.value.trim())
    $('#phone-summary').textContent = files.length ? `${files.length} selected · ${Math.ceil(size / 1024)} KiB` : 'JPG, PNG, WebP, PDF, TXT, CSV, MD, DOCX, XLSX, PPTX'
    message.textContent = invalid ? 'Choose 1–10 supported, non-empty files up to 10 MiB total. For HEIC, first export to JPEG.' : ''
  }
  picker.onchange = text.oninput = validate
  remove.onclick = () => { picker.value = ''; validate() }
  window.addEventListener('pagehide', () => { target.token = ''; send.disabled = true }, { once:true })
  send.onclick = async () => {
    validate()
    if (send.disabled || !target.token) return
    send.disabled = text.disabled = picker.disabled = remove.disabled = true
    const files = Array.from(picker.files)
    message.textContent = 'Encrypting…'
    let phone, clear
    try {
      const parts = [new Uint8Array([0x21]), target.token, new Uint8Array([files.length ? 2 : 1])]
      if (!files.length) parts.push(text.value)
      for (const file of files) {
        const header = new Uint8Array(5)
        header[0] = kind(file)
        new DataView(header.buffer).setUint32(1, file.size)
        parts.push(header, file)
      }
      clear = new Uint8Array(await new Blob(parts).arrayBuffer())
      if (!target.token) return
      const desktop = Uint8Array.from(atob(target.key.replace(/-/g, '+').replace(/_/g, '/') + '='), c => c.charCodeAt(0))
      phone = nacl.box.keyPair()
      const nonce = nacl.randomBytes(nacl.box.nonceLength)
      const cipher = nacl.box(clear, nonce, desktop, phone.secretKey)
      clear.fill(0)
      message.textContent = 'Sending over Wi-Fi…'
      const res = await request(target.base + '/upload', new Blob([phone.publicKey, nonce, cipher]), 90000)
      if (res.status === 422) {
        remove.disabled = false
        picker.value = ''
        validate()
        message.textContent = 'Nothing sent. Check the file formats and try another selection.'
        return
      }
      if (!res.ok || res.headers.get('content-length') !== '65') throw Error()
      const reply = new Uint8Array(await res.arrayBuffer())
      if (reply.length !== 65) throw Error()
      const proof = nacl.box.open(reply.subarray(24), reply.subarray(0, 24), desktop, phone.secretKey)
      if (!proof || proof[0] !== 0x22 || !nacl.verify(proof.subarray(1), nonce)) throw Error()
      target.token = text.value = picker.value = ''
      $('#phone-summary').textContent = ''
      $('#upload').hidden = true
      $('#title').textContent = 'Received by computer'
      message.textContent = 'Review it on the computer within five minutes. Nothing was saved automatically.'
    } catch {
      target.token = ''
      text.disabled = false
      $('#title').textContent = 'Delivery not confirmed'
      message.textContent = 'Check the computer first. If needed, scan a new code on the same Wi-Fi and allow local network access.'
    } finally {
      phone?.secretKey.fill(0)
      clear?.fill(0)
    }
  }
}

window.addEventListener('pagehide', () => {
  if ($('#upload')) $('#phone-note').value = $('#phone-files').value = ''
  clearFiles()
  note.value = $('#code').value = ''
  if ($('img').src) URL.revokeObjectURL($('img').src)
  $('img').removeAttribute('src')
  $('a').removeAttribute('href')
  $('section').hidden = $('#photo').hidden = true
})
// Build the outgoing URL only on tap. Never include the transfer URL or code.
for (const [id, prefix] of Object.entries({
  whatsapp: 'https://wa.me/?text=',
  email: 'mailto:?body=',
  x: 'https://twitter.com/intent/tweet?text='
})) {
  const button = $('#' + id)
  if (!button) continue // A cached receiver page may predate the share buttons.
  button.onclick = () => {
    if (!note.value || $('section').hidden) return
    const text = id === 'email' ? note.value.replace(/\n/g, '\r\n') : note.value
    const url = prefix + encodeURIComponent(text)
    // Avoid silently truncating long notes in mobile URL handlers.
    if (url.length > 2000) {
      message.textContent = 'This note is too long for a share link. Tap Copy text and paste it into the app.'
      return
    }
    if (id === 'email') location.href = url
    else window.open(url, '_blank', 'noopener,noreferrer')
  }
}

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
  if (target.upload) {
    prepareUpload(target)
  } else if (target.token) {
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
