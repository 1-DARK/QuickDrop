<h1 align="center">
  <img src="docs/banner.svg" width="100%" alt="QuickDrop — Desktop ↔ Phone">
</h1>

<p align="center">
  Move notes, photos, videos and folders between laptops or share with a phone using a QR code.<br>
  No account or phone app required. Share both ways over Wi-Fi, or send an internet link from your desktop.
</p>

<p align="center">
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg"><img src="https://img.shields.io/badge/macOS-Apple%20Silicon-08765b?style=for-the-badge&amp;logo=apple&amp;logoColor=white" alt="Download for macOS (Apple Silicon)"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe"><img src="https://img.shields.io/badge/Windows-x64-08765b?style=for-the-badge" alt="Download for Windows x64"></a>
</p>

<img src="docs/scan-flow.png" width="100%" alt="QuickDrop Wi-Fi demo: save a picnic note on the desktop, scan its one-time QR code, then copy the note in the phone browser.">

<p align="center">
  <a href="#install">Install</a> · <a href="#first-transfer">Send to phone</a> · <a href="#receive-from-phone-v017">Receive from phone</a> · <a href="#file-types-and-privacy">File limits</a> · <a href="#privacy">Privacy</a> · <a href="#development">Development</a>
</p>

## What’s new in [v0.2.0](https://github.com/1-DARK/QuickDrop/releases/tag/v0.2.0)

