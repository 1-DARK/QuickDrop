// Run after packaging both platforms on an Apple Silicon Mac.
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const read = path => readFileSync(path, 'utf8').trim()
const { version, plugins } = JSON.parse(read('src-tauri/tauri.conf.json'))
const key = process.env.TAURI_SIGNING_PRIVATE_KEY_PATH || `${homedir()}/.tauri/quickdrop.key`
if (read(`${key}.pub`) !== plugins.updater.pubkey) throw Error('Updater public key mismatch')
const macVersion = execFileSync('plutil', ['-extract', 'CFBundleShortVersionString', 'raw', 'QuickDrop.app/Contents/Info.plist'], { encoding: 'utf8' }).trim()
if (macVersion !== version || !read('packaging/windows.nsi').includes(`VIProductVersion "${version}.0"`)) {
  throw Error('Installer version mismatch')
}
// A valid updater signature must never turn an unsigned dev build into a release.
execFileSync('./packaging/verify.sh', {
  stdio: 'inherit', env: { ...process.env, QUICKDROP_RELEASE: '1' }
})
const mac = 'QuickDrop.app.tar.gz'
execFileSync('tar', ['-czf', `dist/${mac}`, 'QuickDrop.app'], {
  env: { ...process.env, COPYFILE_DISABLE: '1' }
})

function sign(name) {
  const path = `dist/${name}`
  execFileSync('npx', ['--yes', '@tauri-apps/cli@2.13.1', 'signer', 'sign',
    '--private-key-path', key, '--app-version', version, path], { stdio: 'inherit' })
  return {
    url: `https://github.com/1-DARK/QuickDrop/releases/download/v${version}/${name}`,
    signature: read(`${path}.sig`)
  }
}

const platforms = {
  'darwin-aarch64': sign(mac),
  'windows-x86_64': sign('QuickDrop-Setup-x64.exe')
}
writeFileSync('dist/latest.json', JSON.stringify({ version, platforms }, null, 2) + '\n')
execFileSync('cargo', ['test', '--locked', '--manifest-path', 'src-tauri/Cargo.toml',
  '--test', 'signed_release', '--', '--ignored'], { stdio: 'inherit' })
