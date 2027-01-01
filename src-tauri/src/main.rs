#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use axum::{
    body::Bytes,
    extract::State,
    http::{header, StatusCode},
    response::Html,
    routing::{get, post},
    Router,
};
use qrcode::{bits::Bits, render::svg, EcLevel, QrCode, Version};
use serde::Serialize;
use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::oneshot;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

mod channel;
mod files;
mod inbox;
mod nearby;
mod network;
mod photo;
mod stream;
mod tunnel;
const TTL: Duration = Duration::from_secs(900);
type Shared = Arc<Mutex<Transfer>>;
#[derive(Default)]
struct Current(
    Mutex<Option<Shared>>,
    Mutex<Vec<std::sync::Weak<Mutex<Transfer>>>>,
    Arc<Mutex<Option<stream::Stage>>>,
);

#[derive(Debug, PartialEq, ZeroizeOnDrop)]
struct Payload {
    #[zeroize(skip)]
    mime: &'static str,
    bytes: Vec<u8>,
}
struct Transfer {
    #[cfg(target_os = "macos")]
    clipboard_change: Option<isize>,
    sender: Option<channel::Sender>,
    receipt: Option<Zeroizing<[u8; channel::RECEIPT_LEN]>>,
    payload: Option<Payload>,
    large: Option<stream::Batch>,
    upload: Option<stream::Stage>,
    download: Option<stream::Download>,
    code: String,
    token: Option<String>,
    end: Instant,
    attempts: u8,
    status: &'static str,
    tunnel: Option<tunnel::Tunnel>,
    stop: Option<oneshot::Sender<()>>,
}
impl Drop for Transfer {
    fn drop(&mut self) {
        self.clear_access();
    }
}
impl Transfer {
    fn clear_access(&mut self) {
        self.code.zeroize();
        self.token.zeroize();
        self.sender = None;
    }
    fn finish(&mut self, status: &'static str) {
        self.status = status;
        self.clear_access();
        self.receipt = None;
        self.payload = None;
        self.large = None;
        self.upload = None;
        self.download = None;
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }
    fn expire(&mut self) {
        if Instant::now() >= self.end {
            if self.payload.is_some() || self.status == "listening" {
                self.finish("expired");
            } else if self.receipt.is_some() {
                self.finish("unconfirmed");
            }
        }
    }
    fn authorize(&mut self, key: &str) -> Result<(), StatusCode> {
        let valid_code = self.status == "waiting" && key == self.code;
        if !valid_code && Some(key) != self.token.as_deref() {
            self.attempts -= 1;
            if self.attempts == 0 {
                self.finish("locked");
                return Err(StatusCode::GONE);
            }
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(())
    }
    fn claim(&mut self, key: &str) -> Result<Payload, StatusCode> {
        self.expire();
        if self.status != "waiting" || self.payload.is_none() {
            return Err(StatusCode::GONE);
        }
        self.authorize(key)?;
        let note = self.payload.take().unwrap();
        self.clear_access();
        self.status = "claimed";
        self.end = Instant::now() + TTL;
        Ok(note)
    }
}

#[derive(Serialize, ZeroizeOnDrop)]
struct Ticket {
    #[serde(skip)]
    public_key: String,
    url: String,
    code: String,
    qr: String,
}

#[cfg(feature = "smoke")]
fn address() -> Option<Ipv4Addr> {
    Some(Ipv4Addr::LOCALHOST)
}
#[cfg(not(feature = "smoke"))]
fn address() -> Option<Ipv4Addr> {
    // UDP connect selects a route without sending a packet.
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
        _ => None,
    }
}
fn encrypted_claim(
    shared: &Shared,
    packet: &[u8],
    names: bool,
) -> Result<Vec<u8>, (StatusCode, Vec<u8>)> {
    let mut transfer = shared.lock().unwrap();
    transfer.expire();
    let sender = transfer.sender.as_ref().ok_or((StatusCode::GONE, vec![]))?;
    let (channel, key) = sender
        .open_claim(packet)
        .ok_or((StatusCode::BAD_REQUEST, vec![]))?;
    let payload = transfer
        .claim(&key)
        .map_err(|status| (status, transfer.attempts.to_string().into_bytes()))?;
    let receipt = Zeroizing::new(rand::random::<[u8; channel::RECEIPT_LEN]>());
    transfer.receipt = Some(receipt.clone());
    if let Some(batch) = &transfer.large {
        let reply = channel::seal(&channel, &batch.manifest(names))
            .ok_or((StatusCode::INTERNAL_SERVER_ERROR, vec![]))?;
        transfer.download = Some(stream::Download {
            key: channel,
            offset: 0,
            started: Instant::now(),
        });
        return Ok(reply);
    }
    drop(transfer);
    channel::reply(&channel, payload, &receipt).ok_or((StatusCode::INTERNAL_SERVER_ERROR, vec![]))
}

