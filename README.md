# QuickDrop

## Install

- **Apple Silicon Mac** — Open `dist/QuickDrop-arm64.dmg` and drag QuickDrop into Applications. Quit older copies first. The app is ad-hoc signed and has no Apple notarization.
- **Windows x64** — Run `dist/QuickDrop-Setup-x64.exe` to install for the current user. Launch from the Start menu. Microsoft Edge WebView2 Runtime is required. The installer includes the loader DLL and is unsigned.

## Offline QR

Select **Offline QR** at the bottom of the editor, enter text and choose **Save & share**. A QR reader on your phone can read up to 512 UTF-8 bytes directly. A character can take multiple bytes. Some camera apps offer actions such as opening a link or searching instead of showing the text. Use a QR reader with a plain-text view to copy it.

QuickDrop starts no server for this mode. There is no manual code or expiry. A screenshot or photo can be read again. Keep the code private.

## Wi-Fi transfer

Select **Wi-Fi**. Type or paste text, then choose **Save & share** or press ⌘S (Ctrl+S on Windows and Linux). Keep the sharing window open. On a phone connected to the same trusted Wi-Fi, scan the QR code with the camera and open the link. Alternatively, type the complete address including http:// and the port into a browser and enter the six digits.

Use **Copy text** on the phone before refreshing or leaving the page. A successful request consumes the transfer even if the connection drops before the response arrives. Choose **Back to note** to stop sharing. Save again to retry.

## Photos

Click **Photo**, select one JPEG, PNG or WebP up to 10 MiB, then confirm **Share over Wi-Fi** in the preview. Your note stays in the editor. Scan the QR or enter the six digits on the phone. Choose **Download photo** or press and hold the picture to save it before leaving the page.

Photos use the same unencrypted, one-time Wi-Fi transfer as notes. The original bytes are sent, including any embedded location and camera metadata. QuickDrop gives the download a generic filename. Offline QR is for text only.

## Mac shortcuts and clipboard

Launch QuickDrop once, then press **⌘⇧D** from any app to show the window. Closing the window hides it, stops sharing, and keeps the draft in memory. Use **⌘Q** to quit and release the shortcut. If the header says “Shortcut unavailable”, check for another running copy or an app using the same shortcut, then restart QuickDrop.

Choose **Share clipboard** to generate a QR and code for the current plain text without changing your draft. QuickDrop reads the clipboard only on that click. It accepts up to 64 KiB of UTF-8 text. The selected mode and its limits apply to clipboard text too.

## Appearance

Choose the sun, moon, or monitor in the top right to use Light, Dark, or System. QuickDrop remembers your choice locally and defaults to System. The receiver follows the phone’s own appearance setting.

## Privacy and limits

- Save creates a temporary snapshot in memory. Quitting discards the editor contents. The app writes no note files.
- In Wi-Fi mode, one successful claim, five failed guesses, cancellation, or five minutes ends sharing. The QR and manual code grant access to the same snapshot. Closing sharing does not erase a copy already opened on a phone.
- The local HTTP connection is unencrypted. Use a trusted network and avoid secrets. Anyone able to read the code and reach the address can claim the note.
- The editor accepts up to 16,000 UTF-16 code units. The receiver displays plain text.
- The app uses the private IPv4 interface selected by the default route. Guest Wi-Fi isolation, a VPN, or a firewall can prevent access. Allow local network access for QuickDrop when prompted.

## Development

With Rust and Tauri 2 platform prerequisites installed, run `cargo run --locked --manifest-path src-tauri/Cargo.toml`. There is no Node build step. Run `cargo test --locked --manifest-path src-tauri/Cargo.toml` for the loopback transfer test.

On macOS, quit QuickDrop and run `./package-mac.sh` to rebuild the local ad-hoc signed release app for the host architecture. Run `./package-dmg.sh` to build and verify the disk image.

For Windows builds, install the Rust `x86_64-pc-windows-gnu` target, MinGW-w64 cross tools and NSIS 3. With the linker, resource compiler, dlltool and makensis available on PATH, run `./package-windows.sh`. The installer includes the matching x64 WebView2Loader.dll from the Tauri build output.

Run `./test-mac.sh` on macOS with the Swift compiler installed to run the Rust tests and launch a temporary Tauri test window. It checks offline Unicode decoding, clipboard sharing and shortcut registration, then decodes the displayed QR with Core Image, opens the URL in a 375-pixel WebKit view, and repeats with the manual code. The test uses loopback only. It doesn't check physical camera focus, device permissions, or network routing between devices. The smoke feature is excluded from normal builds.
