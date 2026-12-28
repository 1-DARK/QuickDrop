const $ = selector => document.querySelector(selector)
const invoke = window.__TAURI__.core.invoke
const editor = $('textarea')
const save = $('#save')
const ticket = $('#ticket')
let poll
let offline = false
let recipient = false
const internet = $('#internet')
const connect = $('#connect')
let sharing = false

let dismissedVersion
let availableVersion
const confirmUpdate = $('#confirm-update')
let installing = false
async function checkUpdate(skipVersion) {
  if (installing) return
  const version = await invoke('check_update').catch(() => null)
  if (!version || version === dismissedVersion || version === skipVersion || installing || confirmUpdate.open) return
  availableVersion = version
  $('#download-update').textContent = 'Update now'
  $('#update-message').textContent = `QuickDrop ${version} is available.`
  $('#update').hidden = false
}
$('#dismiss-update').onclick = () => {
  dismissedVersion = availableVersion
  $('#update').hidden = true
}
$('#download-update').onclick = () => {
  $('#update-title').textContent = `Install QuickDrop ${availableVersion}?`
  confirmUpdate.showModal()
}
$('#install-update').onclick = async () => {
  installing = true
  confirmUpdate.close()
  $('main').inert = true
  $('#download-update').disabled = $('#dismiss-update').disabled = true
  $('#update-message').textContent = 'Downloading and verifying update…'
  try {
    await invoke('install_update', { version: availableVersion })
  } catch (error) {
    installing = false
    $('main').inert = false
    $('#download-update').disabled = $('#dismiss-update').disabled = false
    $('#update-message').textContent = String(error)
    $('#download-update').textContent = 'Retry'
    checkUpdate(availableVersion)
  }
}
checkUpdate()
setInterval(checkUpdate, 6 * 60 * 60 * 1000)