async fn acknowledge(
    State(shared): State<Shared>,
    proof: Bytes,
) -> impl axum::response::IntoResponse {
    let mut transfer = shared.lock().unwrap();
    transfer.expire();
    let status = if transfer
        .receipt
        .as_ref()
        .is_some_and(|r| r.as_slice() == proof.as_ref())
    {
        transfer.finish("delivered");
        #[cfg(target_os = "macos")]
        if let Some(change) = transfer.clipboard_change.take() {
            drop(transfer);
            desktop::clear_if_unchanged(change);
        }
        StatusCode::NO_CONTENT
    } else {
        StatusCode::GONE
    };
    ([(header::CACHE_CONTROL, "no-store")], status)
}

// Only a current receiver page asks for names (`?n=1`). Older pages never send it
// and keep receiving the manifest they understand.
async fn receive(
    State(shared): State<Shared>,
    axum::extract::RawQuery(query): axum::extract::RawQuery,
    packet: Bytes,
) -> impl axum::response::IntoResponse {
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (
        headers,
        encrypted_claim(&shared, &packet, query.as_deref() == Some("n=1")),
    )
}

#[cfg(test)]
async fn start(
    current: &Current,
    note: String,
    ip: Ipv4Addr,
    recipient: bool,
) -> Result<Ticket, String> {
    start_note(current, note, ip, recipient, None).await
}

async fn start_note(
    current: &Current,
    note: String,
    ip: Ipv4Addr,
    recipient: bool,
    clipboard_change: Option<isize>,
) -> Result<Ticket, String> {
    if note.trim().is_empty() || note.len() > 65536 {
        return Err("Enter a note up to 64 KB.".into());
    }
    #[cfg(target_os = "macos")]
    let clipboard_change = clipboard_change.filter(|&id| desktop::matches(id, &note));
    start_with_batch(
        current,
        Some(Payload {
            mime: "text/plain; charset=utf-8",
            bytes: note.into_bytes(),
        }),
        ip,
        recipient,
        None,
        clipboard_change,
    )
    .await
}
fn qr_svg(link: &str) -> Result<String, String> {
    Ok(QrCode::new(link)
        .map_err(|e| e.to_string())?
        .render::<svg::Color>()
        .min_dimensions(400, 400)
        .build())
}
async fn start_payload(
    current: &Current,
    payload: Payload,
    ip: Ipv4Addr,
    recipient: bool,
) -> Result<Ticket, String> {
    start_session(current, Some(payload), ip, recipient).await
}

async fn start_session(
    current: &Current,
    payload: Option<Payload>,
    ip: Ipv4Addr,
    recipient: bool,
) -> Result<Ticket, String> {
    start_with_batch(current, payload, ip, recipient, None, None).await
}

