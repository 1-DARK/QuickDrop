'use strict'
const $ = s => document.querySelector(s)
const form = $('form'), message = $('p[role="status"]'), note = $('section textarea')

function setupTheme() {
  const toggle = $('#appearance'), options = $('#themes')
  if (!toggle || !options) return // An older cached shell may not have a picker.
  const system = matchMedia('(prefers-color-scheme: dark)')
  const buttons = options.querySelectorAll('button[data-mode]')
  let preference = 'system'
  try {
    const saved = localStorage.getItem('appearance')
    if (saved === 'light' || saved === 'dark') preference = saved
  } catch { /* Storage can be blocked in private browsing. */ }
  function apply() {
    document.documentElement.dataset.theme = preference === 'system'
      ? (system.matches ? 'dark' : 'light') : preference
    for (const button of buttons) {
      button.setAttribute('aria-pressed', String(button.dataset.mode === preference))
    }
    toggle.setAttribute('aria-label', `Choose theme, currently ${preference}`)
  }
  function expand(open) {
    options.hidden = !open
    toggle.setAttribute('aria-expanded', String(open))
    if (!open) toggle.focus({ preventScroll: true })
  }
  toggle.hidden = false
  toggle.onclick = () => expand(options.hidden)
  for (const button of buttons) {
    button.onclick = () => {
      preference = button.dataset.mode
      try { localStorage.setItem('appearance', preference) } catch { /* Session only. */ }
      apply()
      expand(false)
    }
  }
  document.addEventListener('keydown', event => {
    if (!options.hidden && event.key === 'Escape') expand(false)
  })
  system.addEventListener('change', apply)
  apply()
}
setupTheme()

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
  for (const media of list.querySelectorAll('video,audio')) {
    media.pause()
    URL.revokeObjectURL(media.src)
    media.removeAttribute('src')
    media.load()
  }
  for (const a of list.querySelectorAll('a')) URL.revokeObjectURL(a.href)
  list.replaceChildren()
  list.hidden = true
}

// Keep non-image downloads opaque; type only local media previews and OS attachments.
const shareTypes = {
  jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', webp: 'image/webp',
  gif: 'image/gif', heic: 'image/heic', heif: 'image/heif', pdf: 'application/pdf',
  txt: 'text/plain', csv: 'text/csv', md: 'text/markdown',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
  zip: 'application/zip', rar: 'application/vnd.rar', apk: 'application/vnd.android.package-archive',
  exe: 'application/vnd.microsoft.portable-executable', mp4: 'video/mp4', mov: 'video/quicktime',
  m4v: 'video/x-m4v', webm: 'video/webm', mkv: 'video/x-matroska', avi: 'video/x-msvideo',
  mp3: 'audio/mpeg', wav: 'audio/wav', m4a: 'audio/mp4', aac: 'audio/aac',
  flac: 'audio/flac', ogg: 'audio/ogg', opus: 'audio/ogg'
}

function addFileShare(link, blob) {
  const name = link.download, type = shareTypes[name.split('.').pop()]
  const group = document.createElement('div')
  group.className = 'file-share'
  group.setAttribute('role', 'group')
  group.setAttribute('aria-label', `Share ${name}`)
  const status = document.createElement('small')
  status.setAttribute('role', 'status')
  const hint = 'Select the app in your phone’s share menu. Options vary by file.'
  status.textContent = hint
  const fallback = {
    WhatsApp: 'Download the file, then use Attach → Document in WhatsApp.',
    Email: 'Download the file and attach it in your mail app. Attachment size limits apply.',
    X: 'X accepts supported photos, GIFs and videos, not arbitrary files. Download compatible media and add it to a post.'
  }
  for (const [app, help] of Object.entries(fallback)) {
    const button = document.createElement('button')
    button.type = 'button'
    const icon = $(`#${app.toLowerCase()} svg`)
    if (icon) button.append(icon.cloneNode(true))
    button.append(app)
    button.setAttribute('aria-label', `Share ${name} via ${app} using the phone share menu`)
    button.onclick = async () => {
      if (exited) return
      try {
        // Web Share cannot preselect an app. Never forward a one-use URL or OTP.
        const payload = {files: [new File([blob], name, {type})]}
        if (!navigator.share || !navigator.canShare?.(payload)) {
          status.textContent = help
          return
        }
        status.textContent = `Choose ${app === 'Email' ? 'your mail app' : app} in the share menu. ${help}`
        for (const b of group.querySelectorAll('button')) b.disabled = true
        await navigator.share(payload)
        status.textContent = hint
      } catch (error) {
        status.textContent = error.name === 'AbortError' ? hint : help
      } finally {
        for (const b of group.querySelectorAll('button')) b.disabled = false
      }
    }
    group.append(button)
  }
  group.append(status)
  link.after(group)
}

