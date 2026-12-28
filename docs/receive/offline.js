// Cache only the public receiver shell. Never store a QR fragment, request,
// claim, receipt, decrypted file, or response from a transfer endpoint.
const cacheName = 'quickdrop-receiver-2'
const shell = ['./', 'receiver.js', 'nacl-fast.min.js'].map(path => new URL(path, self.registration.scope).href)
self.addEventListener('install', event => {
  event.waitUntil(caches.open(cacheName).then(cache => cache.addAll(shell)))
})
self.addEventListener('activate', event => {
  event.waitUntil(caches.keys().then(keys => Promise.all(keys.filter(key =>
    key.startsWith('quickdrop-receiver-') && key !== cacheName).map(key => caches.delete(key)))))
})
self.addEventListener('fetch', event => {
  const request = event.request
  const url = request.url.split('#')[0]
  if (request.method !== 'GET' || !shell.includes(url)) return
  event.respondWith((async () => {
    const cache = await caches.open(cacheName)
    try {
      const res = await fetch(url, { cache: 'no-cache', redirect: 'error', signal: AbortSignal.timeout(3500) })
      if (res.ok) await cache.put(url, res.clone()).catch(() => {})
      return res
    } catch {
      return (await cache.match(url)) || Response.error()
    }
  })())
})
