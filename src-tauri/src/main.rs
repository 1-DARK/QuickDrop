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
use tokio::{net::TcpListener, sync::oneshot};

mod channel;
mod photo;
mod tunnel;
const TTL: Duration = Duration::from_secs(300);
type Shared = Arc<Mutex<Transfer>>;
#[derive(Default)]
struct Current(
    Mutex<Option<Shared>>,
    Mutex<Vec<std::sync::Weak<Mutex<Transfer>>>>,
);

#[derive(Debug, PartialEq)]
struct Payload {
    mime: &'static str,
    bytes: Vec<u8>,
}
struct Transfer {
    sender: Option<channel::Sender>,
    payload: Option<Payload>,
    code: String,
    token: Option<String>,
    end: Instant,
    attempts: u8,
    status: &'static str,
    tunnel: Option<tunnel::Tunnel>,
    stop: Option<oneshot::Sender<()>>,
}
impl Transfer {
    fn finish(&mut self, status: &'static str) {
        self.status = status;
        self.sender = None;
        self.payload = None;
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }
    fn expire(&mut self) {
        if self.payload.is_some() && Instant::now() >= self.end {
            self.finish("expired")
        }
    }
    fn claim(&mut self, key: &str) -> Result<Payload, StatusCode> {
        self.expire();
        if self.payload.is_none() {
            return Err(StatusCode::GONE);
        }
        if key != self.code && Some(key) != self.token.as_deref() {
            self.attempts -= 1;
            if self.attempts == 0 {
                self.finish("locked");
                return Err(StatusCode::GONE);
            }
            return Err(StatusCode::FORBIDDEN);
        }
        let note = self.payload.take().unwrap();
        self.finish("opened");
        Ok(note)
    }
}

#[derive(Serialize)]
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
fn encrypted_claim(shared: &Shared, packet: &[u8]) -> Result<Vec<u8>, (StatusCode, Vec<u8>)> {
    let mut transfer = shared.lock().unwrap();
    transfer.expire();
    let sender = transfer.sender.as_ref().ok_or((StatusCode::GONE, vec![]))?;
    let (channel, key) = sender
        .open_claim(packet)
        .ok_or((StatusCode::BAD_REQUEST, vec![]))?;
    let payload = transfer
        .claim(&key)
        .map_err(|status| (status, transfer.attempts.to_string().into_bytes()))?;
    drop(transfer);
    channel::reply(&channel, payload).ok_or((StatusCode::INTERNAL_SERVER_ERROR, vec![]))
}

async fn receive(State(shared): State<Shared>, packet: Bytes) -> impl axum::response::IntoResponse {
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            "https://1-dark.github.io",
        ),
    ];
    (headers, encrypted_claim(&shared, &packet))
}

