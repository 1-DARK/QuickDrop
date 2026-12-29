// The native side owns the selection. Read only bounded slices, on Send.
;(() => {
  if (!/Mac/.test(navigator.platform)) return
  const dialog = $('#finder')
  let busy = false, pending = false, entries, folder

  function finderFile([name, size], index) {
    const read = (offset, end) => invoke('finder_read', {index, offset, length: Math.min(size, end) - offset})
    return {
      name, size, slice: read,
      withPath(path) {
        const prefix = new TextEncoder().encode(path + '\0')
        return {
          size: size + prefix.length,
          async slice(start, end) {
            const data = await read(Math.max(0, start - prefix.length), end - prefix.length)
            return start ? data : new Blob([prefix, data])
          }
        }
      }
    }
  }

  window.checkFinder = async () => {
    if (busy) { pending = true; return }
    if (installing || $('dialog[open]')) return
    busy = true
    try {
      if (entries) {
        await invoke('finder_clear')
        entries = null
      }
      entries = await invoke('finder_next')
      if (!entries) return
      folder = entries.some(([name]) => name.includes('/'))
      const first = entries[0][0].split('/')[0]
      $('#finder-summary').textContent = `${first} · ${entries.length} file${entries.length === 1 ? '' : 's'}`
      dialog.showModal()
    } catch (error) {
      photoError(error)
    } finally {
      busy = false
      if (pending) { pending = false; window.checkFinder() }
    }
  }
  $('#finder-nearby').onclick = () => {
    dialog.close()
    window.openFinderNearby(folder ? 'folder' : 'files')
  }
  for (const route of ['phone', 'link']) {
    $('#finder-' + route).onclick = () => {
      dialog.close()
      selectMode(false, route === 'link')
      chooseFiles(entries.map(finderFile), folder ? entries.map(([path]) => path) : null)
    }
  }
  // Delivery can precede webview startup or arrive during another transfer.
  document.addEventListener('close', window.checkFinder, true)
  window.checkFinder()
})()
