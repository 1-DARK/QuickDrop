const $ = selector => document.querySelector(selector)
const invoke = window.__TAURI__.core.invoke
const editor = $('textarea')
const save = $('#save')
const ticket = $('#ticket')
let poll
let offline = false
const direct = $('#direct')
direct.onclose = () => $('#direct img').removeAttribute('src')
function selectMode(value) {
  offline = value
  $('#network').setAttribute('aria-pressed', String(!value))
  $('#offline').setAttribute('aria-pressed', String(value))
  update()
}
$('#network').onclick = () => selectMode(false)
$('#offline').onclick = () => selectMode(true)
function update() {
  const size = new TextEncoder().encode(editor.value).length
  $('#hint').textContent = offline ? size + ' / 512 bytes' : 'Same trusted Wi-Fi'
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
  editor.select()
  if (!document.execCommand('delete')) editor.value = ''
  update()
}
$('#help').onclick = () => $('#info').showModal()
document.querySelectorAll('.close').forEach(button => {
  button.onclick = () => button.closest('dialog').close()
})
ticket.onclose = () => {
  clearInterval(poll)
  invoke('cancel')
  $('#ticket img').removeAttribute('src')
  $('#ticket strong').textContent = ''
  editor.focus()
}
async function refresh() {
  const [state, seconds] = await invoke('status')
  if (state === 'waiting') {
    $('#timer').textContent = 'Single use · Expires in ' + Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0')
    return
  }
  clearInterval(poll)
  $('#ticket section').hidden = true
  $('#ticket h2').textContent = state === 'opened' ? (ticket.dataset.kind === 'photo' ? 'Photo claimed' : 'Note opened') : 'Sharing stopped'
  $('#timer').textContent = {
    opened: 'The code has been used and is now inactive.',
    expired: 'Time’s up. Save again for a new code.',
    locked: 'Too many incorrect attempts. Save again for a new code.'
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
    showTicket(await invoke('share', { note }), fromClipboard ? 'Scan for clipboard text' : 'Scan to open', 'text')
  } catch (error) {
    $('#error p').textContent = String(error)
    $('#error').showModal()
  } finally {
    clipboard.disabled = false
    editor.readOnly = false
    update()
  }
}
document.onkeydown = event => {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
    event.preventDefault()
    if (!$('dialog[open]')) save.click()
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
    $('#url').textContent = url
    $('#ticket img').src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(qr)
    $('#ticket strong').textContent = code
    $('#ticket section').hidden = false
    $('#ticket h2').textContent = title
    $('#timer').textContent = 'Single use · Expires in 5:00'
    ticket.showModal()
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
}
sendPhoto.onclick = async () => {
  const file = fileInput.files[0]
  sendPhoto.disabled = true
  try {
    const bytes = await file.arrayBuffer()
    if (!preview.open) return
    const result = await invoke('share_photo', bytes)
    if (!preview.open) return invoke('cancel')
    preview.close()
    showTicket(result, 'Scan for photo', 'photo')
  } catch (error) {
    if (preview.open) {
      preview.close()
      photoError(error)
    }
  }
}