async fn start(
    current: &Current,
    note: String,
    ip: Ipv4Addr,
    recipient: bool,
) -> Result<Ticket, String> {
    if note.trim().is_empty() || note.len() > 65536 {
        return Err("Enter a note up to 64 KB.".into());
    }
    start_payload(
        current,
        Payload {
            mime: "text/plain; charset=utf-8",
            bytes: note.into_bytes(),
        },
        ip,
        recipient,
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
    let listener = TcpListener::bind((ip, 0))
        .await
        .map_err(|_| "Couldn’t open a local port. Check your network settings.")?;
    let url = format!(
        "http://{}",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let path = if recipient {
        format!("/{:032x}", rand::random::<u128>())
    } else {
        String::new()
    };
    let url = format!("{url}{path}");
    let sender = channel::Sender::new();
    let public_key = sender.public();
    let token = (!recipient).then(|| format!("{:032x}", rand::random::<u128>()));
    let link = match &token {
        Some(value) => format!("{url}/#v1.{public_key}.{value}"),
        None => format!("{url}/"),
    };
    let code = format!("{:06}", rand::random_range(0..1_000_000));
    let qr = qr_svg(&link)?;
    let (tx, rx) = oneshot::channel();
    let shared = Arc::new(Mutex::new(Transfer {
        sender: Some(sender),
        payload: Some(payload),
        code: code.clone(),
        token,
        end: Instant::now() + TTL,
        attempts: 2,
        status: "waiting",
        tunnel: None,
        stop: Some(tx),
    }));
    if let Some(old) = current.0.lock().unwrap().replace(shared.clone()) {
        old.lock().unwrap().finish("cancelled")
    }
    let mut app = Router::new()
        .route(&format!("{path}/claim"), post(receive))
        .layer(axum::extract::DefaultBodyLimit::max(128))
        .with_state(shared.clone());
    // The relay must never supply the internet receiver's JavaScript. Local
    // transfers serve the same assets directly so they work without internet.
    if !recipient || cfg!(feature = "smoke") {
        let page = include_str!("../../docs/receive/index.html").replace(
            "name=\"local-key\" content=\"\"",
            &format!("name=\"local-key\" content=\"{public_key}\""),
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
            .route(if recipient { &path } else { "/" }, index)
            .route(
                "/nacl-fast.min.js",
                get(move || async move { script(nacl) }),
            )
            .route("/receiver.js", get(move || async move { script(receiver) }));
    }
    tokio::spawn(async move {
        let owner = shared.clone();
        let shutdown = async move {
            let _ = tokio::time::timeout(TTL, rx).await;
            shared.lock().unwrap().expire();
            let mut t = shared.lock().unwrap();
            if !matches!(t.status, "opened" | "locked") {
                t.tunnel.take();
            }
        };
        let server = async {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(shutdown)
                .await;
        };
        let _ = tokio::time::timeout(TTL + Duration::from_secs(90), server).await;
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
    if !recipient || cfg!(feature = "smoke") {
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
) -> Result<Ticket, String> {
    let ticket = start(&state, note, interface(recipient)?, recipient).await?;
    deliver(&state, ticket, recipient).await
}
#[tauri::command]
async fn share_photo(
    state: tauri::State<'_, Current>,
    request: tauri::ipc::Request<'_>,
) -> Result<Ticket, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Choose a photo first.".into());
    };
    let recipient = match request
        .headers()
        .get("x-quickdrop-recipient")
        .and_then(|h| h.to_str().ok())
    {
        Some("other") => true,
        Some("self") => false,
        _ => return Err("Select a recipient before sharing.".into()),
    };
    let photo = Payload::photo(bytes)?;
    let ticket = start_payload(&state, photo, interface(recipient)?, recipient).await?;
    deliver(&state, ticket, recipient).await
}
#[tauri::command]
fn cancel(state: tauri::State<Current>) {
    if let Some(t) = state.0.lock().unwrap().take() {
        t.lock().unwrap().finish("cancelled")
    }
}
#[tauri::command]
fn status(state: tauri::State<Current>) -> (&'static str, u64, u8) {
    let guard = state.0.lock().unwrap();
    if let Some(t) = guard.as_ref() {
        let mut t = t.lock().unwrap();
        t.expire();
        (
            t.status,
            t.end.saturating_duration_since(Instant::now()).as_secs(),
            t.attempts,
        )
    } else {
        ("cancelled", 0, 0)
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
fn clipboard_text() -> Result<String, String> {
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
    let builder = tauri::Builder::default().manage(Current::default());
    #[cfg(target_os = "macos")]
    {
        desktop::configure(builder)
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
            share_photo,
            cancel,
            status,
            offline_qr,
            clipboard_text,
            shortcut_active,
            updates::check_update,
            updates::install_update
        ])
        .build(tauri::generate_context!())
        .expect("QuickDrop failed to launch")
        .run(|_app, _event| {
            if let tauri::RunEvent::Exit = _event {
                use tauri::Manager;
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
            if let tauri::RunEvent::Reopen { .. } = _event {
                desktop::reveal(_app)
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
        assert!(Payload::photo(&vec![0; 10 * 1024 * 1024 + 1]).is_err());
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
            assert!(headers.contains("access-control-allow-origin: https://1-dark.github.io"));
            let sealed = &data[boundary..];
            let plain = channel::test_open(&phone, sealed).unwrap();
            assert_eq!(plain[0], 1);
            assert!(!sealed.windows(plain.len() - 1).any(|w| w == &plain[1..]));
            return String::from_utf8(plain[1..].to_vec()).unwrap();
        }
        String::from_utf8(data).unwrap()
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
                encrypted_claim(&shared, ticket.code.as_bytes()),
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
            assert_eq!(
                active().lock().unwrap().claim(&token),
                Err(StatusCode::GONE)
            );
            let ticket = new().await.unwrap();
            let token = active().lock().unwrap().token.clone().unwrap();
            assert!(request(&ticket, Some(&token)).ends_with(note));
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