- [**Nearby**](#nearby-laptop-to-laptop) sends notes, files and folders directly between laptops on the same network, without an internet relay.
- Receiving is opt-in. Compare the eight-digit code on both laptops and confirm within 60 seconds.
- Send up to 500 files, 5 GB per file and 10 GB total. Track progress and speed or cancel from either device.

### Previous release: [v0.1.11](https://github.com/1-DARK/QuickDrop/releases/tag/v0.1.11)

- **Someone** checks the internet link before sharing it. If DNS is slow, QuickDrop can wait for it to recover or try one fresh address.
- See elapsed time during setup and a clear message when Cloudflare limits new links. Retry without retyping a note or selecting files again.
- Only connection setup is retried automatically. The two-attempt OTP limit, one-time claim and 15-minute expiry are unchanged.

### Previous release: [v0.1.10](https://github.com/1-DARK/QuickDrop/releases/tag/v0.1.10)

- The phone receiver now has separate file cards, larger download and copy buttons, and icons for **WhatsApp**, **Email** and **X**.
- Tap the half-circle next to **Encrypted** to choose **Light**, **Dark** or **System**. Your phone browser remembers the setting when local storage is available.
- Preview supported audio and video in the browser, or expand a text file to read its first 4 KB. Downloads remain available.
- Scan-only Wi-Fi screens now show the expiry timer without an OTP counter. Code-protected transfers still close after two incorrect attempts.

## Choose a transfer mode

| What you want to do | Choose on your computer | Connection |
| :--- | :--- | :--- |
| Send a short note or link to a phone | **Offline QR** | No network needed to scan |
| Send a note or files to a nearby phone | **Myself** | Same Wi-Fi |
| Send between two laptops | [**Nearby**](#nearby-laptop-to-laptop) | Same private Wi-Fi or Ethernet |
| Send a note or files from a phone | **Receive from phone** | Same Wi-Fi |
| Send a link to someone elsewhere | [**Someone**](#send-to-someone-over-the-internet-beta) | Internet on both devices |

For Wi-Fi transfers, the phone needs internet on its first visit to load the [browser receiver](#certificate-free-wi-fi-v016), unless you configure [direct HTTPS](#local-https-setup). The contents travel over Wi-Fi, not through an internet relay.

## Nearby: laptop to laptop

Install **QuickDrop v0.2.0 or later** on both laptops. It uses the local network only, independently of Cloudflare, the browser receiver and mobile transfers.

1. Open **Nearby** on both computers. On the receiving laptop turn **Discoverable** on. Match the temporary name (for example, **Mac 492A**) with the sender’s list. Keep the panel open; minimizing is fine. Closing it stops discovery and any active transfer.
2. On the sender choose the laptop, then **Note**, **Files** or **Folder** and **Send**. The note starts as a copy of the main editor. File selection uses a native picker.
3. **Compare all eight digits on both screens.** Device names are not verified. If the codes differ or you weren’t expecting the request, decline. Both sides must confirm within 60 seconds. No content or filenames are sent before both confirm.
4. Notes appear in the receiver panel. Files are saved in a new `QuickDrop-…` folder under Downloads; nothing is opened automatically. Keep the panels open for delivery confirmation. Cancellation or a network error removes incomplete files during normal operation. After a crash, check Downloads for partial folders.

**Limits:** 500 files, 5 GB per file, 10 GB total. Files retain their names, relative paths and embedded metadata. Dotfiles and empty folders are skipped; symlinks, special files, unsafe paths, certain shortcuts and incompatible filenames are rejected. Files are not scanned for malware. Only accept content from someone you trust. Resume and remembered devices are not supported.

**Network and privacy:** QuickDrop uses mDNS (`_quickdrop._tcp.local.`) on a private IPv4 interface. When discoverable it advertises a random session label, address, TCP port and temporary public certificate. The sender connects directly with TLS 1.3. Before approval the receiver gets a temporary sender label, item count and byte total. Discovery alone does not authenticate the peer: the pairing code comes from the TLS session exporter and must be checked for each transfer. Accepted files are written unencrypted to local storage. The app’s separate update check may use the internet.

Allow local network access on macOS or access on **private networks only** in Windows Firewall. If devices don’t appear, check for guest Wi-Fi isolation, VPNs or blocked multicast (UDP 5353), and reopen Nearby after changing networks. No router port forwarding is required.

## Install

| Platform | Download | Setup |
| :--- | :--- | :--- |
| macOS · Apple Silicon | [QuickDrop-arm64.dmg](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg) | Quit any running copy, open the disk image, and drag **QuickDrop** into **Applications**. |
| Windows · x64 | [QuickDrop-Setup-x64.exe](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe) | Run the installer for your user account, then open **QuickDrop** from Start. Requires the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). |

**Community builds, including v0.2.0:** The Mac app is ad-hoc signed, not Apple notarized. The Windows installer has no publisher signature. Gatekeeper or SmartScreen may warn or block installation. In-app updates on both platforms still require a valid QuickDrop signature. You can check both downloads against the [SHA-256 checksums](https://github.com/1-DARK/QuickDrop/releases/latest/download/SHA256SUMS).

### Updates

Starting with **v0.1.2**, QuickDrop checks GitHub Releases at launch and every six hours on Apple Silicon Macs and Windows x64. Only the update request goes to GitHub, not your notes or photos. Choose **Update now**, copy any draft elsewhere, then confirm **Install update**. QuickDrop downloads the update and verifies its signature and version before closing. On Mac it restarts automatically. On Windows, follow the setup prompts. **Later** hides that version until you restart QuickDrop.

If you’re on v0.1.0 or v0.1.1, install v0.1.2 or newer once using the downloads above. Updater signatures are separate from Apple notarization and Windows code signing.

## First transfer

**Sending a link?** Choose **Offline QR**, paste the link, and click **Save & share**. Scan the code with your phone. The link itself is in the QR code, so the devices don’t need to be on the same network.

**Sending a longer note or files to your phone?** Use Wi-Fi:

1. Connect your computer and phone to the **same trusted Wi-Fi** network.
2. Select **Myself**, paste a note, and click **Save & share**. For files, click **Files** or **Folder**, or drag your selection onto the editor. Review the list and choose **Share over Wi-Fi**. Files never replace your note.
3. Keep QuickDrop open and scan the QR. Use a browser that supports local network access, such as current Chrome on Android, and allow it for `https://1-dark.github.io` when prompted. With direct HTTPS, you can also open the displayed URL and enter the six-digit code.
4. Copy, download or share what you received before leaving the page. The entire batch is single-use. Delivery confirms the browser decoded the batch, not that every item was saved.

| | Offline QR | Wi-Fi |
| :--- | :--- | :--- |
| **What’s in the QR?** | The text itself | A one-time local link |
| **Text** | Up to 512 UTF-8 bytes | Up to 16,000 UTF-16 code units in the editor |
| **Files** | Not supported | 1–50 non-empty files, up to 1 GB combined on Wi-Fi |
| **Access** | Anyone with a copy can scan it again | One successful claim within 15 minutes |
| **Phone needs** | A QR reader that displays text | A browser on the same network |

> [!TIP]
> **Save & share** keeps your note in memory. Large file transfers use encrypted temporary storage. Sharing a photo or clipboard text leaves your draft untouched. Choose **Back to note** to stop an active Wi-Fi transfer.

## Receive from phone (v0.1.7)

1. Connect both devices to the same trusted Wi-Fi. Click **Receive from phone** in the desktop header. Keep the window open and the QR private. Anyone with a copy can send once within 15 minutes.
2. Scan the code with your phone. Allow local network access if prompted. Type a note or select up to 50 files (1 GB combined), then tap **Send to computer**. No app or account is required. The same [browser requirements](#certificate-free-wi-fi-v016) and optional direct HTTPS configuration apply as for sending to your phone.
3. On your computer, review the transfer within 15 minutes of receipt:
   - **Notes:** Choose **Use as draft** or **Append to draft**. If the combined text is too long, use **Select text** and copy the part you want.
   - **Files:** Choose **Save to Downloads**. QuickDrop creates a new `QuickDrop-…` folder with numbered filenames. It never opens the files automatically.
   - **Discard:** Remove the pending transfer without changing your draft or saving files. Closing the window also stops receiving.

> [!IMPORTANT]
> **Received by computer** means the desktop confirmed receipt, not that it saved a copy to Downloads. If the phone cannot confirm delivery, check the computer before sending again.

### File types and privacy

Send **up to 50 non-empty files**. The whole selection must fit within **1 GB on Wi-Fi** (either direction) or **100 MB over the internet**. The individual limits below also apply. MB and GB are decimal. If one file fails validation, the batch is rejected.

| Type | Supported formats | Per file |
| :--- | :--- | ---: |
| Images | JPEG, PNG, WebP, GIF, HEIC, HEIF | 50 MB |
| Video | MP4, MOV, M4V, WebM, MKV, AVI | 1 GB |
| Audio | MP3, WAV, M4A, AAC, FLAC, OGG, Opus | 100 MB |
| Archives | ZIP, RAR | 500 MB |
| Application files | APK, EXE | 500 MB |
| Documents | PDF, DOCX, XLSX, PPTX | 100 MB |
| UTF-8 text | TXT, CSV, Markdown (`.md`) | 25 MB |
| Folder | Sent as a ZIP | 1 GB |

**Folders:** Choose **Folder** or drop one folder on the desktop. On supported mobile browsers, tap **Choose folder as ZIP**. QuickDrop packages up to 50 non-empty files into a single ZIP without compression. The folder limit includes archive overhead. Empty directories are omitted. The ZIP includes relative names, nested folders, original metadata and all selected file types, including files not supported individually. Review the list for sensitive files before sending. If your browser lacks a folder picker, create a ZIP first.

**Share a note:** Tap **WhatsApp**, **Email** or **X** to open a draft. The service receives the text when you tap, even if you don’t send the draft. For long notes, use **Copy text** and paste into the app. Offline QR codes open in the scanner, not the receiver.

**Share a file:** Each received file, including a folder ZIP, has **WhatsApp**, **Email** and **X** controls. Select the destination in your phone’s share menu to attach that file. Browsers cannot preselect or restrict apps, and some file types or sizes may be blocked. X supports compatible media rather than general file attachments. If direct sharing is unavailable, use **Download**. QuickDrop does not forward the transfer link or access code.

**Large transfers:** Keep both devices awake and the phone page open. Larger files travel in authenticated chunks of up to 2 MiB. Progress shows estimated speed and time remaining. The desktop uses encrypted temporary files with in-memory keys, so leave enough disk space for staging and saving. Photos and UTF-8 files are processed individually in memory. The phone browser manages file blobs and may impose lower limits. If a transfer is interrupted, start a new share.

**Privacy and safety:** Standalone files receive generic names. Only individual JPEG, PNG and WebP files have supported metadata removed by the desktop. Other files, including GIF, HEIC, audio, video and archive contents, retain their metadata. QuickDrop does not extract archives, run programs or scan for malware. Only open or install files from trusted sources. Browsers may block some downloads.

### Certificate-free Wi-Fi (v0.1.6)

The QR fragment contains a private IPv4 endpoint, sender public key and one-time token. GitHub Pages supplies the trusted HTTPS viewer, not the payload. QuickDrop exposes only an encrypted transfer API over local HTTP in this mode, never executable HTML or JavaScript. The network can observe connection details, sizes and timing, and interrupt delivery. You must trust the viewer and the source of the QR. The receiver caches only its public HTML and JavaScript for later offline use. A cached visit in the same browser may work offline; private browsing, cache eviction, a different camera browser, or browser restrictions can prevent it. Some browsers block HTTPS-to-LAN requests entirely. For reliable first-use offline transfers, configure direct HTTPS or use Offline QR for short text. Never disable browser security to make a transfer work.

### Local HTTPS setup

**Optional since v0.1.6, required in v0.1.5:** Serve the phone page directly from the desktop over HTTPS. The phone must trust a certificate for the actual address. If a Wi-Fi certificate, key or host is configured, QuickDrop will not silently switch to the hosted viewer on TLS errors. Never click through a certificate warning.

1. Choose a DNS name you control that resolves on your Wi-Fi to the desktop’s private IPv4 address. Obtain a matching TLS certificate from a trusted CA (for example, using DNS validation). Alternatively, use a managed private CA already trusted by the phone and a certificate with the desktop IP in its subject alternative names.
2. Create `~/Library/Application Support/app.quickdrop.notepad/` on macOS or `%APPDATA%\app.quickdrop.notepad\` on Windows. Put the PEM chain (leaf first) in `wifi-chain.pem` and matching unencrypted PEM private key in `wifi-key.pem`. Restrict key access to your account (`chmod 600` on macOS). Do not distribute the key or use your CA’s private key.
3. For DNS, create `network.json` there with `{"wifiHost":"drop.example.org"}` using your own name. Omit `wifiHost` for an IP certificate. QuickDrop reads the files on each share. It does not edit DNS, install roots or renew certificates.

## Send to someone over the internet (beta)

1. Select **Someone**, then choose a note, clipboard text on Mac, or files. Confirm **Create internet link**.
2. Send the complete link (including everything after `#`) or QR to the recipient. Choose **Show OTP** and give them the six digits separately, for example by voice.
3. Keep QuickDrop open. The recipient enters the OTP in their browser. The link closes after one successful claim, two incorrect attempts across all devices, 15 minutes, or cancellation. Start a new share to try again.

**Default relay mode:** Check the origin and path `https://1-dark.github.io/QuickDrop/receive/` before entering the OTP. v0.1.4 links have a `#v1.` fragment. Since v0.1.5, relay links use `#v2.`. The desktop waits briefly for DNS, then checks the temporary address before showing a link. If the first tunnel stops or stays unreachable, QuickDrop closes it and tries one fresh address. **Trying a new address** indicates that second attempt. Setup normally has a 45-second budget. If the system resolver cannot find an address, **Waiting for DNS** allows up to 75 extra seconds in total for cached lookup failures to expire. The address must then pass the HTTPS check. You can cancel at any time. If Cloudflare rate-limits link creation, QuickDrop stops automatic retries and pauses new relay requests for one minute. Wait a few minutes or use Wi-Fi. The phone also checks readiness before sending the code. QuickDrop never automatically resubmits an OTP or a claim. Anyone with both the link and OTP can claim the transfer.

**Direct HTTPS mode (v0.1.5):** To serve the receiver and transfer directly without GitHub Pages or Cloudflare, add `"internetHost":"send.example.org","internetPort":8443` to the same `network.json` object. Use your own reachable DNS name and trusted `internet-chain.pem` and `internet-key.pem` as above. The port defaults to 8443. Route that external TCP port to the same port on your desktop’s private IPv4 interface using infrastructure you control. QuickDrop does not configure your firewall or router. This exposes your network address to the recipient and requires inbound connectivity. The link should point to your configured HTTPS host. Direct mode never falls back to a relay on connection failure. GitHub update checks are separate.

**Delivery (v0.1.5):** The first valid claim consumes the share immediately. The encrypted response contains a random, single-use receipt. The receiver returns it only after authenticating and decoding the content. **Delivered** confirms browser receipt, not that a human read or saved the file. After 15 minutes without a valid receipt the sender sees **Delivery not confirmed**; check with the recipient before sharing again.

## Shortcuts

| Action | macOS | Windows |
| :--- | :--- | :--- |
| Save & share | <kbd>⌘</kbd> + <kbd>S</kbd> | <kbd>Ctrl</kbd> + <kbd>S</kbd> |
| Show QuickDrop from another app | <kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>D</kbd> | — |
| Quit QuickDrop | <kbd>⌘</kbd> + <kbd>Q</kbd> | Close the window |

On macOS, closing the window stops sharing and hides QuickDrop. Your draft stays in memory until you clear it or quit. **Share clipboard** reads plain text only when clicked, up to 64 KiB of UTF-8 text. The 512-byte limit still applies in Offline QR mode.

Choose **Light**, **Dark**, or **System** in the desktop header. On your phone, tap the half-circle icon next to **Encrypted** for the same options. **System** follows the device’s appearance. The app and phone browser remember their choices separately when local storage is available.

## Privacy

> [!WARNING]
> **Version matters:** v0.1.3 and earlier do not have application-layer encryption. Their local HTTP traffic is readable on the network, and Cloudflare handles plaintext internet transfers. v0.1.2 and earlier also send the original photo, which may include GPS coordinates.

- **Relayed internet sharing (v0.1.4 and later):** End-to-end encryption between QuickDrop and the recipient’s browser protects the code and content from the [Cloudflare relay](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/). The relay can still see connection metadata, traffic size and timing, and can interrupt a transfer. GitHub Pages serves the receiver independently. The fragment with the relay address and sender public key is not part of the HTTP request to GitHub. You must trust the receiver site, both devices and the channel used to send the link.
- **Wi-Fi:** Keep the QR private. A scan authorizes one transfer in the displayed direction. The phone cannot browse the computer or retrieve files through an upload link. The desktop serves its own receiver when direct HTTPS is configured; otherwise, the phone uses the HTTPS viewer from GitHub Pages.
- **One-time access:** Network links expire after 15 minutes or on cancellation. Two wrong codes across all devices close a code-protected transfer. A successful claim consumes the link even if delivery is interrupted.
- **Individual JPEG, PNG and WebP photos:** QuickDrop removes embedded location, camera, timestamp and comment data without recompressing pixels or changing the original. It preserves display orientation. If metadata removal fails, sharing stops. Check for visible addresses or other private details.
- **Offline QR:** QuickDrop starts no server. The code never expires, so a screenshot remains readable after you close the window.
- **Disruption:** v0.1.5 uses random paths, limits concurrent connections and the rate per peer and per transfer, and enforces timeouts. Relayed requests share the loopback peer limit. This reduces disruption but cannot prevent it: someone with the link can still use up both attempts.
- **Memory:** QuickDrop writes no note files. It clears owned transfer buffers, codes, keys and receipts when no longer needed, and removes the phone preview on page exit. This is best-effort, not guaranteed erasure of JavaScript strings, OS buffers, swap, clipboard history or saved copies. Closing the Mac window preserves your draft; clear it or quit to discard it.

## Troubleshooting

<details>
<summary><strong>My phone can’t open the Wi-Fi link.</strong></summary>

Check that both devices are on the same network and that the computer allows local network access. Guest networks may block connections between devices. QuickDrop uses the private IPv4 address on the default route, so a VPN or firewall can interfere. If the transfer was already claimed or expired, share again to get a fresh link.

</details>

<details>
<summary><strong>My camera searches the web instead of showing the note.</strong></summary>

Some camera apps treat offline text as a search query. Use a QR reader with a plain-text view to copy the note. If the note exceeds 512 UTF-8 bytes, switch to Wi-Fi. Emoji and some letters take more than one byte each.

</details>

<details>
<summary><strong>The Mac shortcut is unavailable.</strong></summary>

Check for another running copy of QuickDrop or another app using <kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>D</kbd>. Quit the conflicting app, then restart QuickDrop.

</details>

## Development

QuickDrop uses **Tauri 2** and **Rust** with a plain HTML, CSS, and JavaScript interface. Install the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/) and Rust. There’s no Node.js build step.

```sh
git clone https://github.com/1-DARK/QuickDrop.git
cd QuickDrop
cargo run --locked --manifest-path src-tauri/Cargo.toml
```

### Tests

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

On macOS, run `./test-mac.sh` with the Swift compiler installed. It runs the Rust tests and opens a temporary Tauri window to check the installed version, Unicode QR decoding, clipboard sharing, shortcut registration, file drops and transfers in both directions using a phone-sized WebKit view. It uses loopback, so it doesn’t test a physical camera, network permissions, or routing between devices.

### Encrypted receiver

Each transfer has a fresh desktop key pair. The browser generates a fresh key pair for each claim. QuickDrop uses NaCl `box` (X25519, XSalsa20 and Poly1305) through `dryoc` and the bundled [TweetNaCl.js 1.0.3](https://www.npmjs.com/package/tweetnacl/v/1.0.3) `nacl-fast.min.js` ([license](docs/receive/tweetnacl-LICENSE.txt)). The six digits authorize a transfer; they are not an encryption key. The phone sends its public key, a random nonce and an authenticated encrypted claim. The desktop replies with a fresh nonce and authenticated encrypted content including the file type. A verification error stops the transfer without a plaintext fallback.

**Hosting prerequisite for relay and certificate-free Wi-Fi:** GitHub Pages deploys `/docs` from the separately protected `receiver` branch, not `main`. Review changes to `docs/receive/` separately and promote those files through a pull request targeting `receiver` before releasing. Preserve v1 support for older clients. Keep `docs/receive/` static and free of analytics or third-party scripts. The release workflow compares the live receiver files with the release commit. Forks must change the receiver URL and allowed origin in Rust and the workflow before distributing. Direct HTTPS loads the receiver from the desktop. Deploy `offline.js` alongside the receiver. To test certificate-free Wi-Fi with a generated sample on a private LAN, install Chrome and make `playwright-core` resolvable by Node, then run `cargo test --manifest-path src-tauri/Cargo.toml --locked --bin quickdrop tests::lan_browser -- --ignored --exact`. This substitutes the local viewer assets for GitHub Pages but sends real encrypted LAN requests. For the reverse direction, use the same command with `inbox::tests::lan_upload_browser` instead of `tests::lan_browser`.

### Packaging

| Command | Output |
| :--- | :--- |
| `./package-mac.sh` | Ad-hoc signed `QuickDrop.app` for the host architecture. Quit QuickDrop first. |
| `./package-dmg.sh` | Builds and verifies the macOS disk image. |
| `./package-windows.sh` | Builds the x64 NSIS installer with the matching WebView2 loader DLL. |

Packaging scripts fetch checksum-pinned cloudflared binaries (Apple Silicon or Windows x64) into the build cache. For development run `./packaging/tunnel.sh mac` or `./packaging/tunnel.sh windows` before using internet sharing. The opt-in tests below create public tunnels with generated samples only. The second test needs Chrome and `playwright-core` resolvable by Node. It opens the hosted receiver, checks a wrong OTP followed by the correct OTP, downloads a two-chunk file, verifies the bytes and confirms delivery. Neither test runs in the regular suite.

```sh
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop tunnel::live_sample -- --ignored --exact --nocapture
cargo test --locked --manifest-path src-tauri/Cargo.toml --bin quickdrop tunnel::tests::live_browser -- --ignored --exact --nocapture
```

For Windows packaging, install the `x86_64-pc-windows-gnu` Rust target, MinGW-w64 cross tools, and NSIS 3. Make sure the linker, resource compiler, `dlltool`, and `makensis` are on `PATH`.

### CI and releases

[CI](.github/workflows/ci.yml) runs on pull requests, pushes to `main` and a weekly schedule. It checks RustSec advisories and dependency sources with `cargo deny --manifest-path src-tauri/Cargo.toml --locked check advisories sources`. Dependabot checks Cargo and action updates weekly. It checks JavaScript and shell syntax, Rust formatting and Clippy, runs Rust tests on macOS and Windows, and runs the desktop and phone smoke tests on macOS. These jobs have read-only repository access and do not receive the signing key.

**One-time setup:** In GitHub **Settings → Environments**, restrict `release` to `main` and require reviewer approval. This repository has those controls enabled. Store the contents of the existing `~/.tauri/quickdrop.key` as the environment secret `TAURI_SIGNING_PRIVATE_KEY`. Back up the key securely outside Git. Existing installs trust only the public key in `src-tauri/tauri.conf.json`.

**Publisher signing:** [sign-platforms.sh](packaging/sign-platforms.sh) uses separate release environment secrets. Supply `MAC_CERT_P12_B64`, `MAC_CERT_PASSWORD`, `MAC_SIGN_IDENTITY` (full `Developer ID Application: …` name), `APPLE_API_KEY_P8_B64`, `APPLE_KEY_ID`, `APPLE_ISSUER_ID` (team App Store Connect key), and `WIN_CERT_PFX_B64`, `WIN_CERT_PASSWORD` (trusted Authenticode certificate including its chain). `_B64` values are base64-encoded files, not paths. Never commit or paste private keys into issues. Hardware-backed or managed Windows credentials require a compatible signing provider instead of the PFX step. Local development builds are not publisher-signed. The workflow blocks publication on missing credentials, invalid signatures or failed notarization.

**Community releases (local only):** Use a clean checkout of the exact `main` commit that passed CI. Verify that the live receiver matches `docs/receive/`, build both installers on Apple Silicon, then explicitly run `node packaging/sign-updates.mjs --community`. This verifies packaging, generates checksums, signs both updater artifacts and tests the signed manifest without requiring platform certificates. Never fall back automatically after a publisher signing error. Publish the five assets listed in the release workflow as a GitHub Release targeting that exact commit. Label the release **Community build** and disclose the missing publisher signatures and notarization. The GitHub Actions publisher workflow remains strict.

**To publish a publisher-signed release:**

1. Update `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, `package-mac.sh` and `packaging/windows.nsi` together. Merge the changes into `main`.
2. Open **Actions → Release → Run workflow**. Select `main` and enter the version without `v` (for example, `0.1.2`). Do not create the tag first.
3. Approve the `release` deployment if required. The [release workflow](.github/workflows/release.yml) checks the version, reruns CI on the selected commit, builds and verifies both installers, signs the updates, and tests the signatures in `latest.json`. Only then can the publish job create the tag and GitHub Release. Pushes alone never publish.

For a local development packaging check, build both installers on Apple Silicon and run `./packaging/verify.sh` with `7zz` available. This does not sign or publish. `node packaging/sign-updates.mjs` requires verified publisher-signed artifacts, `osslsigncode` and `npx`; it uses `~/.tauri/quickdrop.key` and its `.pub` file by default.