async fn start_with_batch(
    current: &Current,
    payload: Option<Payload>,
    ip: Ipv4Addr,
    recipient: bool,
    large: Option<stream::Batch>,
    _clipboard_change: Option<isize>,
) -> Result<Ticket, String> {
    let incoming = payload.is_none();
    if incoming && recipient {
        return Err("Receive is Wi-Fi only.".into());
    }
    let endpoint = network::bind(ip, recipient).await?;
    let direct = endpoint.tls.is_some();
    let lan_viewer = !recipient && !direct && !ip.is_loopback();
    let url = &endpoint.origin;
    let path = if recipient {
        format!("/{:032x}", rand::random::<u128>())
    } else {
        // Knowing only the LAN IP and port must not let a bystander exhaust the OTP attempts.
        format!("/{:016x}", rand::random::<u64>())
    };
    let sender = channel::Sender::new();
    let public_key = sender.public();
    // The trusted viewer gets the LAN address and pinned key only via the QR
    // fragment. No executable receiver is ever served over LAN HTTP.
    let prefix = if incoming { "send." } else { "" };
    let url = if lan_viewer {
        format!(
            "https://1-dark.github.io/QuickDrop/receive/#{prefix}lan.{}{}.{}",
            url.trim_start_matches("http://"),
            path,
            public_key
        )
    } else {
        format!("{url}{path}")
    };
    let token = (!recipient).then(|| format!("{:032x}", rand::random::<u128>()));
    let link = Zeroizing::new(match &token {
        Some(value) if lan_viewer => format!("{url}.{value}"),
        Some(value) => format!("{url}#{prefix}v2.{public_key}.{value}"),
        None => url.clone(),
    });
    let code = if incoming {
        String::new()
    } else {
        format!("{:06}", rand::random_range(0..1_000_000))
    };
    let qr = qr_svg(&link)?;
    let (tx, rx) = oneshot::channel();
    let shared = Arc::new(Mutex::new(Transfer {
        #[cfg(target_os = "macos")]
        clipboard_change: _clipboard_change,
        sender: Some(sender),
        receipt: None,
        large,
        upload: None,
        download: None,
        payload,
        code: code.clone(),
        token,
        end: Instant::now() + TTL,
        attempts: 2,
        status: if incoming { "listening" } else { "waiting" },
        tunnel: None,
        stop: Some(tx),
    }));
    if let Some(old) = current.0.lock().unwrap().replace(shared.clone()) {
        old.lock().unwrap().finish("cancelled")
    }
    let mut app = if incoming {
        inbox::router(&path)
    } else {
        Router::new()
            .route(&format!("{path}/claim"), post(receive))
            .route(&format!("{path}/part"), post(stream::part))
            .route(&format!("{path}/receipt"), post(acknowledge))
            .route(
                &format!("{path}/ready"),
                get(|| async {
                    (
                        [(header::CACHE_CONTROL, "no-store")],
                        StatusCode::NO_CONTENT,
                    )
                }),
            )
            .layer(axum::extract::DefaultBodyLimit::max(128))
    }
    .with_state(shared.clone());
    // Direct HTTPS connections use the receiver built into this app. Never
    // serve executable code through the optional Cloudflare relay.
    if direct || (!recipient && ip.is_loopback()) || (cfg!(feature = "smoke") && !lan_viewer) {
        let page = include_str!("../../docs/receive/index.html").replace(
            "name=\"local-key\" content=\"\"",
            &format!("name=\"local-key\" data-protocol=\"2\" content=\"{public_key}\""),
        );
        let script = |body: &'static str| {
            (
                [
                    (header::CONTENT_TYPE, "text/javascript"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                body,
            )
        };
        let nacl = include_str!("../../docs/receive/nacl-fast.min.js");
        let receiver = include_str!("../../docs/receive/receiver.js");
        let index = get(move || async move { ([(header::CACHE_CONTROL, "no-store")], Html(page)) });
        app = app
            .route(&path, index)
            .route(
                "/nacl-fast.min.js",
                get(move || async move { script(nacl) }),
            )
            .route("/receiver.js", get(move || async move { script(receiver) }));
    } else {
        // Only the independent HTTPS viewer can read cross-origin replies.
        if lan_viewer {
            let actions: &[&str] = if incoming {
                &["upload"]
            } else {
                &["claim", "part", "receipt", "ready"]
            };
            for action in actions {
                app = app.route(
                    &format!("{path}/{action}"),
                    axum::routing::options(|| async {
                        (
                            [
                                ("access-control-allow-methods", "GET, POST"),
                                ("access-control-allow-private-network", "true"),
                            ],
                            StatusCode::NO_CONTENT,
                        )
                    }),
                );
            }
        }
        app = app.layer(axum::middleware::map_response(
            |mut response: axum::response::Response| async move {
                response.headers_mut().insert(
                    header::ACCESS_CONTROL_ALLOW_ORIGIN,
                    axum::http::HeaderValue::from_static("https://1-dark.github.io"),
                );
                response
            },
        ));
    }
    tokio::spawn(async move {
        let owner = shared.clone();
        let shutdown = async move {
            let mut rx = rx;
            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => shared.lock().unwrap().expire(),
                }
            }
            let mut t = shared.lock().unwrap();
            if !matches!(t.status, "delivered" | "locked") {
                t.tunnel.take();
            }
        };
        network::serve(endpoint, app, shutdown).await;
        // An upload closes the listener before review. Expire pending content
        // even when the webview is suspended and no longer polling status.
        if incoming && owner.lock().unwrap().status == "received" {
            let pending = Arc::downgrade(&owner);
            drop(owner);
            tokio::time::sleep(TTL).await;
            if let Some(transfer) = pending.upgrade() {
                transfer.lock().unwrap().expire();
            }
            return;
        }
        // Drain the response first, then allow the local proxy to flush it.
        if owner.lock().unwrap().tunnel.is_some() {
            tokio::time::sleep(Duration::from_secs(2)).await;
            owner.lock().unwrap().tunnel.take();
        }
    });
    Ok(Ticket {
        public_key,
        url,
        code,
        qr,
    })
}

