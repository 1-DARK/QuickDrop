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

window.__TAURI__.app.getVersion().then(version => {
  $('#app-version').textContent = `v${version}`
  $('#installed-version').textContent = `Installed version: QuickDrop v${version}`
  $('#app-version').hidden = $('#installed-version').hidden = false
}).catch(() => console.warn('Could not read the installed QuickDrop version.'))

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
  const label = { photo: 'Photo', text: 'Note', files: 'Files', file: 'File' }[ticket.dataset.kind]
  $('#ticket h2').textContent = state === 'delivered' ? `${label} delivered` : 'Sharing stopped'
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
    const lan = !recipient && url.startsWith('https://1-dark.github.io/QuickDrop/receive/#lan.')
    $('#lan-tip').hidden = !lan
    if (lan) title = 'Scan to receive over Wi-Fi'
    $('#local-tip').hidden = recipient || lan
    $('#ticket strong').hidden = recipient || lan
    $('#link').value = recipient ? url : ''
    $('#copy-link').textContent = 'Copy link'
    $('#reveal').textContent = 'Show OTP'
    $('#scan-tip').textContent = recipient ? 'Send the link or QR. Give the OTP separately.' : lan ? 'Use the same Wi-Fi and a compatible browser such as Chrome on Android.' : 'Use your phone’s camera on the same Wi-Fi.'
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
const selection = $('#selection')
const types = new Map(Object.entries({ jpg:1, jpeg:1, png:1, webp:1, pdf:5, txt:6, csv:7, md:8, docx:9, xlsx:10, pptx:11 }))
let selected = []
function photoError(message) {
  $('#error p').textContent = String(message)
  $('#error').showModal()
}
$('#choose').onclick = () => fileInput.click()
fileInput.onchange = () => chooseFiles(Array.from(fileInput.files))
function fileDrag(e) { return Array.from(e.dataTransfer?.types || []).includes('Files') }
window.addEventListener('dragover', e => {
  if (!fileDrag(e)) return
  e.preventDefault()
  const allowed = !installing && !$('#choose').disabled && !$('dialog[open]')
  e.dataTransfer.dropEffect = allowed ? 'copy' : 'none'
  document.body.classList.toggle('dropping', allowed)
})
window.addEventListener('dragleave', e => { if (!e.relatedTarget) document.body.classList.remove('dropping') })
window.addEventListener('drop', e => {
  document.body.classList.remove('dropping')
  if (!fileDrag(e)) return
  e.preventDefault()
  if (Array.from(e.dataTransfer.items).some(i => i.webkitGetAsEntry?.()?.isDirectory)) {
    if (!$('dialog[open]')) photoError('Drop individual files, not folders.')
    return
  }
  chooseFiles(Array.from(e.dataTransfer.files))
})
async function chooseFiles(files) {
  fileInput.value = ''
  if (!files.length || installing || $('#choose').disabled || $('dialog[open]')) return
  if (offline) return photoError('Offline QR is for text only. Select Myself or Someone to share files.')
  const total = files.reduce((n, f) => n + f.size, 0)
  if (files.length > 10 || files.some(f => !f.size) || total > 10 * 1048576) return photoError('Choose 1–10 non-empty files, up to 10 MiB in total.')
  const items = files.map(file => ({ file, kind: types.get(file.name.match(/\.([^.]+)$/)?.[1].toLowerCase()) }))
  if (items.some(i => !i.kind)) return photoError('Supported: JPEG, PNG, WebP, PDF, TXT, CSV, Markdown, DOCX, XLSX and PPTX.')
  selected = items
  const photos = items.filter(i => i.kind === 1).length
  $('#filename').textContent = `${files.length} ${files.length === 1 ? 'file' : 'files'} · ${Math.ceil(total / 1024)} KiB`
  $('#privacy').textContent = [photos ? 'Photo metadata is removed.' : '', photos < files.length ? 'Documents are sent unchanged and can contain private metadata.' : '', 'Original filenames stay here.'].filter(Boolean).join(' ')
  sendPhoto.disabled = true
  preview.showModal()
  try {
    await Promise.all(items.map(async ({file, kind}) => {
      const row = document.createElement('div')
      row.textContent = file.name
      selection.append(row)
      if (kind === 1) {
        const img = new Image()
        row.prepend(img)
        img.src = URL.createObjectURL(file)
        await img.decode()
      }
    }))
    if (preview.open && selected === items) sendPhoto.disabled = false
  } catch {
    if (preview.open && selected === items) {
      preview.close()
      photoError('A photo could not be opened. Nothing was shared.')
    }
  }
}
preview.onclose = () => {
  for (const img of selection.querySelectorAll('img')) URL.revokeObjectURL(img.src)
  selection.replaceChildren()
  selected = []
  fileInput.value = ''
  $('#filename').textContent = ''
}
sendPhoto.onclick = async () => {
  const items = selected
  const kind = items.length > 1 ? 'files' : items[0].kind === 1 ? 'photo' : 'file'
  sendPhoto.disabled = true
  let bytes
  try {
    const parts = []
    for (const { file, kind } of items) {
      const header = new Uint8Array(5)
      header[0] = kind
      new DataView(header.buffer).setUint32(1, file.size)
      parts.push(header, file)
    }
    bytes = await new Blob(parts).arrayBuffer()
    if (!preview.open || items !== selected) return
    if (recipient && !await confirmInternet()) {
      sendPhoto.disabled = false
      return
    }
    sharing = recipient
    const result = await invoke('share_files', bytes, { headers: { 'x-quickdrop-recipient': recipient ? 'other' : 'self' } })
    if (!preview.open || (recipient && !internet.open)) {
      sendPhoto.disabled = false
      return invoke('cancel')
    }
    endConnect()
    preview.close()
    showTicket(result, `Scan for ${kind}`, kind)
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
