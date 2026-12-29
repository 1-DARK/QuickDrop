// Nearby has its own native selections, listener and transfer lifecycle. Closing
// the panel restores the previous mobile mode without altering the main draft.
;(() => {
  const panel = $('#nearby-panel')
  const el = name => $('#near-' + name)
  const devices = el('devices')
  const draft = el('draft')
  let generation = 0, busy = false, mode = 'text', latest, timer
  const size = bytes => {
    const unit = bytes < 1000 ? 0 : bytes < 1e6 ? 1 : bytes < 1e9 ? 2 : 3
    return +(bytes / 1000 ** unit).toFixed(2) + ' ' + ['B', 'KB', 'MB', 'GB'][unit]
  }
  const summary = info => (info.count ? `${info.count} file${info.count === 1 ? '' : 's'}` : 'Note') + ' · ' + size(info.bytes)
  function error(message) {
    el('error').textContent = String(message)
    el('error').hidden = !message
  }
  function setup() {
    const ready = !busy && !!latest && !latest.transfer
    el('visible').disabled = !ready
    devices.disabled = !ready || !latest.devices.length
    for (const item of ['text', 'files', 'folder']) {
      el(item).disabled = !ready
      el(item).setAttribute('aria-pressed', String(mode === item))
    }
    draft.hidden = mode !== 'text'
    el('selection').hidden = !draft.hidden
    el('selection').textContent = latest?.selection ? summary(latest.selection) : ''
    el('send').disabled = !ready || !devices.value || !(mode === 'text' ? draft.value.trim() : latest.selection)
    el('send').textContent = devices.value ? 'Send to ' + devices.selectedOptions[0].textContent : 'Send'
  }
  function render(snapshot) {
    const t = snapshot.transfer
    latest = snapshot
    el('setup').hidden = !!t
    el('request').hidden = !t
    el('title').textContent = !t ? 'Nearby' : t.phase === 'complete' ? 'Transfer complete' : t.phase === 'failed' ? 'Transfer stopped' : t.incoming ? 'Incoming transfer' : 'Send to laptop'
    el('close').hidden = !!t
    if (!t) {
      el('name').textContent = snapshot.name
      el('visible').setAttribute('aria-checked', String(snapshot.visible))
      el('visible').textContent = snapshot.visible ? 'On' : 'Off'
      el('guidance').textContent = snapshot.visible ? 'Ready to receive. Keep Nearby open and verify the code before accepting.' : 'On the other laptop, open Nearby and turn on Discoverable. Use the same Wi-Fi.'
      const key = JSON.stringify(snapshot.devices)
      if (key !== devices.dataset.list) {
        const selected = devices.value
        devices.dataset.list = key
        devices.replaceChildren(new Option(snapshot.devices.length ? 'Choose a laptop' : 'Looking for laptops…', ''))
        for (const peer of snapshot.devices) devices.add(new Option(peer.name, peer.id))
        devices.value = snapshot.devices.some(p => p.id === selected) ? selected : ''
      }
      if (!snapshot.selection) mode = 'text'
      setup()
      return
    }
    const pairing = t.phase === 'pairing', moving = t.phase === 'moving'
    const finished = ['complete', 'failed'].includes(t.phase)
    el('details').textContent = `${t.incoming ? 'From' : 'To'} ${t.peer} · ${summary(t.info)}`
    el('check').hidden = !pairing && t.phase !== 'waiting'
    el('code').textContent = t.code.slice(0, 4) + ' ' + t.code.slice(4)
    el('progress').hidden = !moving
    el('progress').max = t.info.bytes || 1
    el('progress').value = t.done
    el('note').hidden = t.note == null
    if (el('note').value !== (t.note ?? '')) el('note').value = t.note ?? ''
    el('message').textContent = finished ? t.message : moving ? `${size(t.done)} of ${size(t.info.bytes)} · ${size(t.speed)}/s` :
      t.phase === 'connecting' ? 'Connecting securely…' : (pairing ? (t.incoming && t.info.count ? 'Save to Downloads? ' : 'Confirm only if the codes match. ') : 'Waiting for the other laptop. ') + `${t.seconds}s left`
    el('accept').hidden = !pairing && !finished
    el('accept').textContent = finished ? 'Done' : t.incoming ? 'Codes match · Accept' : 'Codes match · Send'
    el('cancel').hidden = finished
    el('cancel').textContent = pairing && t.incoming ? 'Decline' : 'Cancel'
    el('cancel').disabled = el('accept').disabled = busy
  }
  async function refresh(id) {
    clearTimeout(timer)
    if (!panel.open || id !== generation || busy) return
    try {
      const state = await invoke('nearby_status')
      if (id === generation && !busy) render(state)
    } catch (e) {
      if (id === generation) error(e)
      return
    }
    if (id === generation) timer = setTimeout(() => refresh(id), 400)
  }
  async function run(command, args, nextMode) {
    if (busy || !panel.open) return
    const id = ++generation
    busy = true
    error('')
    if (latest) render(latest)
    try {
      const result = await invoke('nearby_' + command, args)
      if (id !== generation) return
      if (command === 'open') {
        render(result)
        if (nextMode) await invoke('finder_nearby')
        if (id !== generation) return
      }
      if (nextMode && result) mode = nextMode
    } catch (e) {
      if (id === generation) error(e)
    } finally {
      if (id === generation) {
        busy = false
        if (latest) await refresh(id)
      }
    }
  }
  $('#nearby').onclick = () => openNearby()
  function openNearby(finderMode) {
    if (installing || $('dialog[open]')) return
    latest = null
    mode = 'text'
    draft.value = editor.value
    el('title').textContent = 'Nearby'
    el('name').textContent = 'This laptop'
    el('guidance').textContent = 'Looking for laptops on this network…'
    el('visible').textContent = 'Off'
    el('visible').setAttribute('aria-checked', 'false')
    el('setup').hidden = el('close').hidden = false
    el('request').hidden = true
    setup()
    panel.showModal()
    run('open', undefined, finderMode)
  }
  window.openFinderNearby = openNearby
  el('close').onclick = () => panel.close()
  panel.oncancel = event => { if (latest?.transfer) event.preventDefault() }
  panel.onclose = () => {
    ++generation
    clearTimeout(timer)
    latest = null
    busy = false
    draft.value = el('note').value = ''
    el('message').textContent = el('code').textContent = el('details').textContent = ''
    devices.replaceChildren(new Option('Looking for laptops…', ''))
    delete devices.dataset.list
    invoke('nearby_close').catch(() => {})
  }
  devices.onchange = draft.oninput = setup
  el('visible').onclick = () => run('visible', {visible: !latest.visible})
  el('text').onclick = () => { mode = 'text'; setup(); draft.focus() }
  for (const type of ['folder', 'files']) el(type).onclick = () => run('pick', {folder: type === 'folder'}, type)
  el('send').onclick = () => run('send', {device: devices.value, note: mode === 'text' ? draft.value : null})
  const decide = action => run('decide', {id: latest.transfer.id, action})
  el('accept').onclick = () => decide(latest.transfer.phase === 'pairing' ? 'confirm' : 'dismiss')
  el('cancel').onclick = () => decide('cancel')
})()