// Encode the exact UTF-8 bytes, including line breaks. ECI 26 makes
// non-ASCII text unambiguous to scanners that support ECI.
#[tauri::command]
fn offline_qr(note: String) -> Result<String, String> {
    if note.trim().is_empty() {
        return Err("Enter some text first.".into());
    }
    if note.len() > 512 {
        return Err(format!("This text is {} bytes. Offline QR fits 512 bytes. Shorten the text or switch to Wi-Fi.", note.len()));
    }
    for version in 1..=18 {
        let mut bits = Bits::new(Version::Normal(version));
        if !note.is_ascii() {
            bits.push_eci_designator(26).map_err(|e| e.to_string())?;
        }
        if bits.push_byte_data(note.as_bytes()).is_err()
            || bits.push_terminator(EcLevel::M).is_err()
        {
            continue;
        }
        let qr = QrCode::with_bits(bits, EcLevel::M).map_err(|e| e.to_string())?;
        return Ok(qr.render::<svg::Color>().min_dimensions(580, 580).build());
    }
    Err("Text too large for offline QR.".into())
}

fn interface(recipient: bool) -> Result<Ipv4Addr, String> {
    if recipient {
        Ok(Ipv4Addr::LOCALHOST)
    } else {
        address().ok_or_else(|| "Connect to a private Wi-Fi network first.".into())
    }
}
async fn deliver(state: &Current, ticket: Ticket, recipient: bool) -> Result<Ticket, String> {
    if !recipient || ticket.url.starts_with("https://") || cfg!(feature = "smoke") {
        return Ok(ticket);
    }
    let owner = state
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or("Sharing cancelled.")?;
    {
        // A previous download may still be draining when a new share starts.
        let mut active = state.1.lock().unwrap();
        active.retain(|t| t.strong_count() > 0);
        active.push(Arc::downgrade(&owner));
    }
    let result = tunnel::publish(state, ticket).await;
    if result.is_err() {
        owner.lock().unwrap().finish("failed");
    }
    result
}
#[tauri::command]
async fn share(
    state: tauri::State<'_, Current>,
    note: String,
    recipient: bool,
    clipboard_change: Option<isize>,
) -> Result<Ticket, String> {
    let ticket = start_note(
        &state,
        note,
        interface(recipient)?,
        recipient,
        clipboard_change,
    )
    .await?;
    deliver(&state, ticket, recipient).await
}
fn route(headers: &header::HeaderMap) -> Result<bool, String> {
    match headers
        .get("x-quickdrop-recipient")
        .and_then(|v| v.to_str().ok())
    {
        Some("other") => Ok(true),
        Some("self") => Ok(false),
        _ => Err("Select a recipient before sharing.".into()),
    }
}

