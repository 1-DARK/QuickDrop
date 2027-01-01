<h1 align="center">
  <img src="docs/banner.svg" width="100%" alt="QuickDrop — Desktop ↔ Phone">
</h1>

<p align="center">
  <strong>Send notes, files and folders between laptops, or share with a phone by scanning a QR code.</strong><br>
  Install QuickDrop on macOS, Windows or Ubuntu (preview). Phones use a browser. No account required.
</p>

<p align="center">
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg"><img src="https://img.shields.io/badge/macOS-Apple%20Silicon-08765b?style=for-the-badge&amp;logo=apple&amp;logoColor=white" alt="Download for macOS (Apple Silicon)"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe"><img src="https://img.shields.io/badge/Windows-x64-08765b?style=for-the-badge&amp;logo=windows&amp;logoColor=white" alt="Download for Windows x64"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-linux-amd64.deb"><img src="https://img.shields.io/badge/Ubuntu%2024.04-x64%20preview-08765b?style=for-the-badge&amp;logo=ubuntu&amp;logoColor=white" alt="Download for Ubuntu 24.04 x64 (preview)"></a>
</p>

<p align="center">
  <a href="https://github.com/1-DARK/QuickDrop/releases"><img src="https://img.shields.io/github/downloads/1-DARK/QuickDrop/QuickDrop-arm64.dmg.svg?displayAssetName=false&amp;label=macOS%20downloads&amp;color=08765b" alt="macOS installer downloads across all releases"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases"><img src="https://img.shields.io/github/downloads/1-DARK/QuickDrop/QuickDrop-Setup-x64.exe.svg?displayAssetName=false&amp;label=Windows%20downloads&amp;color=08765b" alt="Windows installer downloads across all releases"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases"><img src="https://img.shields.io/github/downloads/1-DARK/QuickDrop/QuickDrop-linux-amd64.deb.svg?displayAssetName=false&amp;label=Ubuntu%20downloads&amp;color=08765b" alt="Ubuntu installer downloads across all releases"></a>
  <br>Installer downloads across all GitHub releases, not unique users. Includes repeat downloads and Windows updates.
</p>

<p align="center">
  <a href="#install">Install</a> · <a href="#nearby-laptop-to-laptop">Nearby</a> · <a href="#first-transfer">Phone sharing</a> · <a href="#file-types-and-privacy">File limits</a> · <a href="#privacy">Privacy</a> · <a href="#troubleshooting">Troubleshooting</a> · <a href="#development">Development</a>
</p>

## Choose a transfer mode

