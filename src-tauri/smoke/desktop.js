(async () => {
  const call = window.__TAURI__.core.invoke
  const find = s => document.querySelector(s)
  const wait = () => new Promise(resolve => setTimeout(resolve, 100))
  async function until(check) {
    for (let i=0; i<50; i++) {
      if (check()) return
      await wait()
    }
    throw Error('Timeout: ' + check + ' ' + find('#error p').textContent)
  }
  try {
    const original = find('[aria-pressed="true"]')
    const area = find('textarea')
    const version = `v${await window.__TAURI__.app.getVersion()}`
    await until(() => find('#app-version').textContent === version && find('#app-version').offsetHeight > 0)
    find('#help').click()
    if (!find('#installed-version').textContent.endsWith(version) || !find('#installed-version').offsetHeight) throw Error('Missing installed version in Help')
    find('#info .close').click()
    area.value = 'Hello 🍃\n<plain text>'
    area.dispatchEvent(new Event('input'))
    if (!await call('shortcut_active')) throw Error('Global registration failed')
    await call('restore_test')
    find('#offline').click()
    find('#save').click()
    await until(() => find('#direct').open)
    const direct = find('#direct img')
    await direct.decode()
    const offlineCanvas = document.createElement('canvas')
    offlineCanvas.width = offlineCanvas.height = direct.width
    offlineCanvas.getContext('2d').drawImage(direct,0,0,direct.width,direct.width)
    await call('phone_test',{input:offlineCanvas.toDataURL().split(',')[1]})
    if ((await call('status'))[0] !== 'cancelled') throw Error('Offline started network transfer')
    find('#direct .close').click()
    find('#network').click()
    for (const mode of ['qr','manual','clipboard']) {
      const theme = mode === 'qr' ? 'dark' : 'light'
      find('[data-mode="' + theme + '"]').click()
      if (getComputedStyle(document.documentElement).colorScheme !== theme ||
          localStorage.getItem('appearance') !== theme ||
          find('#words').textContent !== '4 words' ||
          getComputedStyle(find('.plane')).display !== 'none' ||
          document.documentElement.scrollWidth > innerWidth) throw Error('Editor: ' + theme)
      if (mode === 'clipboard') {
        area.value = 'Keep this draft'
        area.dispatchEvent(new Event('input'))
        find('#clipboard').click()
      } else find('#save').click()
      await until(() => find('#ticket').open)
      const img = find('#ticket img')
      await img.decode()
      if (img.getBoundingClientRect().width < 150 || find('#ticket').scrollHeight > find('#ticket').clientHeight) throw Error('Ticket layout')
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = img.width
      canvas.getContext('2d').drawImage(img,0,0,img.width,img.width)
      const input = mode === 'qr' ? canvas.toDataURL().split(',')[1] : find('#url').textContent + ' ' + find('strong').textContent
      await call('phone_test',{input})
      await until(() => find('#ticket h2').textContent === 'Note delivered')
      if (mode === 'clipboard' && area.value !== 'Keep this draft') throw Error('Draft overwritten')
      find('#ticket .close').click()
      await wait()
    }
    find('#someone').click()
    find('#save').click()
    await until(() => find('#internet').open)
    find('#connect').click()
    await until(() => find('#ticket').open)
    if (!find('strong').hidden || find('#link').value.includes('#')) throw Error('Exposed OTP')
    find('#reveal').click()
    if (find('strong').hidden || !/^\d{6}$/.test(find('strong').textContent)) throw Error('OTP reveal')
    await call('phone_test',{input:find('#link').value + ' ' + find('strong').textContent})
    await until(() => find('#ticket h2').textContent === 'Note delivered')
    find('#ticket .close').click()
    await wait()
    const canvas = document.createElement('canvas')
    canvas.width = 42
    canvas.height = 25
    const png = await new Promise(resolve => canvas.toBlob(resolve))
    const selection = new DataTransfer()
    selection.items.add(new File([png], 'test.png', {type:'image/png'}))
    find('#file').files = selection.files
    find('#file').dispatchEvent(new Event('change'))
    await until(() => find('#preview').open && !find('#send-photo').disabled)
    find('#send-photo').click()
    await until(() => find('#internet').open)
    find('#connect').click()
    await until(() => find('#ticket').open)
    await call('phone_test',{input:find('#url').textContent + ' ' + find('strong').textContent})
    await until(() => find('#ticket h2').textContent === 'Photo delivered')
    if (area.value !== 'Keep this draft') throw Error('Photo replaced note')
    find('#ticket .close').click()
    await wait()
    find('#network').click()
    const drop = new DataTransfer()
    drop.items.add(new File([png], 'first.png', {type:'image/png'}))
    drop.items.add(new File([png], 'second.png', {type:'image/png'}))
    drop.items.add(new File(['%PDF-1.7\n%%EOF'], 'private.pdf', {type:'application/pdf'}))
    drop.items.add(new File(['hello'], 'test.txt', {type:'text/plain'}))
    area.dispatchEvent(new DragEvent('drop', { dataTransfer:drop, bubbles:true, cancelable:true }))
    await until(() => find('#preview').open && !find('#send-photo').disabled)
    if (document.querySelectorAll('#selection img').length !== 2) throw Error('File preview')
    find('#send-photo').click()
    await until(() => find('#ticket').open)
    await call('phone_test',{input:find('#url').textContent + ' ' + find('strong').textContent})
    await until(() => find('#ticket h2').textContent === 'Files delivered')
    if (area.value !== 'Keep this draft') throw Error('Drop replaced note')
    find('#ticket .close').click()
    await wait()
    find('#receive-phone').click()
    await until(() => find('#inbox').open && !find('#inbox img').hidden)
    const inbound = find('#inbox img')
    await inbound.decode()
    const scan = document.createElement('canvas')
    scan.width = scan.height = 420
    scan.getContext('2d').drawImage(inbound, 0, 0, 420, 420)
    await call('phone_test', {input:scan.toDataURL().split(',')[1]})
    await until(() => !find('#inbox-note').hidden)
    if (area.value !== 'Keep this draft' || find('#inbox-note').value !== 'From phone 🍃 <text>') throw Error('Unreviewed note changed draft')
    find('#inbox-accept').click()
    await until(() => !find('#inbox').open && !find('#receive-phone').disabled)
    if (area.value !== 'Keep this draft\nFrom phone 🍃 <text>') throw Error('Append failed')
    find('[data-mode="system"]').click()
    if (document.documentElement.dataset.theme !== (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')) throw Error('System theme')
    original.click()
    find('#clear').click()
    if (area.value || !find('#save').disabled) throw Error('Clear failed')
    await call('report',{error:''})
  } catch(e) { await call('report',{error:String(e)}) }
})()