#[tauri::command]
async fn stage_files(
    state: tauri::State<'_, Current>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing file data.".into());
    };
    let recipient = route(request.headers())?;
    let mut slot = state.2.lock().unwrap();
    let mut stage = if bytes.get(4..8) == Some(&[0; 4]) {
        let stage = stream::Stage::new([0; 32], recipient);
        let started = stage.started;
        let pending = Arc::downgrade(&state.2);
        tokio::spawn(async move {
            tokio::time::sleep(TTL).await;
            if let Some(pending) = pending.upgrade() {
                let mut slot = pending.lock().unwrap();
                if slot.as_ref().is_some_and(|s| s.started == started) {
                    *slot = None;
                }
            }
        });
        stage
    } else {
        slot.take().ok_or("Transfer cancelled.")?
    };
    if stage.remote != recipient {
        return Err("Recipient changed.".into());
    }
    stage.push(bytes)?;
    *slot = Some(stage);
    Ok(())
}

#[tauri::command]
async fn share_files(
    state: tauri::State<'_, Current>,
    request: tauri::ipc::Request<'_>,
) -> Result<Ticket, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Choose files first.".into());
    };
    let recipient = route(request.headers())?;
    if bytes.is_empty() {
        let stage = state
            .2
            .lock()
            .unwrap()
            .take()
            .ok_or("Transfer cancelled.")?;
        if stage.remote != recipient {
            return Err("Recipient changed.".into());
        }
        let batch = stage.finish()?;
        let marker = Payload {
            mime: files::BATCH,
            bytes: Vec::new(),
        };
        let ticket = start_with_batch(
            &state,
            Some(marker),
            interface(recipient)?,
            recipient,
            Some(batch),
            None,
        )
        .await?;
        return deliver(&state, ticket, recipient).await;
    }
    let payload = files::prepare(bytes)?;
    let ticket = start_payload(&state, payload, interface(recipient)?, recipient).await?;
    deliver(&state, ticket, recipient).await
}
#[tauri::command]
fn cancel(state: tauri::State<Current>) {
    state.2.lock().unwrap().take();
    if let Some(t) = state.0.lock().unwrap().take() {
        t.lock().unwrap().finish("cancelled")
    }
}
#[tauri::command]
fn status(state: tauri::State<Current>) -> (&'static str, u64, u8, Option<[usize; 3]>) {
    let guard = state.0.lock().unwrap();
    if let Some(t) = guard.as_ref() {
        let mut t = t.lock().unwrap();
        t.expire();
        (
            t.status,
            t.end.saturating_duration_since(Instant::now()).as_secs(),
            t.attempts,
            t.upload
                .as_ref()
                .map(|s| [s.offset, s.total, s.started.elapsed().as_millis() as usize])
                .or_else(|| {
                    t.download.as_ref().zip(t.large.as_ref()).map(|(d, b)| {
                        [d.offset, b.size(), d.started.elapsed().as_millis() as usize]
                    })
                }),
        )
    } else {
        ("cancelled", 0, 0, None)
    }
}
#[cfg(target_os = "macos")]
mod desktop;
struct ShortcutActive(bool);
#[tauri::command]
fn shortcut_active(state: tauri::State<ShortcutActive>) -> bool {
    state.0
}
#[tauri::command]
fn clipboard_text() -> Result<(String, isize), String> {
    #[cfg(target_os = "macos")]
    {
        desktop::read()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Paste the text into your note to share it.".into())
    }
}
#[cfg(not(feature = "smoke"))]
mod updates;

