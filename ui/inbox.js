'use strict'
// This dialog owns the single active transfer while open. Keep received text
// separate from the editor until the user explicitly chooses to append it.
;(() => {
  const dialog = $('#inbox'), receive = $('#receive-phone'), accept = $('#inbox-accept')
  const title = $('#inbox-title'), message = $('#inbox-message'), timer = $('#inbox-time')
  const qr = $('#inbox img'), note = $('#inbox-note'), list = $('#inbox-files')
  const close = $('#inbox .close')
  let poll, generation = 0, reviewed = false, saving = false

  function clear() {
    clearTimeout(poll)
    qr.removeAttribute('src')
    note.value = message.textContent = timer.textContent = ''
    $('#receive-progress').hidden = true
    list.replaceChildren()
    qr.hidden = accept.hidden = note.hidden = list.hidden = true
    accept.onclick = null
  }
  function done(heading, detail) {
    clear()
    title.textContent = heading
    message.textContent = detail
    close.textContent = 'Done'
  }
  function preview({ note: text, files }) {
    clear()
    reviewed = true
    close.textContent = 'Discard'
    accept.hidden = false
    if (text !== null) {
      title.textContent = 'Note received'
      note.value = text
      note.hidden = false
      const combined = editor.value + (editor.value ? '\n' : '') + text
      if (combined.length <= editor.maxLength) {
        accept.textContent = editor.value ? 'Append to draft' : 'Use as draft'
        accept.onclick = () => { editor.value = combined; update(); dialog.close() }
      } else {
        message.textContent = 'This note won’t fit in the current draft. Select and copy the text instead.'
        accept.textContent = 'Select text'
        accept.onclick = () => { note.focus(); note.select() }
      }
      return
    }
    title.textContent = files.length === 1 ? 'File received' : `${files.length} files received`
    message.textContent = 'Nothing saved yet. Only save files you expected. Archives and installers may contain harmful software.'
    // The desktop already cleaned and de-duplicated these names. They are what Save creates.
    for (const [name, size] of files) {
      const item = document.createElement('li')
      item.textContent = `${name} · ${Math.ceil(size / 1024)} KiB`
      list.append(item)
    }
    list.hidden = false
    accept.textContent = 'Save to Downloads'
    accept.onclick = async () => {
      const id = generation
      saving = accept.disabled = close.disabled = true
      try {
        const folder = await invoke('save_phone')
        if (id === generation) done('Saved to Downloads', folder)
      } catch (error) {
        if (id === generation) message.textContent = String(error)
      } finally { saving = accept.disabled = close.disabled = false }
    }
  }
  async function refreshInbox(id) {
    if (id !== generation || !dialog.open) return
    try {
      const [state, seconds, , progress] = await invoke('status')
      if (id !== generation || !dialog.open || state === 'saved') return
      $('#receive-progress').hidden = !progress
      if (progress) message.textContent = 'Receiving · ' + transferProgress($('#receive-progress'), progress)
      if (state === 'received' && !reviewed) {
        const review = await invoke('review_phone')
        if (id !== generation || !dialog.open) return
        preview(review)
      } else if (state !== 'received' && state !== 'listening') {
        done(state === 'expired' ? 'Time’s up' : 'Receiving stopped', 'Nothing was saved. Start again for a new QR code.')
        return
      }
      timer.textContent = `${reviewed ? 'Discarding in' : 'Single use · Expires in'} ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
      poll = setTimeout(() => refreshInbox(id), 750)
    } catch (error) {
      if (id === generation) done('Can’t receive', String(error))
    }
  }
  receive.onclick = async () => {
    if (installing || sharing || $('#choose').disabled || $('dialog[open]')) return
    const id = ++generation
    receive.disabled = true
    reviewed = false
    clear()
    title.textContent = 'Receive from phone'
    message.textContent = 'Starting Wi-Fi sharing…'
    close.textContent = 'Cancel'
    dialog.showModal()
    try {
      const ticket = await invoke('receive_phone')
      if (!dialog.open || id !== generation) return invoke('cancel')
      qr.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(ticket.qr)
      qr.hidden = false
      message.textContent = 'Scan on the same Wi-Fi. Anyone with this QR can send once. Review before saving.' +
        (ticket.url.includes('#send.lan.') ? ' Allow local network access. First use needs internet for the page.' : '')
      refreshInbox(id)
    } catch (error) {
      if (id === generation) done('Can’t receive', String(error))
    }
  }
  dialog.oncancel = e => { if (saving) e.preventDefault() }
  dialog.onclose = () => {
    generation++
    clear()
    invoke('cancel').finally(() => { receive.disabled = false })
    editor.focus()
  }
})()