function confirmInternet() {
  connect.disabled = false
  connect.textContent = 'Create internet link'
  internet.showModal()
  return new Promise(resolve => {
    connect.onclick = () => {
      connect.disabled = true
      connect.textContent = 'Connecting…'
      resolve(true)
    }
    internet.onclose = () => {
      if (sharing) invoke('cancel')
      resolve(false)
    }
  })
}
function endConnect() {
  sharing = false
  internet.onclose = null
  internet.close()
}
$('#copy-link').onclick = () => {
  $('#link').select()
  $('#copy-link').textContent = document.execCommand('copy') ? 'Copied' : 'Copy manually'
}
$('#reveal').onclick = () => {
  const code = $('#ticket strong')
  code.hidden = !code.hidden
  $('#reveal').textContent = code.hidden ? 'Show OTP' : 'Hide OTP'
}
const direct = $('#direct')
direct.onclose = () => $('#direct img').removeAttribute('src')
function selectMode(value, other = false) {
  recipient = other
  $('#someone').setAttribute('aria-pressed', String(other))
  $('#send-photo').textContent = other ? 'Continue to internet share' : 'Share over Wi-Fi'
  $('#photo-route').textContent = other ? 'This transfer uses the internet.' : 'Use trusted Wi-Fi.'
  offline = value
  $('#network').setAttribute('aria-pressed', String(!value && !other))
  $('#offline').setAttribute('aria-pressed', String(value))
  update()
}
$('#network').onclick = () => selectMode(false)
$('#someone').onclick = () => selectMode(false, true)
$('#offline').onclick = () => selectMode(true)
function update() {
  const size = new TextEncoder().encode(editor.value).length
  $('#hint').textContent = offline ? size + ' / 512 bytes' : recipient ? 'Encrypted · OTP' : 'Same trusted Wi-Fi'
  $('#hint').classList.toggle('over', offline && size > 512)
  const length = Array.from(editor.value).length
  const words = (editor.value.match(/\S+/g) || []).length
  $('#words').textContent = words.toLocaleString() + (words === 1 ? ' word' : ' words')
  $('#count').textContent = length.toLocaleString() + (length === 1 ? ' character' : ' characters')
  $('#clear').disabled = !length
  save.disabled = !editor.value.trim()
}
editor.oninput = update
$('#clear').onclick = () => {
  editor.focus()
  // Avoid leaving the previous draft in the editor's undo stack.
  editor.value = ''
  update()
}
$('#help').onclick = () => $('#info').showModal()
document.querySelectorAll('.close').forEach(button => {
  button.onclick = () => button.closest('dialog').close()
})
function clearTicket() {
  $('#ticket img').removeAttribute('src')
  $('#ticket strong').textContent = ''
  $('#link').value = ''
  $('#url').textContent = ''
}
ticket.onclose = () => {
  clearInterval(poll)
  invoke('cancel')
  clearTicket()
  editor.focus()
}
async function refresh() {
  const [state, seconds, attempts] = await invoke('status')
  if (state === 'waiting') {
    const tries = attempts === 1 ? '1 try left' : `${attempts} tries left`
    $('#timer').textContent = `Single use · ${tries} · Expires in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
    return
  }
  $('#ticket section').hidden = true
  clearTicket()
  if (state === 'claimed') {
    $('#ticket h2').textContent = 'Transfer claimed'
    $('#timer').textContent = 'Waiting for the receiving browser to confirm delivery…'
    return
  }
  clearInterval(poll)
  $('#ticket h2').textContent = state === 'delivered' ? (ticket.dataset.kind === 'photo' ? 'Photo delivered' : 'Note delivered') : 'Sharing stopped'
  $('#timer').textContent = {
    delivered: 'The receiving browser confirmed delivery. The link is now inactive.',
    unconfirmed: 'Delivery not confirmed. The link was used. Check with the recipient before sharing again.',
    expired: 'Time’s up. Save again for a new code.',
    locked: 'Two incorrect attempts closed this transfer. Share again for a new code.'
  }[state] || 'Save again for a new code.'
}
const clipboard = $('#clipboard')
const mac = /Mac/.test(navigator.platform)
if (mac) {
  clipboard.hidden = false
  $('#clip-help').hidden = false
  $('#mac-help').hidden = false
  invoke('shortcut_active').then(active => {
    const badge = $('#shortcut')
    badge.hidden = false
    badge.textContent = active ? '⌘⇧D' : 'Shortcut unavailable'
    badge.title = active ? 'Show QuickDrop from any app' : 'Check for another app using ⌘⇧D and restart QuickDrop.'
    if (!active) $('#mac-help').textContent = badge.title
  })
}
save.onclick = () => shareText(false)
clipboard.onclick = () => shareText(true)
async function shareText(fromClipboard) {
  const useOffline = offline
  const sendOther = recipient
  $('#choose').disabled = true
  $('.transfer').inert = true
  clipboard.disabled = true
  save.disabled = true
  editor.readOnly = true
  $('#clear').disabled = true
  try {
    const note = fromClipboard ? await invoke('clipboard_text') : editor.value
    if (useOffline) {
      const image = await invoke('offline_qr', { note })
      $('#direct img').src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(image)
      direct.showModal()
      return
    }
    if (sendOther && !await confirmInternet()) return
    sharing = sendOther
    const result = await invoke('share', { note, recipient:sendOther })
    if (sendOther && !internet.open) { sharing = false; return invoke('cancel') }
    endConnect()
    showTicket(result, fromClipboard ? 'Scan for clipboard text' : 'Scan to open', 'text')
  } catch (error) {
    if (sharing && !internet.open) { sharing = false; return }
    endConnect()
    $('#error p').textContent = String(error)
    $('#error').showModal()
  } finally {
    $('#choose').disabled = false
    $('.transfer').inert = false
    clipboard.disabled = false
    editor.readOnly = false
    update()
  }
}
document.onkeydown = event => {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
    event.preventDefault()
    if (!installing && !$('dialog[open]')) save.click()
  }
}
update()

const modes = document.querySelectorAll('[data-mode]')
const systemDark = matchMedia('(prefers-color-scheme: dark)')
let preference = 'system'
try {
  const saved = localStorage.getItem('appearance')
  if (['dark', 'light'].includes(saved)) preference = saved
} catch {}
function applyAppearance() {
  document.documentElement.dataset.theme = preference === 'system'
    ? (systemDark.matches ? 'dark' : 'light') : preference
  for (const button of modes) {
    button.setAttribute('aria-pressed', String(button.dataset.mode === preference))
  }
}
for (const button of modes) {
  button.onclick = () => {
    preference = button.dataset.mode
    applyAppearance()
    try { localStorage.setItem('appearance', preference) } catch {}
  }
}
systemDark.addEventListener('change', applyAppearance)
applyAppearance()
if (!/Mac/.test(navigator.platform)) $('kbd').textContent = 'Ctrl S'

function showTicket({url, code, qr}, title, kind) {
    ticket.dataset.kind = kind
    ticket.dataset.remote = String(recipient)
    $('#remote').hidden = !recipient
    $('#local-tip').hidden = recipient
    $('#ticket strong').hidden = recipient
    $('#link').value = recipient ? url : ''
    $('#copy-link').textContent = 'Copy link'
    $('#reveal').textContent = 'Show OTP'
    $('#scan-tip').textContent = recipient ? 'Send the link or QR. Give the OTP separately.' : 'Use your phone’s camera on the same Wi-Fi.'
    if (recipient) title = 'Encrypted internet link'
    $('#url').textContent = url
    $('#ticket img').src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(qr)
    $('#ticket strong').textContent = code
    $('#ticket section').hidden = false
    $('#ticket h2').textContent = title
    $('#timer').textContent = 'Single use · Expires in 5:00'
    ticket.showModal()
    refresh()
    poll = setInterval(refresh, 1000)
}

const fileInput = $('#file')
const preview = $('#preview')
const sendPhoto = $('#send-photo')
const selectedImage = $('#preview img')
function photoError(message) {
  $('#error p').textContent = String(message)
  $('#error').showModal()
}
$('#choose').onclick = () => fileInput.click()
fileInput.onchange = async () => {
  const file = fileInput.files[0]
  if (!file) return
  if (!['image/png','image/jpeg','image/webp'].includes(file.type) || file.size > 10 * 1024 * 1024) {
    fileInput.value = ''
    return photoError('Choose a JPEG, PNG or WebP photo up to 10 MiB.')
  }
  $('#filename').textContent = file.name + ' · ' + (file.size / 1048576).toFixed(2) + ' MiB'
  selectedImage.src = URL.createObjectURL(file)
  sendPhoto.disabled = true
  preview.showModal()
  try {
    await selectedImage.decode()
    if (fileInput.files[0] === file) sendPhoto.disabled = false
  } catch {
    if (preview.open && fileInput.files[0] === file) {
      preview.close()
      photoError('This image could not be opened. Choose another photo.')
    }
  }
}
preview.onclose = () => {
  URL.revokeObjectURL(selectedImage.src)
  selectedImage.removeAttribute('src')
  fileInput.value = ''
  $('#filename').textContent = ''
}
sendPhoto.onclick = async () => {
  const file = fileInput.files[0]
  sendPhoto.disabled = true
  let bytes
  try {
    bytes = await file.arrayBuffer()
    if (!preview.open) return
    if (recipient && !await confirmInternet()) {
      sendPhoto.disabled = false
      return
    }
    sharing = recipient
    const result = await invoke('share_photo', bytes, { headers: { 'x-quickdrop-recipient': recipient ? 'other' : 'self' } })
    if (!preview.open || (recipient && !internet.open)) {
      sendPhoto.disabled = false
      return invoke('cancel')
    }
    endConnect()
    preview.close()
    showTicket(result, 'Scan for photo', 'photo')
  } catch (error) {
    if (sharing && !internet.open) {
      sendPhoto.disabled = false
      sharing = false
      return
    }
    endConnect()
    if (preview.open) {
      preview.close()
      photoError(error)
    }
  } finally {
    if (bytes?.byteLength) new Uint8Array(bytes).fill(0)
  }
}
