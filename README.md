<h1 align="center">
  <img src="docs/banner.svg" width="100%" alt="QuickDrop — From desktop to phone">
</h1>

<p align="center">
  Send a note, link, or photo to your phone with a scan.<br>
  No account or companion app required. Choose a local transfer or an internet link.
</p>

<p align="center">
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg"><img src="https://img.shields.io/badge/macOS-Apple%20Silicon-08765b?style=for-the-badge&amp;logo=apple&amp;logoColor=white" alt="Download for macOS (Apple Silicon)"></a>
  <a href="https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe"><img src="https://img.shields.io/badge/Windows-x64-08765b?style=for-the-badge" alt="Download for Windows x64"></a>
</p>

<p align="center">
  <a href="#install">Install</a> · <a href="#first-transfer">First transfer</a> · <a href="#shortcuts">Shortcuts</a> · <a href="#privacy">Privacy</a> · <a href="#development">Development</a>
</p>

## Install

| Platform | Download | Setup |
| :--- | :--- | :--- |
| macOS · Apple Silicon | [QuickDrop-arm64.dmg](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-arm64.dmg) | Quit any running copy, open the disk image, and drag **QuickDrop** into **Applications**. |
| Windows · x64 | [QuickDrop-Setup-x64.exe](https://github.com/1-DARK/QuickDrop/releases/latest/download/QuickDrop-Setup-x64.exe) | Run the installer for your user account, then open **QuickDrop** from Start. Requires the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). |

The Mac app is ad-hoc signed and not notarized by Apple. The Windows installer is unsigned. You can check both downloads against the [SHA-256 checksums](https://github.com/1-DARK/QuickDrop/releases/latest/download/SHA256SUMS).

### Updates

On Apple Silicon Macs and Windows x64, QuickDrop checks GitHub Releases at launch and every six hours while running. This sends a request to GitHub, not your notes or photos. If a newer stable version has an installer for your platform, choose **Download update** to open it in your browser. Save any draft elsewhere, quit QuickDrop, then install the download as above. **Later** hides that version until you restart QuickDrop.

## First transfer

**Sending a link?** Choose **Offline QR**, paste the link, and click **Save & share**. Scan the code with your phone. The link itself is in the QR code, so the devices don’t need to be on the same network.

**Sending a longer note or a photo?** Use Wi-Fi:

1. Connect your computer and phone to the **same trusted Wi-Fi** network.
2. Select **Myself**, paste a note, and click **Save & share**. For a photo, click **Photo**, review the preview, then choose **Share over Wi-Fi**.
3. Keep QuickDrop open. Scan the QR code with your phone’s camera, or open the displayed address (including `http://` and the port) and enter the six digits.
4. Tap **Copy text** or **Download photo** before refreshing or leaving the page. If needed, press and hold the image to save it.

| | Offline QR | Wi-Fi |
| :--- | :--- | :--- |
| **What’s in the QR?** | The text itself | A one-time local link |
| **Text** | Up to 512 UTF-8 bytes | Up to 16,000 UTF-16 code units in the editor |
| **Photos** | Not supported | One JPEG, PNG, or WebP up to 10 MiB |
| **Access** | Anyone with a copy can scan it again | One successful claim within five minutes |
| **Phone needs** | A QR reader that displays text | A browser on the same network |

> [!TIP]
> **Save & share** creates a snapshot in memory, not a file. Sharing a photo or clipboard text leaves your draft untouched. Choose **Back to note** to stop an active Wi-Fi transfer.

## Send to someone over the internet (beta)

1. Select **Someone**, then choose a note, clipboard text on Mac, or a photo. Confirm **Create internet link**.
2. Send the link or QR to the recipient. Choose **Show OTP** and give them the six digits separately, for example by voice.
3. Keep QuickDrop open. The recipient enters the OTP in their browser. The link closes after one successful claim, two incorrect attempts across all devices, five minutes, or cancellation. Start a new share to try again.

The link and QR exclude the OTP. Anyone who has both can claim the transfer. QuickDrop uses [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/) for this experimental feature. The connection uses HTTPS and Cloudflare processes the traffic, including the OTP and file contents. Avoid secrets. Temporary links may take a few seconds to become reachable. **Myself** and **Offline QR** do not use the tunnel.

## Shortcuts

| Action | macOS | Windows |
| :--- | :--- | :--- |
| Save & share | <kbd>⌘</kbd> + <kbd>S</kbd> | <kbd>Ctrl</kbd> + <kbd>S</kbd> |
| Show QuickDrop from another app | <kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>D</kbd> | — |
| Quit QuickDrop | <kbd>⌘</kbd> + <kbd>Q</kbd> | Close the window |

On macOS, closing the window stops sharing and hides QuickDrop. Your draft stays in memory until you clear it or quit. **Share clipboard** reads plain text only when clicked, up to 64 KiB of UTF-8 text. The 512-byte limit still applies in Offline QR mode.

Choose **Light**, **Dark**, or **System** in the header. QuickDrop remembers your choice locally, while the phone page follows the phone’s theme.

## Privacy

> [!WARNING]
> Wi-Fi transfers use **unencrypted local HTTP**. Use a trusted network and avoid sharing secrets. Photos retain their original metadata, which may include location data.

- **Wi-Fi:** The QR link and six-digit code unlock the same snapshot. The first successful request consumes it, even if the connection drops before the phone receives the response. Five failed guesses, cancellation, or five minutes also end the transfer.
- **Offline QR:** QuickDrop starts no server. The code never expires, so a screenshot remains readable after you close the window.
- **On your computer:** QuickDrop writes no note files. Quitting discards the draft. Stopping a transfer can’t erase a copy already received on a phone.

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

On macOS, quit QuickDrop and run `./test-mac.sh` with the Swift compiler installed. It runs the Rust tests and opens a temporary Tauri window to check Unicode QR decoding, clipboard sharing, shortcut registration, and both Wi-Fi entry paths in a phone-sized WebKit view. It uses loopback, so it doesn’t test a physical camera, network permissions, or routing between devices.

### Packaging

| Command | Output |
| :--- | :--- |
| `./package-mac.sh` | Ad-hoc signed `QuickDrop.app` for the host architecture. Quit QuickDrop first. |
| `./package-dmg.sh` | Builds and verifies the macOS disk image. |
| `./package-windows.sh` | Builds the x64 NSIS installer with the matching WebView2 loader DLL. |

Packaging scripts fetch checksum-pinned cloudflared binaries (Apple Silicon or Windows x64) into the build cache. For development run `./packaging/tunnel.sh mac` or `./packaging/tunnel.sh windows` before using internet sharing. The opt-in live sample test uses a public tunnel and is excluded from regular tests.

For Windows packaging, install the `x86_64-pc-windows-gnu` Rust target, MinGW-w64 cross tools, and NSIS 3. Make sure the linker, resource compiler, `dlltool`, and `makensis` are on `PATH`.

### Publishing a release

Build both installers on Apple Silicon from a clean, pushed commit. With `7zz` and the GitHub CLI installed, verify the builds and publish them together. Replace `vX.Y.Z` with the app version. Keep the filenames stable so the latest-release links continue to work. The generated `dist/` directory stays local.

```sh
./packaging/verify.sh && gh release create vX.Y.Z --target "$(git rev-parse HEAD)" --generate-notes \
  dist/QuickDrop-arm64.dmg dist/QuickDrop-Setup-x64.exe dist/SHA256SUMS
```
