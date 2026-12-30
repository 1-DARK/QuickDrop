// Run on Apple Silicon after retrieving the tested Linux packages.
import { execFileSync, spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { fileURLToPath } from 'node:url'

process.chdir(fileURLToPath(new URL('../', import.meta.url)))
const read = path => readFileSync(path, 'utf8').trim()
const { version, plugins } = JSON.parse(read('src-tauri/tauri.conf.json'))
const key = process.env.TAURI_SIGNING_PRIVATE_KEY_PATH || `${homedir()}/.tauri/quickdrop.key`
if (read(`${key}.pub`) !== plugins.updater.pubkey) throw Error('Updater public key mismatch')
const macVersion = execFileSync('plutil', ['-extract', 'CFBundleShortVersionString', 'raw', 'QuickDrop.app/Contents/Info.plist'], { encoding: 'utf8' }).trim()
if (macVersion !== version || read('dist/linux-version.txt') !== version || !read('packaging/windows.nsi').includes(`VIProductVersion "${version}.0"`)) {
  throw Error('Installer version mismatch')
}
// Community builds require explicit opt-in; never fall back on signing failure.
const args = process.argv.slice(2)
const community = args.length === 1 && args[0] === '--community'
if (args.length && !community) throw Error('Usage: node packaging/sign-updates.mjs [--community]')
if (community) {
  if (process.env.QUICKDROP_RELEASE === '1' || process.env.GITHUB_ACTIONS) throw Error('Publisher release requires platform signatures')
  const details = spawnSync('codesign', ['-dv', '--verbose=2', 'QuickDrop.app'], { encoding: 'utf8' })
  if (details.status !== 0 || !/^Signature=adhoc$/m.test(details.stderr)) throw Error('Expected an ad-hoc signed community build')
  console.warn('Community build: ad-hoc macOS, no Windows publisher signature. Updater signatures remain mandatory.')
}
execFileSync('./packaging/verify.sh', {
  stdio: 'inherit', env: { ...process.env, QUICKDROP_RELEASE: community ? '0' : '1' }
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
  'windows-x86_64': sign('QuickDrop-Setup-x64.exe'),
  'linux-x86_64-deb': sign('QuickDrop-linux-amd64.deb'),
  'linux-x86_64-appimage': sign('QuickDrop-linux-amd64.AppImage')
}
writeFileSync('dist/latest.json', JSON.stringify({ version, platforms }, null, 2) + '\n')
execFileSync('cargo', ['test', '--locked', '--manifest-path', 'src-tauri/Cargo.toml',
  '--test', 'signed_release', '--', '--ignored'], { stdio: 'inherit' })
