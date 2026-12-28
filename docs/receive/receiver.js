'use strict'
const $ = s => document.querySelector(s)
const form = $('form'), message = $('p'), note = $('textarea')

function destination() {
  const local = $('meta[name="local-key"]').content
  const hash = location.hash.slice(1)
  history.replaceState(null, '', location.pathname)
  if (location.protocol !== 'https:' && location.hostname !== '127.0.0.1') throw Error()
  if (local) {
    // The v1 desktop on the receiver branch serves its local test page at /.
    // v2 always uses a random path; a fragment cannot downgrade the protocol.
    const v2 = location.pathname !== '/'
    const scan = /^v([12])\.([\w-]{43})\.([a-f0-9]{32})$/.exec(hash)
    if (hash && (scan?.[2] !== local || scan[1] !== (v2 ? '2' : '1'))) throw Error()
    return { base: location.pathname.replace(/\/$/, ''), key: local, token: scan?.[3], v2 }
  }
  // Keep the existing v0.1.4 receiver protocol working during upgrades.
  const remote = /^v([12])\.([a-z0-9-]{1,63})\.([a-f0-9]{32})\.([\w-]{43})$/.exec(hash)
  if (location.protocol !== 'https:' || !remote) throw Error()
  return { base: `https://${remote[2]}.trycloudflare.com/${remote[3]}`, key: remote[4], v2: remote[1] === '2', relay: true }
}

function request(url, body, timeout) {
  return fetch(url, {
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

async function display(kind, data) {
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
    message.textContent = 'Could not retrieve or verify this transfer. Ask the sender to share again.'
  } finally {
    phone?.secretKey.fill(0)
    credential?.fill(0)
    clear?.fill(0)
    delete form.dataset.busy
  }
}

window.addEventListener('pagehide', () => {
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