// Index is the wire ID in src-tauri/src/files.rs. Only types 2–4 get inline previews.
const extensions = ['', '', 'jpeg', 'png', 'webp', 'pdf', 'txt', 'csv', 'md', 'docx', 'xlsx', 'pptx',
  'gif', 'heic', 'heif', 'zip', 'rar', 'apk', 'exe', 'mp4', 'mov', 'm4v', 'webm', 'mkv', 'avi',
  'mp3', 'wav', 'm4a', 'aac', 'flac', 'ogg', 'opus']

// <names> Keep identical to files::clean_name in src-tauri/src/files.rs. Tests run
// src-tauri/tests/fixtures/filenames.json against both.
const unsafeName = /[\u0000-\u001f\u007f-\u009f\u061c\u180e\u200b-\u200f\u2028-\u202e\u2060-\u2064\u2066-\u206f\ufeff\ufff9-\ufffb]|[\u{e0000}-\u{e007f}]/gu
const lowerAscii = text => text.replace(/[A-Z]/g, c => c.toLowerCase())
function cleanName(raw, ext) {
  const aliases = ext === 'jpg' || ext === 'jpeg' ? ['jpg', 'jpeg'] : [ext]
  const known = new Set([...extensions.filter(Boolean), 'jpg', 'jpeg'])
  let name = String(raw).split(/[\\/]/).pop().replace(unsafeName, '').replace(/[<>:"|?*]/g, '_')
  name = name.trim().replace(/^\.+/, '').replace(/[. ]+$/, '')
  let stem = name, suffix = ext
  const dot = name.lastIndexOf('.')
  if (dot >= 0) {
    const tail = name.slice(dot + 1), low = lowerAscii(tail)
    if (aliases.includes(low)) { stem = name.slice(0, dot); suffix = tail }
    else if (known.has(low)) stem = name.slice(0, dot)
  }
  stem = Array.from(stem.replace(/[. ]+$/, '').trimStart())
  while (new TextEncoder().encode(stem.join('')).length + 1 + suffix.length > 120) stem.pop()
  stem = stem.join('').replace(/[. ]+$/, '')
  if (!stem) return null
  let candidate = `${stem}.${suffix}`
  if (/^(con|aux|nul|prn|com[0-9]|lpt[0-9])$/i.test(candidate.split('.')[0].trimEnd())) candidate = '_' + candidate
  return candidate
}
// </names>

const chunkSize = 2 * 1048576
let exited = false
function fileLimit(kind) {
  if (kind <= 4 || (kind >= 12 && kind <= 14)) return 50
  if (kind >= 6 && kind <= 8) return 25
  if (kind >= 15 && kind <= 18) return 500
  if ((kind >= 19 && kind <= 24) || kind === 32) return 1000
  return 100
}
function progress(done, total, started) {
  const bar = $('progress')
  if (bar) { bar.hidden = false; bar.max = total; bar.value = done }
  const speed = done / Math.max(0.001, (performance.now() - started) / 1000)
  message.textContent = `${Math.floor(done * 100 / total)}% · ${(speed / 1e6).toFixed(2)} MB/s · ${Math.ceil((total - done) / speed)}s remaining`
}
// Leave headroom for LAN preflights under the server's connection budget.
async function pace(previous) {
  const delay = previous + 220 - performance.now()
  if (delay > 0) await new Promise(resolve => setTimeout(resolve, delay))
  if (exited) throw Error()
  return performance.now()
}
async function receiveParts(target, manifest, sender, phone, named) {
  if (!manifest.length || (!named && (manifest.length % 5 || manifest.length > 250)) || manifest.length > 6500) throw Error()
  const entries = []
  let total = 0
  const view = new DataView(manifest.buffer, manifest.byteOffset, manifest.length)
  for (let i = 0; i < manifest.length;) {
    if (i + 5 > manifest.length || entries.length >= 50) throw Error()
    const kind = manifest[i], size = view.getUint32(i + 1)
    if (!extensions[kind] || !size) throw Error()
    let name = null
    i += 5
    if (named) {
      // u8 length, then a UTF-8 name. Zero means no name; never trust it blindly.
      const length = manifest[i++]
      if (i + length > manifest.length) throw Error()
      if (length) name = cleanName(new TextDecoder('utf-8', {fatal: true}).decode(manifest.subarray(i, i + length)), extensions[kind])
      i += length
    }
    total += size
    entries.push({kind, size, name})
  }
  if (total > (target.relay ? 1e8 : 1e9)) throw Error()
  const started = performance.now(), blobs = []
  let done = 0, last = started, receipt
  $('#title').textContent = 'Receiving files…'
  for (const {kind, size} of entries) {
    const chunks = []
    for (let remaining = size; remaining > 0;) {
      last = await pace(last)
      const query = new Uint8Array(5), nonce = nacl.randomBytes(24)
      query[0] = 0x17
      new DataView(query.buffer).setUint32(1, done)
      const res = await request(target.base + '/part', new Blob([nonce, nacl.box(query, nonce, sender, phone.secretKey)]), 90000)
      if (!res.ok || exited) throw Error()
      const packet = new Uint8Array(await res.arrayBuffer())
      if (packet.length <= 77 || packet.length > chunkSize + 77) throw Error()
      const block = nacl.box.open(packet.subarray(24), packet.subarray(0, 24), sender, phone.secretKey)
      try {
        if (!block || block[0] !== 0x18 || new DataView(block.buffer, block.byteOffset + 1, 4).getUint32(0) !== done) throw Error()
        const bytes = block.subarray(37)
        if (!bytes.length || bytes.length > remaining) throw Error()
        chunks.push(new Blob([bytes]))
        remaining -= bytes.length
        done += bytes.length
        if (done === total) receipt = block.slice(5, 37)
        progress(done, total, started)
      } finally { block?.fill(0) }
    }
    blobs.push(new Blob(chunks, {type: kind <= 4 ? `image/${extensions[kind]}` : 'application/octet-stream'}))
  }
  if (exited) throw Error()
  const plain = new Uint8Array(entries.length * 5)
  entries.forEach(({kind, size}, index) => {
    plain[index * 5] = kind
    new DataView(plain.buffer).setUint32(index * 5 + 1, size)
  })
  await displayFiles(plain, blobs, entries.map(entry => entry.name))
  return receipt
}

function fileSize(bytes) {
  if (bytes < 1000) return `${bytes} B`
  if (bytes < 1e6) return `${Math.ceil(bytes / 1000)} KB`
  return `${(bytes / 1e6).toFixed(2)} MB`
}

function icon(id) {
  const ns = 'http://www.w3.org/2000/svg'
  const svg = document.createElementNS(ns, 'svg'), use = document.createElementNS(ns, 'use')
  svg.setAttribute('aria-hidden', 'true')
  use.setAttribute('href', '#' + id)
  svg.append(use)
  return svg
}

function fileInfo(name, ext, size) {
  const row = document.createElement('div'), badge = document.createElement('span')
  const label = document.createElement('div'), title = document.createElement('b'), info = document.createElement('small')
  row.className = 'row'
  badge.className = 'badge'
  badge.append(icon('file'))
  title.textContent = name
  info.textContent = `${ext.toUpperCase()} · ${fileSize(size)}`
  label.append(title, info)
  row.append(badge, label)
  return row
}

// Never embed active documents. Read only a small prefix of text, on demand.
function addPreview(card, blob, ext) {
  const type = shareTypes[ext]
  if (type.startsWith('text/')) {
    const details = document.createElement('details'), summary = document.createElement('summary')
    summary.textContent = blob.size > 4096 ? 'Preview first 4 KB' : 'Preview text'
    details.append(summary)
    details.ontoggle = async () => {
      if (!details.open || details.querySelector('pre')) return
      const pre = document.createElement('pre')
      details.append(pre)
      try { pre.textContent = await blob.slice(0, 4096).text() }
      catch { pre.textContent = 'Preview unavailable. Download to view.' }
    }
    card.append(details)
  } else if (/^(audio|video)\//.test(type)) {
    const media = document.createElement(type.split('/')[0])
    if (!media.canPlayType(type)) return
    media.controls = true
    media.playsInline = true
    media.preload = 'none'
    media.onerror = () => { media.hidden = true }
    media.src = URL.createObjectURL(blob.slice(0, blob.size, type))
    card.append(media)
  }
}

async function displayFiles(data, blobs = null, names = []) {
  const list = $('#files')
  let count = 0
  try {
    while (data.length) {
      const kind = data[0], ext = extensions[kind]
      if (!ext || data.length < 5 || ++count > 50) throw Error()
      const size = new DataView(data.buffer, data.byteOffset + 1, 4).getUint32(0)
      if (!size || (blobs ? blobs[count - 1]?.size !== size : size > data.length - 5)) throw Error()
      const photo = kind <= 4
      const blob = blobs ? blobs[count - 1] : new Blob([data.subarray(5, 5 + size)], { type: photo ? `image/${ext}` : 'application/octet-stream' })
      data = data.subarray(blobs ? 5 : 5 + size)
      const card = document.createElement('article'), a = document.createElement('a')
      const action = document.createElement('span')
      a.download = names[count - 1] || `QuickDrop-${count}.${ext}`
      a.setAttribute('aria-label', `Download ${a.download}`)
      action.className = 'action'
      action.append(icon('download'), 'Download')
      a.append(action)
      card.append(fileInfo(a.download, ext, size))
      list.append(card)
      addPreview(card, blob, ext)
      a.href = URL.createObjectURL(blob)
      card.append(a)
      addFileShare(a, blob)
      if (photo && (!blobs || size <= chunkSize)) {
        const img = new Image()
        img.alt = `Photo ${count}`
        a.prepend(img)
        img.src = a.href
        await img.decode()
        if (exited) throw Error()
      }
    }
    if (!count) throw Error()
    $('#title').textContent = count === 1 ? 'Your file' : `${count} files`
    message.textContent = 'Save files before leaving. Only open trusted files. Archives and installers can contain harmful software.'
    list.hidden = false
  } catch (error) { clearFiles(); throw error }
}

async function display(kind, data) {
  if (kind === 5 && data.length <= 10 * 1048576 + 250) return displayFiles(data)
  if (kind === 1) {
    note.value = new TextDecoder('utf-8', { fatal: true }).decode(data)
    const size = $('#note-size')
    if (size) {
      const count = Array.from(note.value).length
      size.textContent = `${count.toLocaleString()} ${count === 1 ? 'character' : 'characters'}`
    }
    $('#title').textContent = 'Your note'
    $('section').hidden = false
    return
  }
  const type = { 2: 'image/jpeg', 3: 'image/png', 4: 'image/webp' }[kind]
  if (!type) throw Error()
  const blob = new Blob([data], { type })
  const url = URL.createObjectURL(blob)
  $('img').src = url
  try { await $('img').decode() } catch (error) { URL.revokeObjectURL(url); throw error }
  if (exited) { URL.revokeObjectURL(url); return }
  const link = $('#photo a')
  link.href = url
  const ext = type.split('/')[1].replace('jpeg', 'jpg')
  link.download = 'QuickDrop.' + ext
  $('#photo').prepend(fileInfo(link.download, ext, blob.size))
  addFileShare(link, blob)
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
  let phone, clear, credential, receipt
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
    // ?n=1 only says this page understands original names. Older desktops ignore it.
    const res = await request(target.base + '/claim?n=1', body, 90000)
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
    if (!clear || exited) throw Error()
    if (target.v2 && (clear[0] === 0x16 || clear[0] === 0x19)) {
      receipt = await receiveParts(target, clear.subarray(1), sender, phone, clear[0] === 0x19)
    } else {
      if (target.v2 && clear.length < 34) throw Error()
      await display(target.v2 ? clear[0] - 0x10 : clear[0], clear.subarray(target.v2 ? 33 : 1))
    }
    // Never resend a claim. Confirm only after authentication and decoding.
    if (target.v2) {
      const ack = await request(target.base + '/receipt', receipt || clear.subarray(1, 33), 8000).catch(() => null)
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
    receipt?.fill(0)
    if ($('progress')) $('progress').hidden = true
    clear?.fill(0)
    delete form.dataset.busy
  }
}

function prepareUpload(target) {
  const text = $('#phone-note'), picker = $('#phone-files'), send = $('#send'), remove = $('#remove-files')
  const folder = $('#phone-folder'), chooseFolder = $('#choose-folder')
  const types = new Map([['jpg', 1]])
  extensions.forEach((ext, id) => { if (ext) types.set(ext, id <= 4 ? 1 : id) })
  picker.accept = Array.from(types.keys(), ext => '.' + ext).join(',')
  const kind = f => types.get(f.name.match(/\.([^.]+)$/)?.[1].toLowerCase())
  const isFolder = () => !!folder?.files.length
  const selection = () => Array.from(isFolder() ? folder.files : picker.files)
  function clearSelection() {
    picker.value = ''
    if (folder) folder.value = ''
  }
  if (folder && 'webkitdirectory' in folder) {
    $('#folder-choice').hidden = false
    chooseFolder.onclick = () => folder.click()
    folder.onchange = () => { if (isFolder()) picker.value = ''; validate() }
  }
  if ($('#formats')) $('#formats').textContent = Array.from(types.keys()).join(', ').toUpperCase()
  $('#title').textContent = 'Send to computer'
  $('#upload').hidden = false
  function validate() {
    const files = selection()
    const size = files.reduce((n, f) => n + f.size, 0)
    // Stored ZIP: two headers per entry, two UTF-8 paths and an end record.
    const overhead = isFolder() && files.length <= 50
      ? files.reduce((n, file) => n + 92 + 2 * new TextEncoder().encode(file.webkitRelativePath).length, 22) : 0
    const tooLarge = !isFolder() && files.find(file => file.size > fileLimit(kind(file)) * 1e6)
    const invalid = files.length > 50 || size + overhead > 1e9 || !!tooLarge || files.some(f => !f.size || !(isFolder() ? f.webkitRelativePath : kind(f)))
    remove.hidden = !files.length
    if ($('#name-choice')) {
      $('#name-choice').hidden = !files.length
      $('#name-hint').textContent = isFolder()
        ? 'The ZIP is named after the folder. The computer will see that name. If off, it is QuickDrop-1.zip.'
        : 'The computer will see the names. If off, files are saved as QuickDrop-1, QuickDrop-2…'
    }
    text.disabled = !!files.length
    picker.disabled = !!text.value.trim() || !target.token
    send.disabled = !target.token || invalid || (!files.length && !text.value.trim())
    if (chooseFolder) chooseFolder.disabled = picker.disabled
    $('#phone-summary').textContent = files.length
      ? `${files.length} selected · ${fileSize(size)}` + (!invalid ? '\n' + files.map(f => f.webkitRelativePath || f.name).join('\n') : '')
      : 'Up to 50 files · 1 GB total'
    message.textContent = tooLarge ? `This file type has a ${fileLimit(kind(tooLarge))} MB limit.` : invalid ? 'Choose 1–50 supported, non-empty files up to 1 GB total, including ZIP overhead.' : ''
  }
  picker.onchange = () => { if (folder && picker.files.length) folder.value = ''; validate() }
  text.oninput = validate
  remove.onclick = () => { clearSelection(); validate() }
  validate()
  window.addEventListener('pagehide', () => {
    target.token = ''; send.disabled = true
    clearSelection()
    $('#phone-summary').textContent = ''
  }, { once:true })
  send.onclick = async () => {
    validate()
    if (send.disabled || !target.token) return
    send.disabled = text.disabled = picker.disabled = remove.disabled = true
    if ($('#keep-names')) $('#keep-names').disabled = true
    if (chooseFolder) chooseFolder.disabled = true
    const files = selection()
    message.textContent = 'Encrypting…'
    let phone, clear, notice = ''
    try {
      const desktop = Uint8Array.from(atob(target.key.replace(/-/g, '+').replace(/_/g, '/') + '='), c => c.charCodeAt(0))
      phone = nacl.box.keyPair()
      async function postPart(type, parts) {
        clear = new Uint8Array(await new Blob([new Uint8Array([0x21]), target.token, new Uint8Array([type]), ...parts]).arrayBuffer())
        if (!target.token || exited) throw Error()
        const nonce = nacl.randomBytes(24)
        const cipher = nacl.box(clear, nonce, desktop, phone.secretKey)
        clear.fill(0)
        const res = await request(target.base + '/upload', new Blob([phone.publicKey, nonce, cipher]), 90000)
        if (res.status === 422) return false
        if (!res.ok || res.headers.get('content-length') !== '65') throw Error()
        const reply = new Uint8Array(await res.arrayBuffer())
        if (reply.length !== 65) throw Error()
        const proof = nacl.box.open(reply.subarray(24), reply.subarray(0, 24), desktop, phone.secretKey)
        if (!proof || proof[0] !== 0x22 || !nacl.verify(proof.subarray(1), nonce)) throw Error()
        return true
      }
      // Names are opt-in. A desktop that predates them rejects the first packet
      // (422) without storing anything, so the same files are sent again unnamed.
      async function deliver(named) {
        const items = files.map(file => isFolder()
          ? {body: new Blob([file.webkitRelativePath, '\0', file]), kind: named ? 32 | 0x80 : 32}
          : {body: named ? new Blob([file.name, '\0', file]) : file, kind: named ? kind(file) | 0x80 : kind(file)})
        const total = items.reduce((n, item) => n + item.body.size, 0)
        message.textContent = 'Sending over Wi-Fi…'
        // Keep existing desktops compatible for selections they already accept.
        const legacyBatch = !named && total <= 10 * 1048576 && items.length <= 10 && items.every(item => item.kind <= 11)
        if (named || (total > chunkSize && !legacyBatch) || isFolder()) {
          const started = performance.now()
          let done = 0, last = started
          for (const {body, kind: type} of items) {
            for (let pos = 0; pos < body.size; pos += chunkSize) {
              const header = new DataView(new ArrayBuffer(13))
              header.setUint32(0, total)
              header.setUint32(4, done)
              header.setUint8(8, type)
              header.setUint32(9, body.size)
              const slice = body.slice(pos, pos + chunkSize)
              last = await pace(last)
              if (!await postPart(3, [header, slice])) return {accepted: false, first: done === 0}
              done += slice.size
              progress(done, total, started)
            }
          }
          return {accepted: true}
        }
        const parts = []
        for (const {body, kind: type} of items) {
          const header = new DataView(new ArrayBuffer(5))
          header.setUint8(0, type)
          header.setUint32(1, body.size)
          parts.push(header, body)
        }
        return {accepted: await postPart(files.length ? 2 : 1, files.length ? parts : [text.value])}
      }
      const keepNames = !!files.length && !!$('#keep-names')?.checked
      let result = await deliver(keepNames)
      if (keepNames && !result.accepted && result.first) {
        result = await deliver(false)
        if (result.accepted) notice = ' The computer couldn’t keep the original names, so it saved generic ones. Update QuickDrop on it to keep names.'
      }
      const accepted = result.accepted
      if (!accepted) {
        remove.disabled = false
        if ($('#keep-names')) $('#keep-names').disabled = false
        clearSelection()
        validate()
        message.textContent = 'Nothing sent. Check file formats, folder names and ZIP size, and make sure the desktop app is up to date.'
        return
      }
      target.token = text.value = ''
      clearSelection()
      $('#phone-summary').textContent = ''
      $('#upload').hidden = true
      $('#title').textContent = 'Received by computer'
      message.textContent = 'Review it on the computer within 15 minutes. Nothing was saved automatically.' + notice
    } catch {
      target.token = ''
      text.disabled = false
      $('#title').textContent = 'Delivery not confirmed'
      message.textContent = 'Check the computer first. If needed, scan a new code on the same Wi-Fi and allow local network access.'
    } finally {
      if ($('progress')) $('progress').hidden = true
      phone?.secretKey.fill(0)
      clear?.fill(0)
    }
  }
}

window.addEventListener('pagehide', () => {
  exited = true
  if ($('#upload')) $('#phone-note').value = $('#phone-files').value = ''
  clearFiles()
  note.value = $('#code').value = ''
  if ($('img').src) URL.revokeObjectURL($('img').src)
  $('img').removeAttribute('src')
  $('#photo a').removeAttribute('href')
  $('#photo .file-share')?.remove()
  $('#photo .row')?.remove()
  if ($('#note-size')) $('#note-size').textContent = ''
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
