'use strict'
const $ = s => document.querySelector(s)
const form = $('form'), message = $('p'), note = $('textarea')

function destination() {
  const local = $('meta[name="local-key"]').content
  const hash = location.hash.slice(1)
  history.replaceState(null, '', location.pathname)
  if (local) {
    // A Wi-Fi scan carries the sender public key and a one-time token.
    // Manual entry gets the public key from the local page instead.
    const scan = /^v1\.([\w-]{43})\.([a-f0-9]{32})$/.exec(hash)
    if (hash && scan?.[1] !== local) throw Error()
    return { url: location.pathname.replace(/\/$/, '') + '/claim', key: local, token: scan?.[2] }
  }
  // The separate HTTPS viewer never loads code from the relay or accepts
  // arbitrary URLs. The fragment is not sent to the viewer host.
  const remote = /^v1\.([a-z0-9-]{1,63})\.([a-f0-9]{32})\.([\w-]{43})$/.exec(hash)
  if (location.protocol !== 'https:' || !remote) throw Error()
  return { url: `https://${remote[1]}.trycloudflare.com/${remote[2]}/claim`, key: remote[3] }
}

async function openTransfer(target, code) {
  if (form.dataset.busy) return
  form.dataset.busy = 'yes'
  form.hidden = true
  $('#code').value = ''
  $('#title').textContent = 'Opening…'
  message.textContent = ''
  let phone
  try {
    const sender = Uint8Array.from(atob(target.key.replace(/-/g, '+').replace(/_/g, '/') + '='), c => c.charCodeAt(0))
    phone = nacl.box.keyPair()
    const nonce = nacl.randomBytes(nacl.box.nonceLength)
    const claim = nacl.box(new TextEncoder().encode('\0' + code), nonce, sender, phone.secretKey)
    const body = new Uint8Array([...phone.publicKey, ...nonce, ...claim])
    const res = await fetch(target.url, {
      method: 'POST', body, credentials: 'omit', redirect: 'error',
      referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(90000)
    })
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
    const clear = nacl.box.open(packet.subarray(24), packet.subarray(0, 24), sender, phone.secretKey)
    if (!clear) throw Error()
    const data = clear.subarray(1)
    if (clear[0] === 1) {
      note.value = new TextDecoder('utf-8', { fatal: true }).decode(data)
      $('#title').textContent = 'Your note'
      $('section').hidden = false
      return
    }
    const type = { 2: 'image/jpeg', 3: 'image/png', 4: 'image/webp' }[clear[0]]
    if (!type) throw Error()
    const url = URL.createObjectURL(new Blob([data], { type }))
    $('img').src = url
    $('a').href = url
    $('a').download = 'QuickDrop.' + type.split('/')[1].replace('jpeg', 'jpg')
    $('#title').textContent = 'Your photo'
    $('#photo').hidden = false
    message.textContent = 'You can also press and hold the photo to save it.'
  } catch {
    $('#title').textContent = 'Transfer unavailable'
    message.textContent = 'Could not retrieve or verify this transfer. Ask the sender to share again.'
  } finally {
    phone?.secretKey.fill(0)
    delete form.dataset.busy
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
  const target = destination()
  if (!window.nacl || !window.crypto?.getRandomValues) throw Error()
  form.onsubmit = e => { e.preventDefault(); openTransfer(target, $('#code').value) }
  if (target.token) openTransfer(target, target.token)
  else {
    $('#title').textContent = 'Enter your code'
    form.hidden = false
  }
} catch {
  $('#title').textContent = 'Cannot open transfer'
  message.textContent = 'Use the full QuickDrop link in a current browser.'
}