fn builder() -> tauri::Builder<tauri::Wry> {
    let builder = tauri::Builder::default()
        .manage(Current::default())
        .manage(nearby::Nearby::default())
        .plugin(tauri_plugin_notification::init());
    #[cfg(target_os = "macos")]
    {
        desktop::configure(builder.manage(nearby::finder::Finder::default()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder.manage(ShortcutActive(false))
    }
}
#[cfg(feature = "smoke")]
mod smoke;
#[cfg(feature = "smoke")]
fn main() {
    smoke::run()
}
#[cfg(not(feature = "smoke"))]
fn main() {
    builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            share,
            share_files,
            stage_files,
            inbox::receive_phone,
            inbox::review_phone,
            inbox::save_phone,
            cancel,
            status,
            offline_qr,
            clipboard_text,
            shortcut_active,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_next,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_clear,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_nearby,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_read,
            nearby::nearby_open,
            nearby::nearby_close,
            nearby::nearby_status,
            nearby::nearby_visible,
            nearby::nearby_pick,
            nearby::nearby_send,
            nearby::nearby_decide,
            updates::check_update,
            updates::install_update
        ])
        .build(tauri::generate_context!())
        .expect("QuickDrop failed to launch")
        .run(|_app, _event| {
            if let tauri::RunEvent::Exit = _event {
                use tauri::Manager;
                _app.state::<nearby::Nearby>().close();
                let current = _app.state::<Current>();
                for transfer in current
                    .1
                    .lock()
                    .unwrap()
                    .drain(..)
                    .filter_map(|w| w.upgrade())
                {
                    transfer.lock().unwrap().tunnel.take();
                }
            }
            #[cfg(target_os = "macos")]
            match _event {
                tauri::RunEvent::Opened { urls } => nearby::finder::opened(_app, urls),
                tauri::RunEvent::Reopen { .. } => desktop::reveal(_app),
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    #[test]
    fn photo_formats() {
        let png = include_bytes!("../icons/icon.png");
        let p = Payload::photo(png).unwrap();
        assert_eq!(p.mime, "image/png");
        assert_eq!(p.bytes, png);
        assert!(Payload::photo(b"<svg/>").is_err());
        assert!(Payload::photo(&vec![0; 50_000_001]).is_err());
    }
    #[test]
    fn offline_limits() {
        assert!(offline_qr(" ".into()).is_err());
        assert!(offline_qr("a".repeat(512)).unwrap().contains("<svg"));
        assert!(offline_qr("🍃".repeat(128)).is_ok());
        assert!(offline_qr("🍃".repeat(129)).is_err());
    }
    fn request(ticket: &Ticket, key: Option<&str>) -> String {
        let (addr, path) = ticket
            .url
            .trim_start_matches("http://")
            .split_once('/')
            .map(|(host, path)| (host, format!("/{path}")))
            .unwrap_or((ticket.url.trim_start_matches("http://"), String::new()));
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let method = if key.is_some() {
            format!("POST {path}/claim")
        } else {
            format!("GET {}", if path.is_empty() { "/" } else { &path })
        };
        let claim = key.map(|key| channel::test_claim(&ticket.public_key, key));
        let body = claim
            .as_ref()
            .map_or(&[][..], |(_, packet)| packet.as_slice());
        write!(stream,"{method} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
        stream.write_all(body).unwrap();
        let mut data = Vec::new();
        stream.read_to_end(&mut data).unwrap();
        if let Some((phone, _)) = claim.filter(|_| data.starts_with(b"HTTP/1.1 200")) {
            let boundary = data.windows(4).position(|b| b == b"\r\n\r\n").unwrap() + 4;
            let headers = String::from_utf8_lossy(&data[..boundary]);
            assert!(headers.contains("application/octet-stream"));
            assert_eq!(
                headers.contains("access-control-allow-origin: https://1-dark.github.io"),
                path.len() == 33 && !cfg!(feature = "smoke")
            );
            let sealed = &data[boundary..];
            let plain = channel::test_open(&phone, sealed).unwrap();
            assert_eq!(plain[0], 0x11);
            assert!(!sealed.windows(plain.len() - 33).any(|w| w == &plain[33..]));
            return String::from_utf8(plain[33..].to_vec()).unwrap();
        }
        String::from_utf8(data).unwrap()
    }
    #[test]
    #[ignore = "Opens a LAN listener for a generated note; requires Chrome and playwright-core"]
    fn lan_browser() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let current = Current::default();
            let ticket = start(&current, "LAN test 🍃".into(), address().unwrap(), false)
                .await
                .unwrap();
            let transfer = current.0.lock().unwrap().clone().unwrap();
            let token = transfer.lock().unwrap().token.clone().unwrap();
            assert!(ticket
                .url
                .starts_with("https://1-dark.github.io/QuickDrop/receive/#lan."));
            let status = std::process::Command::new("node")
                .arg("smoke/lan.cjs")
                .env("SAMPLE_QR", format!("{}.{token}", ticket.url))
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(transfer.lock().unwrap().status, "delivered");
        });
    }
    #[test]
    fn transfers() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let current = Current::default();
            let note = "<script>hello</script> 🍃\n你好";
            let protected = || start(&current, note.into(), Ipv4Addr::LOCALHOST, true);
            let ticket = protected().await.unwrap();
            let shared = current.0.lock().unwrap().clone().unwrap();
            assert!(shared.lock().unwrap().token.is_none());
            assert_eq!(
                encrypted_claim(&shared, ticket.code.as_bytes(), false),
                Err((StatusCode::BAD_REQUEST, vec![]))
            );
            assert_eq!(shared.lock().unwrap().attempts, 2);
            let page = request(&ticket, None);
            assert!(page.contains("404 Not Found"));
            assert!(!page.contains(note) && !page.contains(&ticket.public_key));
            assert!(request(&ticket, Some("invalid")).ends_with("1"));
            assert!(request(&ticket, Some("invalid")).contains("410 Gone"));
            assert_eq!(
                shared.lock().unwrap().claim(&ticket.code),
                Err(StatusCode::GONE)
            );
            assert!(shared.lock().unwrap().payload.is_none());
            let ticket = protected().await.unwrap();
            assert!(request(&ticket, Some("invalid")).contains("403 Forbidden"));
            assert!(request(&ticket, Some(&ticket.code)).ends_with(note));
            let new = || start(&current, note.into(), Ipv4Addr::LOCALHOST, false);
            let active = || current.0.lock().unwrap().clone().unwrap();
            let ticket = new().await.unwrap();
            assert!(ticket.qr.contains("<svg"));
            assert_eq!(ticket.code.len(), 6);
            let page = request(&ticket, None);
            assert!(page.contains("Open transfer") && !page.contains(note));
            assert!(request(&ticket, Some("invalid")).contains("403 Forbidden"));
            let token = active().lock().unwrap().token.clone().unwrap();
            let data = request(&ticket, Some(&ticket.code));
            assert_eq!(data, note);
            let transfer = active();
            {
                let t = transfer.lock().unwrap();
                assert_eq!(t.status, "claimed");
                assert!(
                    t.code.is_empty()
                        && t.token.is_none()
                        && t.sender.is_none()
                        && t.payload.is_none()
                );
            }
            let _ = acknowledge(State(transfer.clone()), Bytes::from_static(b"bad")).await;
            assert_eq!(transfer.lock().unwrap().status, "claimed");
            let proof = Bytes::copy_from_slice(
                transfer
                    .lock()
                    .unwrap()
                    .receipt
                    .as_ref()
                    .unwrap()
                    .as_slice(),
            );
            let _ = acknowledge(State(transfer.clone()), proof).await;
            assert_eq!(transfer.lock().unwrap().status, "delivered");
            assert!(transfer.lock().unwrap().receipt.is_none());
            assert_eq!(
                active().lock().unwrap().claim(&token),
                Err(StatusCode::GONE)
            );
            let ticket = new().await.unwrap();
            let token = active().lock().unwrap().token.clone().unwrap();
            assert!(request(&ticket, Some(&token)).ends_with(note));
            {
                let t = active();
                let mut t = t.lock().unwrap();
                t.end = Instant::now();
                t.expire();
                assert_eq!(t.status, "unconfirmed");
                assert!(t.receipt.is_none());
            }
            assert_eq!(
                active().lock().unwrap().claim(&ticket.code),
                Err(StatusCode::GONE)
            );
            let ticket = new().await.unwrap();
            active().lock().unwrap().end = Instant::now();
            assert!(request(&ticket, Some(&ticket.code)).contains("410 Gone"));
            let ticket = new().await.unwrap();
            let transfer = active();
            let token = transfer.lock().unwrap().token.clone().unwrap();
            let wrong = if ticket.code == "000000" {
                "111111"
            } else {
                "000000"
            };
            let first = request(&ticket, Some(wrong));
            assert!(first.contains("403 Forbidden") && first.ends_with('1'));
            assert!(request(&ticket, Some(wrong)).contains("410 Gone"));
            {
                let mut locked = transfer.lock().unwrap();
                assert_eq!(locked.status, "locked");
                assert!(locked.payload.is_none());
                assert!(locked.sender.is_none());
                assert_eq!(locked.claim(&ticket.code), Err(StatusCode::GONE));
                assert_eq!(locked.claim(&token), Err(StatusCode::GONE));
            }
            let ticket = new().await.unwrap();
            let old = active();
            new().await.unwrap();
            assert_eq!(
                old.lock().unwrap().claim(&ticket.code),
                Err(StatusCode::GONE)
            );
        });
    }
}