| I want to… | Choose on the desktop | Connection | Limit per transfer |
| :--- | :--- | :--- | :--- |
| Put a short note or URL in a QR code | [Offline QR](#offline-qr) | None to scan | 512 UTF-8 bytes |
| Send to my phone | [Myself](#myself) | Same Wi-Fi¹ | 50 files · 1 GB |
| Receive from my phone | [Receive from phone](#receive-from-phone) | Same Wi-Fi¹ | 50 files · 1 GB |
| Send to another laptop | [Nearby](#nearby-laptop-to-laptop) | Same private Wi-Fi or Ethernet | 500 files · 10 GB |
| Send a link to someone elsewhere | [Someone](#send-to-someone-over-the-internet-beta) | Internet on both devices | 50 files · 100 MB |

¹ The default Wi-Fi viewer needs internet on the phone for its first visit. The content travels over your local network. [Direct HTTPS](#local-https-setup) removes the hosted viewer requirement. **Nearby** needs neither internet nor a browser.

## Install

| Device | Instructions |
| :--- | :--- |
| **Mac · Apple Silicon** | Quit any running copy. Open [QuickDrop-arm64.dmg](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg) and drag QuickDrop to Applications. |
| **Ubuntu 24.04 · x64 preview** | Download [QuickDrop-linux-amd64.deb](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-linux-amd64.deb) and follow the [Ubuntu instructions](#install-on-ubuntu). |
| **Windows · x64** | Close QuickDrop and run [QuickDrop-Setup-x64.exe](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe). It installs for your user account and requires the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). |
| **Android or iPhone** | No desktop installer or APK is needed. Scan the desktop QR or open a **Someone** link in a compatible browser. For local sharing, the browser must allow local network requests. **Nearby** requires two desktop apps. |

[QuickDrop v0.2.3](https://github.com/1-DARK/QuickDrop/releases/tag/v0.2.3) introduces the Ubuntu preview. The Linux package is unsigned, the Mac build is ad-hoc signed but not notarized, and the Windows installer has no Authenticode publisher signature. Gatekeeper or SmartScreen may warn or block installation. Check downloads against [SHA256SUMS](https://github.com/1-DARK/QuickDrop/releases/latest/download/SHA256SUMS).

### Install on Ubuntu

Download the `.deb` and [SHA256SUMS](https://github.com/1-DARK/QuickDrop/releases/latest/download/SHA256SUMS) from the same release. Open a terminal in the folder containing both files and run:

```sh
grep '  QuickDrop-linux-amd64\.deb$' SHA256SUMS | sha256sum --check - &&
  sudo apt install ./QuickDrop-linux-amd64.deb
```

The installer runs only if the checksum matches. Launch **QuickDrop** from Applications or run `quickdrop` in a terminal. To uninstall, run `sudo apt remove quickdrop`.

**AppImage alternative (Ubuntu 24.04 x64):** Download [QuickDrop-linux-amd64.AppImage](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-linux-amd64.AppImage) if you prefer updates without administrator access. Keep it in a writable folder. It uses the system GTK 3 and WebKitGTK 4.1 libraries. With the release’s `SHA256SUMS` in the same folder, run:

```sh
grep '  QuickDrop-linux-amd64\.AppImage$' SHA256SUMS | sha256sum --check - &&
  chmod +x QuickDrop-linux-amd64.AppImage &&
  ./QuickDrop-linux-amd64.AppImage
```

### Share from Finder (macOS)

Open the installed QuickDrop app once. Select files or a folder in Finder and choose **Share → QuickDrop**. If it’s missing, choose **Edit Extensions…** in the Share menu and enable QuickDrop. Choose **Nearby**, **Phone · Wi-Fi**, or **Internet link** and review before sending. Finder selections follow Nearby’s file-name rules and skip dot-prefixed entries inside folders. Phone and link size limits still apply.

### Updates

Supported builds check GitHub Releases at launch and every six hours. **Later** hides that version until restart. Open **Help → Check for updates** to check again, even after dismissing the notification. QuickDrop verifies the downloaded update’s signature and version. Copy any unsaved draft before restarting.

- **Ubuntu `.deb`:** Choose **Download update → Download .deb**. QuickDrop saves the verified package in Downloads and asks Ubuntu to open it. Approve installation in Ubuntu, then restart QuickDrop. If no installer opens, use the downloaded file with `sudo apt install ./<filename>.deb` from Downloads, replacing `<filename>` with its actual name.
- **AppImage:** Choose **Update now → Install update**. QuickDrop replaces the AppImage and restarts. Keep the file and its directory writable.
- **Mac and Windows:** Choose **Update now → Install update**. macOS restarts the app; Windows opens the installer.

**One-time manual upgrade:** Ubuntu v0.2.3 and v0.2.4 do not check for updates. Install [v0.2.5 or later](#install-on-ubuntu) manually once to enable future checks. Mac and Windows versions before v0.1.2 also need a manual update.

## Nearby: laptop to laptop

Install QuickDrop on both computers (**v0.2.0 or later** on Mac and Windows, **v0.2.3 or later** on Ubuntu). Connect them to the same private network and open **Nearby** on each. No Cloudflare tunnel or router port forwarding is needed.

1. **Receiver:** Turn **Discoverable** on. It starts off. Tell the sender the temporary name shown in the panel, such as `Mac 492A`, `Windows 7B30` or `Linux 8F12`. Leave the panel open. If the app is in the background, QuickDrop requests attention and a desktop notification.
2. **Sender:** Select the laptop under **Send to**. Choose **Note**, **Files…** or **Folder…**, then **Send**. The Nearby note starts as a copy of the main draft; edits here do not replace it.
3. **Both:** Compare all **eight digits** on the two screens. The recipient sees the sender label, item count or note type, and size. Choose **Codes match · Send** and **Codes match · Accept** only if the codes match and the transfer is expected. Otherwise decline or cancel. Both sides must confirm within **60 seconds**.
4. **Receiver:** Copy a received note before leaving the panel. Accepted files go directly into a new `QuickDrop-…` folder under **Downloads**. There is no second save prompt. QuickDrop does not open them.

The panel shows progress and speed. Either person can cancel, including after confirming while the other person is still deciding. Closing Nearby stops discovery and any active transfer. Interrupted transfers cannot resume; start a new request. Pairing is required every time.

**Nearby file rules**

- Up to **500 regular files**, **5 GB each**, **10 GB combined**. The browser file-type table below does not apply. Empty files are allowed.
- Folders arrive as folders, not ZIPs. Names, relative paths and embedded metadata are preserved, including location data in photos. Dot-prefixed entries inside folders and empty directories are skipped.
- Symlinks, special files, unsafe paths, incompatible names and some shortcuts or app bundles are rejected. Examples include `CON.txt`, `desktop.ini`, `.lnk`, `.url`, `.scf` and `.app` entries.
- Files are written as ordinary files on the receiving disk. QuickDrop cleans up incomplete transfers on normal cancellation or disconnect. After a crash, check Downloads for partial folders.

## First transfer

<img src="docs/scan-flow.png" width="100%" alt="Desktop-to-phone Wi-Fi transfer: share a note, scan the one-time QR, then copy the note in the browser.">

### Offline QR

Choose **Offline QR**, enter text or a URL and click **Save & share**. The QR contains the actual text, not a private link. It is **not encrypted, single-use or expiring**. Anyone with a screenshot can read it again. Scanning needs no network; opening a website may. Emoji can take several of the 512 available bytes.

### Myself

1. Join the same trusted Wi-Fi on the desktop and phone. Select **Myself**.
2. For text, click **Save & share**. For files, click **Files** or **Folder**, or drop a selection onto the editor. Review it and choose **Share over Wi-Fi**.
3. Keep QuickDrop open. Scan the QR and allow local network access in the browser if prompted. A default Wi-Fi scan needs no typed OTP. With [direct HTTPS](#local-https-setup), you can also type the displayed URL and enter the six-digit code.
4. Copy, download or share the content before leaving the page. **Back to note** stops the active share. A successful claim uses the whole link, even if you only download one file.

### Receive from phone

1. On the desktop click **Receive from phone**. Keep the QR private: anyone with it can send once within 15 minutes. It does not grant access to browse the computer.
2. Scan on the same Wi-Fi, type a note or choose files, then tap **Send to computer**.
3. Review the transfer on the desktop within **15 minutes of receipt**. Choose **Use as draft** or **Append to draft** for text. If it won’t fit, use **Select text** and copy what you need. For files, **Save to Downloads** creates a new `QuickDrop-…` folder with numbered filenames, or the phone’s cleaned original names if the sender chose to [keep them](#file-types-and-privacy). **Discard** leaves the draft untouched.

**Received by computer** confirms receipt, not a save to Downloads. If the phone cannot confirm delivery, check the desktop before sending again.

## Send to someone over the internet (beta)

1. Select **Someone**. Share a note, Mac clipboard text, files or a folder. Confirm **Create internet link** and keep the desktop awake.
2. Send the complete link, including everything after `#`, or share the QR. Choose **Show OTP** and give the six digits separately, for example by voice.
3. The recipient opens the link in a browser. For the default relay, verify the page is `https://1-dark.github.io/QuickDrop/receive/` before entering the OTP. A [direct HTTPS](#local-https-setup) link uses the sender’s configured host instead.

The link expires after **15 minutes**, **one successful claim**, **two wrong OTPs across all devices**, or cancellation. **Delivered** means the browser authenticated and decoded the content, not that someone read or saved it. If delivery is unconfirmed, check with the recipient before creating another share.

**If setup is slow:** QuickDrop checks the temporary Cloudflare address before displaying it. It can try one replacement address within the normal 45-second setup budget. A failed DNS lookup can extend the wait by up to 75 seconds total. If Cloudflare rate-limits new links, QuickDrop stops retrying and pauses new relay requests for one minute. Wait a few minutes or use a local mode. QuickDrop retries connection setup only, never a submitted OTP or claim.

## File types and privacy

These limits apply to **Myself**, **Receive from phone** and **Someone**. For desktop-to-desktop transfers, see [Nearby file rules](#nearby-laptop-to-laptop).

Choose up to **50 non-empty files**. The combined limit is **1 GB over Wi-Fi** or **100 MB over the internet**, even when an individual type allows more. MB and GB are decimal. One invalid item rejects the batch.

| Type | Supported formats | Per file |
| :--- | :--- | ---: |
| Images | JPG/JPEG, PNG, WebP, GIF, HEIC, HEIF | 50 MB |
| Video | MP4, MOV, M4V, WebM, MKV, AVI | 1 GB |
| Audio | MP3, WAV, M4A, AAC, FLAC, OGG, Opus | 100 MB |
| Documents | PDF, DOCX, XLSX, PPTX | 100 MB |
| UTF-8 text | TXT, CSV, Markdown (`.md`) | 25 MB |
| Archives and applications | ZIP, RAR, APK, EXE | 500 MB |
| Folder | One uncompressed ZIP, including archive overhead | 1 GB |

**Names and metadata:** By default, standalone files receive generic names such as `QuickDrop-1.pdf`, so a filename like `Passport-John-Smith.pdf` never leaves the sender. Choose **Keep original file names** to share names on purpose. It is off for every share. The desktop removes supported metadata from individual JPEG, PNG and WebP images without recompressing pixels, retaining display orientation. If sanitization fails, sharing stops. Other formats retain embedded metadata. Visible details in an image are not redacted.

**Keep original file names:** Available when sharing files or a folder with **Myself** or **Someone**, and on the phone page for **Receive from phone**. The recipient sees the names, so turn it on only for devices you trust. A folder ZIP takes the folder’s name. Names are always cleaned: directories, control and invisible characters, Windows-reserved names and characters are removed, names are shortened to 120 bytes, duplicates become `Name (2).pdf` (case-insensitively) and the extension always matches the verified file type, so `invoice.pdf.exe` cannot become an executable. Files from a phone are still saved in a new `QuickDrop-…` folder in Downloads and never overwrite anything. The phone page and desktop must both be current. If either is older, files fall back to `QuickDrop-N` names. The phone page says so when it detects an older desktop. Nearby always keeps names.

**Folders:** Choose **Folder** or drop one folder on the desktop. Supported mobile browsers offer **Choose folder as ZIP**. A folder ZIP includes relative names and original file contents, even formats not supported individually. It omits empty directories. Check for sensitive files before sending. A manually created ZIP uses the archive limit above.

**Large batches:** Keep both devices awake and the browser page open. Streamed transfers use authenticated chunks of up to 2 MiB and encrypted temporary storage on the desktop. Leave room for staging and saving. Photos and text files may be processed in memory. Mobile browsers may impose lower limits.

### Preview and share on a phone

- Preview supported media in the browser or expand a text file to read the first 4 KiB. Download files you need before closing the page.
- **Notes:** WhatsApp, Email and X open a draft with the text. The destination can receive it as soon as you tap, even if you never send the draft. For long notes, use **Copy text**.
- **Files:** WhatsApp, Email and X open the phone’s native share sheet where supported. Choose the destination yourself. Browsers cannot preselect or restrict apps. If an attachment is unsupported, download it first. QuickDrop does not include the transfer link or OTP in the attachment.

## Shortcuts

| Action | macOS | Windows / Linux |
| :--- | :--- | :--- |
| Save & share the main draft | <kbd>⌘ S</kbd> | <kbd>Ctrl S</kbd> |
| Show QuickDrop from another app | <kbd>⌘ ⇧ D</kbd> | — |
| Quit QuickDrop | <kbd>⌘ Q</kbd> | Close the window |

**Save & share** does not save a note file. On macOS, closing the window stops sharing and hides QuickDrop but keeps the main draft in memory until you clear it or quit. **Share clipboard** sends up to 64 KiB of plain UTF-8 text without replacing the draft. QuickDrop clears the Mac clipboard only after confirmed Wi-Fi or internet delivery, and only if you haven’t copied anything since starting the share. Offline QR, cancelled or unconfirmed transfers and ordinary editor shares leave the clipboard untouched. Offline QR still has its 512-byte limit. The note editors accept up to 16,000 UTF-16 code units.

Choose **Light**, **Dark** or **System** in the desktop header. On the phone, tap the half-circle next to **Encrypted**. Each device remembers its own preference when local storage is available.

## Privacy

| Mode | What protects the transfer | What to keep private |
| :--- | :--- | :--- |
| Offline QR | No server or encryption. The QR is the message. | The QR and all copies. |
| Nearby | Direct TLS 1.3. The eight-digit code is derived from the current TLS session. | Verify the code on both screens. Discovery names are not proof of identity. |
| Wi-Fi phone transfers | The QR carries a one-time token and desktop public key. Content is encrypted between the app and browser. | Anyone with the QR can claim or upload once in the displayed direction. |
| Someone | An encrypted browser claim and response, authorized by a separate six-digit OTP. | Anyone with both the link and OTP can claim the transfer. |

- **Nearby discovery:** mDNS/Bonjour advertises a temporary label, address, TCP port and public certificate while discoverable. Before approval, the selected receiver gets the sender label, item count and total bytes, not filenames or content. A background notification may depend on OS permissions.
- **Browser transfers:** The desktop creates a fresh key pair for each transfer and the browser creates one for each claim. Rust `dryoc` and [TweetNaCl.js](docs/receive/tweetnacl-LICENSE.txt) use NaCl `box` (X25519, XSalsa20, Poly1305). The OTP authorizes access; it is not the encryption key. Failed authentication does not fall back to plaintext.
- **Hosted services:** GitHub Pages supplies the default browser viewer. The URL fragment after `#` is not sent in the page request. [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) relay encrypted **Someone** traffic. Network operators can observe metadata such as timing and volume and can interrupt delivery. Trust the receiver page, both devices and the channel used to send the link.
- **File names:** Names stay on the sender unless **Keep original file names** is on for that share. Then the name is inside the encrypted transfer, visible to the recipient and to nobody on the network. Receivers clean every name again before saving or offering a download, and the extension always follows the verified file type.
- **Local copies:** Closing a transfer cannot recall downloads, screenshots, clipboard history or shared copies. Memory cleanup is best effort, not guaranteed erasure. QuickDrop does not scan for malware, extract received archives or launch received programs. Only open files from trusted sources.

> [!WARNING]
> Upgrade old installations before sharing sensitive data. v0.1.3 and earlier lack application-layer encryption. v0.1.2 and earlier also send original photos, potentially including GPS metadata.

## Troubleshooting

| Problem | What to check |
| :--- | :--- |
| A laptop doesn’t appear in Nearby | Open Nearby on both computers and enable **Discoverable** on the receiver. Use the same private IPv4 subnet. Allow local network access on macOS, private network access in Windows Firewall, or mDNS on the trusted network in your Linux firewall. Guest isolation, VPNs or blocked mDNS (UDP 5353) can prevent discovery. Reopen Nearby after a network change. |
| The pairing codes differ | Cancel on both laptops. Verify the intended device in person or over a trusted channel and start a new request. |
| The phone can’t reach the desktop | Use the same trusted Wi-Fi and allow local network access for `https://1-dark.github.io` in a compatible browser, such as current Chrome on Android. Check guest isolation, VPNs and firewall permissions. If the browser blocks local requests, try direct HTTPS or **Someone** for desktop-to-phone sharing. |
| The camera searches for an offline note | Use a QR reader with a plain-text view. For longer notes, switch to **Myself**. |
| A link says it’s closed | A claim, expiry, cancellation or two incorrect codes can close it. Check the other device before creating a new link. |
| A large transfer stops | Check free disk space and browser limits. Keep both devices awake. Start a new transfer rather than reusing a claimed link. |
| The global Mac shortcut is unavailable | Quit other copies of QuickDrop and check for apps using <kbd>⌘ ⇧ D</kbd>, then restart. |

### Certificate-free Wi-Fi

By default the phone opens an HTTPS viewer from GitHub Pages. The QR fragment contains a private IPv4 endpoint, key and token. The desktop exposes an encrypted transfer API over local HTTP, not executable HTML or JavaScript. The viewer caches only its public page and scripts. Returning offline may work in the same browser, but private browsing, cache eviction and camera apps that open a different browser can prevent it. Never disable browser security to make a transfer work.

### Local HTTPS setup

<details>
<summary>Optional: serve the browser receiver directly from the desktop</summary>

This is for browser transfers, not Nearby. Use a certificate trusted by the receiving device and valid for the exact hostname or IP. Never click through certificate warnings.

1. Create `~/Library/Application Support/app.quickdrop.notepad/` on macOS, `${XDG_CONFIG_HOME:-$HOME/.config}/app.quickdrop.notepad/` on Linux or `%APPDATA%\app.quickdrop.notepad\` on Windows.
2. For Wi-Fi, put the PEM chain (leaf first) in `wifi-chain.pem` and its matching unencrypted private key in `wifi-key.pem`. Restrict the key to your account (`chmod 600` on macOS). Never use a CA’s private key.
3. If using DNS, point a name you control at the desktop’s private IPv4 address and create `network.json` in that directory with `{"wifiHost":"drop.example.org"}` using your own name. For a certificate covering the actual IP, omit `wifiHost`.

For **direct internet sharing**, use `internet-chain.pem` and `internet-key.pem`. Add `internetHost` and optionally `internetPort` to the same JSON object. Example with both modes enabled:

```json
{
  "wifiHost": "drop.example.org",
  "internetHost": "send.example.org",
  "internetPort": 8443
}
```

Use a reachable DNS name and route the external TCP port (default `8443`) to the same port on the desktop’s private interface. This exposes your network address to recipients and requires inbound connectivity. QuickDrop does not change DNS, configure routers, install trust roots or renew certificates. Configured direct modes do not silently fall back to the hosted viewer or relay on TLS failure. Update checks remain separate.

</details>

## Development

QuickDrop uses Rust, Tauri 2 and plain HTML, CSS and JavaScript. Install stable Rust and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). Running the desktop app does not require a Node.js frontend build.

```sh
git clone https://github.com/1-DARK/QuickDrop.git
cd QuickDrop
cargo run --locked --manifest-path src-tauri/Cargo.toml
```

For default **Someone** sharing in development, first run `./packaging/tunnel.sh mac` on Apple Silicon, `./packaging/tunnel.sh linux` on Ubuntu x64 or `./packaging/tunnel.sh windows` in a compatible shell for Windows x64. This downloads the checksum-pinned `cloudflared` helper into `src-tauri/target/tunnel/`. Installed builds bundle the helper.

### Code map

| Path | Responsibility |
| :--- | :--- |
| [ui/](ui/) | Desktop editor, transfer dialogs, themes and update prompts. [nearby.js](ui/nearby.js) and [inbox.js](ui/inbox.js) manage separate workflows. |
| [src-tauri/src/main.rs](src-tauri/src/main.rs) | Tauri commands, QR generation, browser transfer state, claims and receipts. |
| [nearby/](src-tauri/src/nearby/) | Discovery, TLS pairing, consent, file streaming, progress and cancellation. |
| [network.rs](src-tauri/src/network.rs) · [tunnel.rs](src-tauri/src/tunnel.rs) | Browser endpoints, direct HTTPS, connection limits, relay lifecycle and readiness checks. |
| [channel.rs](src-tauri/src/channel.rs) · [stream.rs](src-tauri/src/stream.rs) | Browser encryption, receipts, chunk ordering and encrypted staging. |
| [files.rs](src-tauri/src/files.rs) · [photo.rs](src-tauri/src/photo.rs) · [inbox.rs](src-tauri/src/inbox.rs) | Browser file validation, image metadata removal, phone uploads and explicit saving. |
| [docs/receive/](docs/receive/) | Static browser receiver, bundled cryptography and offline page cache. |
| [desktop.rs](src-tauri/src/desktop.rs) · [updates.rs](src-tauri/src/updates.rs) | Mac shortcut, clipboard and window behavior; signed desktop updates. |
| [src-tauri/smoke/](src-tauri/smoke/) · [packaging/](packaging/) | Desktop and browser integration checks, installers, verification and signing. |

### Tests

Run from the repository root:

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

On macOS, `./test-mac.sh` uses Swift, Tauri and a phone-sized WebKit view to check QR decoding, clipboard and shortcut behavior, Nearby visibility, file drops and transfers in both directions. The smoke build uses loopback.

`node src-tauri/smoke/names.cjs` checks that the browser receiver and the desktop clean filenames identically, using `src-tauri/tests/fixtures/filenames.json`.

For the Nearby suite including loopback multicast discovery:

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop nearby:: -- --include-ignored
```

Loopback tests do not verify transfers between physical Mac, Windows or Linux devices, native notifications, network permissions or camera behavior. For a manual check, use two laptops, compare codes, try decline and cancellation after one confirmation, then send a nested folder and compare the received files.

<details>
<summary>Opt-in LAN, large-file and public tunnel tests</summary>

Run only the tests you intend. Browser tests require Chrome and `playwright-core` resolvable by Node. LAN tests open a private listener and substitute local viewer assets for GitHub Pages. The gigabyte test needs at least 1 GB of free temporary space. The final two tests create **public Cloudflare tunnels** for generated samples and require the helper above.

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop tests::lan_browser -- --ignored --exact
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop inbox::tests::lan_upload_browser -- --ignored --exact
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop stream::tests::gigabyte_round_trip -- --ignored --exact
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop tunnel::live_sample -- --ignored --exact --nocapture
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop tunnel::tests::live_browser -- --ignored --exact --nocapture
```

The live browser test opens the hosted receiver, checks an incorrect OTP followed by the correct one, verifies a two-chunk file and confirms delivery.

</details>

### Encrypted receiver

GitHub Pages serves `/docs` from the separate `receiver` branch, not `main`. Review changes to `docs/receive/` separately and promote them through a PR targeting `receiver` before releasing. Deploy `offline.js` with the viewer. Keep v1 compatibility for older clients and avoid analytics or third-party scripts. The [release workflow](.github/workflows/release.yml) compares the live receiver with the release commit. Forks must update the hard-coded viewer URL, allowed origins, service worker scope and release checks before distributing.

### Packaging

| Command | Result |
| :--- | :--- |
| `./package-mac.sh` | Builds an ad-hoc signed `QuickDrop.app` on Apple Silicon. Quit any running copy first. |
| `./package-dmg.sh` | Builds the app and verifies `dist/QuickDrop-arm64.dmg`. |
| `./package-linux.sh` | Builds the `.deb`, AppImage, `linux-version.txt` and `linux.sha256` in `dist/` on Ubuntu 24.04 x64. |
| `./package-windows.sh` | Builds `dist/QuickDrop-Setup-x64.exe` with the WebView2 loader and tunnel helper. |
| `./packaging/verify.sh` | Checks packaged binaries against build outputs and writes installer checksums. Requires all three platform builds and `7zz` or `SEVENZIP`. |

For the Linux preview, install stable Rust and run these commands on Ubuntu 24.04 x64:

```sh
sudo apt update
sudo apt install build-essential curl ca-certificates libdigest-sha-perl python3 pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev libwayland-dev dpkg-dev desktop-file-utils squashfs-tools
./package-linux.sh
(cd dist && sha256sum -c linux.sha256)
sudo apt install ./dist/QuickDrop-linux-amd64.deb
```

Windows cross-packaging requires `rustup target add x86_64-pc-windows-gnu`, MinGW-w64 and NSIS 3. Put the linker, resource compiler, `dlltool` and `makensis` on `PATH`. Set `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc` when cross-compiling.

### CI and releases

[CI](.github/workflows/ci.yml) checks RustSec advisories and dependency sources, JavaScript and shell syntax, formatting, Clippy, Rust tests on macOS, Windows and Linux, Linux packaging and launch under Xvfb, and macOS desktop and phone smoke tests. [Dependabot](.github/dependabot.yml) checks Cargo and GitHub Actions weekly.

<details>
<summary>Maintainer checklist: versioning, signing and publication</summary>

1. Update `src-tauri/Cargo.toml`, the `quickdrop` entry in `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, `package-mac.sh` and `packaging/share/Info.plist` (including both build numbers), and `packaging/windows.nsi`. Update this guide as needed.
2. Merge into `main`. Verify CI on that exact commit and check that the deployed receiver matches `docs/receive/`.
3. Choose the appropriate release process below. Never fall back to a community build automatically after a publisher signing error.

**Community release (local only):** From a clean checkout on Apple Silicon, build the Mac and Windows installers. Download the `quickdrop-linux-amd64` CI artifact from the tested main commit and extract all four files into `dist/` **before signing**. Run `node packaging/sign-updates.mjs --community`. This checks Linux versions and hashes, creates `QuickDrop.app.tar.gz`, signs all four updater artifacts and tests `latest.json` against the configured public key. It uses `npx` and, by default, `~/.tauri/quickdrop.key` and its `.pub` file. Do not replace any installer after signing. Check the release asset hashes before publishing. Target the tested commit and disclose the missing platform signatures and notarization.

**Publisher-signed release:** Restrict the GitHub `release` environment to `main` and require approval. Configure `TAURI_SIGNING_PRIVATE_KEY` and the platform credentials required by [sign-platforms.sh](packaging/sign-platforms.sh): `MAC_CERT_P12_B64`, `MAC_CERT_PASSWORD`, `MAC_SIGN_IDENTITY`, `APPLE_API_KEY_P8_B64`, `APPLE_KEY_ID`, `APPLE_ISSUER_ID`, `WIN_CERT_PFX_B64` and `WIN_CERT_PASSWORD`. Never commit private keys. Back up the updater key securely; installed clients trust the public key in [tauri.conf.json](src-tauri/tauri.conf.json).

Run **Actions → Release → Run workflow** on `main` with the new version **without** `v`. Do not create the tag first. The workflow checks the version, reruns CI, signs and notarizes the Mac build, checks Authenticode and timestamp trust on Windows, verifies updater signatures and publishes the tested commit. A push alone does not publish.

Both processes publish seven assets: `QuickDrop-arm64.dmg`, `QuickDrop-Setup-x64.exe`, `QuickDrop-linux-amd64.deb`, `QuickDrop-linux-amd64.AppImage`, `QuickDrop.app.tar.gz`, `latest.json` and `SHA256SUMS`.

</details>
