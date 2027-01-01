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
let debUpdate = false
const confirmUpdate = $('#confirm-update')
let installing = false
const checkButton = $('#check-update')
const checkStatus = $('#check-status')
const helpUpdate = $('#help-update')
let updateRequest
async function checkUpdate(skipVersion, manual = false) {
  if (installing || confirmUpdate.open) return
  if (manual) {
    checkButton.disabled = true
    checkStatus.textContent = 'Checking for updates…'
    helpUpdate.hidden = true
  }
  try {
    updateRequest ??= invoke('check_update').finally(() => { updateRequest = null })
    const update = await updateRequest
    if (installing || confirmUpdate.open) return
    if (!update) {
      if (manual) checkStatus.textContent = 'QuickDrop is up to date.'
      $('#update').hidden = helpUpdate.hidden = true
      return
    }
    const {version, deb} = update
    if (!manual && (version === dismissedVersion || version === skipVersion)) return
    const message = `QuickDrop v${version} is available.`
    availableVersion = version
    debUpdate = deb
    $('#download-update').hidden = false
    $('#dismiss-update').textContent = 'Later'
    helpUpdate.textContent = $('#download-update').textContent = deb ? 'Download update' : 'Update now'
    $('#update-message').textContent = message
    $('#update').hidden = false
    if (manual) {
      dismissedVersion = undefined
      checkStatus.textContent = message
      helpUpdate.hidden = false
    }
  } catch (error) {
    if (manual) checkStatus.textContent = String(error)
  } finally {
    if (manual) checkButton.disabled = false
  }
}
checkButton.onclick = () => checkUpdate(undefined, true)
helpUpdate.onclick = () => {
  $('#info').close()
  $('#download-update').click()
}
$('#dismiss-update').onclick = () => {
  dismissedVersion = availableVersion
  $('#update').hidden = true
}
$('#download-update').onclick = () => {
  $('#update-title').textContent = `${debUpdate ? 'Download' : 'Install'} QuickDrop v${availableVersion}?`
  if (debUpdate) {
    $('#confirm-update p').textContent = 'QuickDrop will verify the .deb, save it in Downloads and open Ubuntu’s installer. Installation requires your approval. Save your draft before restarting QuickDrop.'
    $('#install-update').textContent = 'Download .deb'
  }
  confirmUpdate.showModal()
}
$('#install-update').onclick = async () => {
  installing = true
  confirmUpdate.close()
  $('main').inert = true
  $('#download-update').disabled = $('#dismiss-update').disabled = true
  $('#update-message').textContent = 'Downloading and verifying update…'
  try {
    const message = await invoke('install_update', { version: availableVersion })
    $('#update-message').textContent = message
    $('#download-update').hidden = true
    $('#dismiss-update').textContent = 'Done'
    dismissedVersion = availableVersion
  } catch (error) {
    $('#update-message').textContent = String(error)
    $('#download-update').textContent = 'Retry'
  } finally {
    installing = false
    $('main').inert = false
    $('#download-update').disabled = $('#dismiss-update').disabled = false
    if (!$('#download-update').hidden) checkUpdate(availableVersion)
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
      const started = performance.now()
      const timer = setInterval(async () => {
        const status = await invoke('status').catch(() => null)
        if (!internet.open || !connect.disabled || !status) return
        const seconds = Math.floor((performance.now() - started) / 1000)
        const phase = {retrying: 'Trying a new address…', waiting_for_dns: 'Waiting for DNS…'}[status[0]] || 'Connecting…'
        connect.textContent = `${phase} ${seconds}s`
      }, 1000)
      internet.addEventListener('close', () => clearInterval(timer), {once:true})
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
$('#help').onclick = () => {
  if (!checkButton.disabled) {
    checkStatus.textContent = ''
    helpUpdate.hidden = true
  }
  $('#info').showModal()
}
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
function transferProgress(bar, [done, total, ms]) {
  bar.hidden = false
  bar.max = total
  bar.value = done
  const speed = done / Math.max(0.001, ms / 1000)
  return `${Math.floor(100 * done / total)}% · ${(speed / 1e6).toFixed(2)} MB/s · ${speed ? Math.ceil((total - done) / speed) + 's remaining' : 'Starting…'}`
}
async function refresh() {
  const [state, seconds, attempts, progress] = await invoke('status')
  $('#send-progress').hidden = !progress
  if (state === 'waiting') {
    const tries = attempts === 1 ? '1 try left' : `${attempts} tries left`
    const counter = ticket.dataset.scanOnly === 'true' ? '' : `${tries} · `
    $('#timer').textContent = `Single use · ${counter}Expires in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
    return
  }
  $('#ticket section').hidden = true
  clearTicket()
  if (state === 'claimed') {
    $('#ticket h2').textContent = progress ? 'Sending files' : 'Transfer claimed'
    $('#timer').textContent = progress ? transferProgress($('#send-progress'), progress) : 'Waiting for the receiving browser to confirm delivery…'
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
$('#retry-note').onclick = () => {
  $('#error').close()
  shareText(false)
}
$('#error').onclose = () => { $('#retry-note').hidden = true }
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
    const [note, clipboardChange] = fromClipboard ? await invoke('clipboard_text') : [editor.value, null]
    if (useOffline) {
      const image = await invoke('offline_qr', { note })
      $('#direct img').src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(image)
      direct.showModal()
      return
    }
    if (sendOther && !await confirmInternet()) return
    sharing = sendOther
    const result = await invoke('share', { note, recipient:sendOther, clipboardChange })
    if (sendOther && !internet.open) { sharing = false; return invoke('cancel') }
    endConnect()
    showTicket(result, fromClipboard ? 'Scan for clipboard text' : 'Scan to open', 'text')
  } catch (error) {
    if (sharing && !internet.open) { sharing = false; return }
    endConnect()
    $('#retry-note').hidden = !sendOther || fromClipboard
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
    ticket.dataset.scanOnly = String(lan)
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
    $('#send-progress').hidden = true
    $('#timer').textContent = 'Single use · Expires in 15:00'
    ticket.showModal()
    refresh()
    poll = setInterval(refresh, 1000)
}

const fileInput = $('#file')
const preview = $('#preview')
const sendPhoto = $('#send-photo')
const selection = $('#selection')
// Keep wire IDs in sync with src-tauri/src/files.rs and the browser receiver.
const types = new Map(Object.entries({ jpg:1, jpeg:1, png:1, webp:1, pdf:5, txt:6, csv:7, md:8, docx:9, xlsx:10, pptx:11,
  gif:12, heic:13, heif:14, zip:15, rar:16, apk:17, exe:18, mp4:19, mov:20, m4v:21, webm:22, mkv:23, avi:24,
  mp3:25, wav:26, m4a:27, aac:28, flac:29, ogg:30, opus:31 }))
fileInput.accept = Array.from(types.keys(), ext => '.' + ext).join(',')
const folderInput = $('#folder')
$('#choose-folder').hidden = !('webkitdirectory' in folderInput)
$('#choose-folder').onclick = () => { if (!$('#choose').disabled) folderInput.click() }
folderInput.onchange = () => {
  const files = Array.from(folderInput.files)
  folderInput.value = ''
  chooseFiles(files, files.map(file => file.webkitRelativePath))
}
let selected = []
let describePrivacy = () => {}
$('#keep-names').onchange = () => describePrivacy()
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
async function dropFolder(root) {
  const files = [], paths = []
  async function visit(entry, path) {
    if (path.length > 1024 || files.length >= 50) throw Error()
    if (entry.isFile) {
      files.push(await new Promise((resolve, reject) => entry.file(resolve, reject)))
      paths.push(path)
      return
    }
    const reader = entry.createReader()
    while (true) {
      const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject))
      if (!batch.length) break
      for (const child of batch) await visit(child, path + '/' + child.name)
    }
  }
  try {
    await visit(root, root.name)
    if (!files.length) throw Error()
    chooseFiles(files, paths)
  } catch {
    if (!$('dialog[open]')) photoError('Choose a readable folder with 1–50 files.')
  }
}
window.addEventListener('drop', e => {
  document.body.classList.remove('dropping')
  if (!fileDrag(e)) return
  e.preventDefault()
  if (installing || $('#choose').disabled || $('dialog[open]')) return
  const entries = Array.from(e.dataTransfer.items, item => item.webkitGetAsEntry?.())
  const folder = entries.find(entry => entry?.isDirectory)
  if (folder) {
    if (entries.length !== 1) return photoError('Drop one folder at a time, without other files.')
    return dropFolder(folder)
  }
  chooseFiles(Array.from(e.dataTransfer.files))
})
async function chooseFiles(files, paths = null) {
  fileInput.value = ''
  if (!files.length || installing || $('#choose').disabled || $('dialog[open]')) return
  if (offline) return photoError('Offline QR is for text only. Select Myself or Someone to share files.')
  const total = files.reduce((n, f) => n + f.size, 0)
  const overhead = paths && files.length <= 50 ? paths.reduce((n, path) => n + 92 + 2 * new TextEncoder().encode(path).length, 22) : 0
  if (files.length > 50 || files.some(f => !f.size) || total + overhead > (recipient ? 1e8 : 1e9)) return photoError(`Choose 1–50 non-empty files up to ${recipient ? '100 MB online' : '1 GB on Wi-Fi'}, including ZIP overhead.`)
  const items = files.map((file, index) => {
    const name = paths ? paths[index] : file.name
    const kind = paths ? 32 : types.get(name.match(/\.([^.]+)$/)?.[1].toLowerCase())
    if (paths) file = file.withPath ? file.withPath(name) : new Blob([name, '\0', file])
    return { file, name, kind }
  })
  if (items.some(i => !i.kind)) return photoError('Supported: ' + Array.from(types.keys()).join(', ').toUpperCase())
  for (const {file, kind, name} of items) {
    const mb = fileLimit(kind)
    if (file.size > mb * 1e6) return photoError(`${name} exceeds the ${mb} MB limit for this type.`)
  }
  selected = items
  const photos = items.filter(i => i.kind === 1).length
  $('#keep-names').checked = false
  $('#keep-hint').textContent = paths
    ? 'The ZIP is named after the folder, and the recipient can see that name. If off, it is QuickDrop-1.zip.'
    : 'The recipient can see the names. If off, files are named QuickDrop-1, QuickDrop-2… Unsafe characters are removed either way.'
  $('#filename').textContent = `${files.length} ${files.length === 1 ? 'file' : 'files'} · ${Math.ceil(total / 1024)} KiB`
  describePrivacy = () => {
    const names = $('#keep-names').checked
    $('#privacy').textContent = paths
      ? 'This ZIP includes relative folder and file names, original contents and metadata. Check the list for private files. Empty directories are omitted.'
      : [photos ? 'JPEG, PNG and WebP metadata is removed.' : '', photos < files.length ? 'Other files are sent unchanged, including metadata.' : '', names ? 'Original file names are shared with the recipient.' : 'Original file names stay here.'].filter(Boolean).join(' ')
  }
  describePrivacy()
  sendPhoto.disabled = true
  preview.showModal()
  try {
    await Promise.all(items.map(async ({file, kind, name}) => {
      const row = document.createElement('div')
      row.textContent = name
      selection.append(row)
      if (kind === 1 && file instanceof Blob && total <= 10 * 1048576) {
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
  $('#prepare-progress').hidden = true
  sendPhoto.textContent = recipient ? 'Continue to internet share' : 'Share over Wi-Fi'
  $('#photo-route').textContent = recipient ? 'This transfer uses the internet.' : 'Use trusted Wi-Fi.'
  for (const img of selection.querySelectorAll('img')) URL.revokeObjectURL(img.src)
  selection.replaceChildren()
  selected = []
  $('#keep-names').checked = false
  fileInput.value = ''
  $('#filename').textContent = ''
}
function fileLimit(kind) {
  if (kind === 1 || (kind >= 12 && kind <= 14)) return 50
  if (kind >= 6 && kind <= 8) return 25
  if (kind >= 15 && kind <= 18) return 500
  if ((kind >= 19 && kind <= 24) || kind === 32) return 1000
  return 100
}
// Named files are staged like folder entries: `name\0` leads the first slice, and the
// type byte carries 0x80. The desktop cleans the name; it never trusts this one.
const withName = (file, name) => file.withPath ? file.withPath(name) : new Blob([name, '\0', file])
const nameBytes = ({ kind, name }) => kind === 32 ? 0 : new TextEncoder().encode(name).length + 1
async function stageFiles(items, total, options, named) {
  const chunk = 2 * 1048576, started = performance.now()
  let offset = 0
  for (const item of items) {
    const file = named && item.kind !== 32 ? withName(item.file, item.name.split('/').pop()) : item.file
    const kind = named ? item.kind | 0x80 : item.kind
    for (let pos = 0; pos < file.size; pos += chunk) {
      const header = new DataView(new ArrayBuffer(13))
      header.setUint32(0, total)
      header.setUint32(4, offset)
      header.setUint8(8, kind)
      header.setUint32(9, file.size)
      const bytes = await new Blob([header, await file.slice(pos, pos + chunk)]).arrayBuffer()
      try {
        if (!preview.open || items !== selected) return
        await invoke('stage_files', bytes, options)
      } finally { new Uint8Array(bytes).fill(0) }
      if (!preview.open || items !== selected) return
      offset += Math.min(chunk, file.size - pos)
      $('#photo-route').textContent = 'Preparing · ' + transferProgress($('#prepare-progress'), [offset, total, performance.now() - started])
    }
  }
}
sendPhoto.onclick = async () => {
  const items = selected
  const kind = items.length > 1 ? 'files' : items[0].kind === 1 ? 'photo' : 'file'
  sendPhoto.disabled = true
  let bytes
  try {
    const named = $('#keep-names').checked
    const total = items.reduce((n, item) => n + item.file.size + (named ? nameBytes(item) : 0), 0)
    const options = { headers: { 'x-quickdrop-recipient': recipient ? 'other' : 'self' } }
    if (named || total > 2 * 1048576 || items[0].kind === 32 || !(items[0].file instanceof Blob)) {
      await stageFiles(items, total, options, named)
      bytes = new ArrayBuffer(0)
    } else {
      const parts = []
      for (const { file, kind } of items) {
        const header = new Uint8Array(5)
        header[0] = kind
        new DataView(header.buffer).setUint32(1, file.size)
        parts.push(header, file)
      }
      bytes = await new Blob(parts).arrayBuffer()
    }
    if (!preview.open || items !== selected) return invoke('cancel')
    if (recipient && !await confirmInternet()) {
      await invoke('cancel')
      $('#prepare-progress').hidden = true
      $('#photo-route').textContent = 'This transfer uses the internet.'
      sendPhoto.disabled = false
      return
    }
    sharing = recipient
    const result = await invoke('share_files', bytes, options)
    if (!preview.open || (recipient && !internet.open)) {
      sendPhoto.disabled = false
      return invoke('cancel')
    }
    endConnect()
    preview.close()
    showTicket(result, `Scan for ${kind}`, kind)
  } catch (error) {
    await invoke('cancel')
    if (sharing && !internet.open) {
      sendPhoto.disabled = false
      sharing = false
      return
    }
    endConnect()
    if (preview.open && recipient && selected === items) {
      $('#prepare-progress').hidden = true
      $('#photo-route').textContent = String(error)
      sendPhoto.textContent = 'Retry internet share'
      sendPhoto.disabled = false
    } else if (preview.open) {
      preview.close()
      photoError(error)
    }
  } finally {
    if (bytes?.byteLength) new Uint8Array(bytes).fill(0)
  }
}
