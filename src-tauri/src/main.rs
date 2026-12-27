#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use axum::{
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

const TTL: Duration = Duration::from_secs(300);
type Shared = Arc<Mutex<Transfer>>;
#[derive(Default)]
struct Current(Mutex<Option<Shared>>);

#[derive(Debug, PartialEq)]
struct Payload {
    mime: &'static str,
    bytes: Vec<u8>,
}
impl Payload {
    fn photo(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 10 * 1024 * 1024 {
            return Err("Choose a photo up to 10 MiB.".into());
        }
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "image/jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return Err("Choose a JPEG, PNG or WebP photo.".into());
        };
        Ok(Self {
            mime,
            bytes: bytes.to_vec(),
        })
    }
}
struct Transfer {
    payload: Option<Payload>,
    code: String,
    token: String,
    end: Instant,
    attempts: u8,
    status: &'static str,
    stop: Option<oneshot::Sender<()>>,
}
impl Transfer {
    fn finish(&mut self, status: &'static str) {
        self.status = status;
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
        if key != self.code && key != self.token {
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
async fn receive(
    State(shared): State<Shared>,
    key: String,
) -> Result<([(header::HeaderName, &'static str); 3], Vec<u8>), StatusCode> {
    let payload = shared.lock().unwrap().claim(&key)?;
    Ok((
        [
            (header::CONTENT_TYPE, payload.mime),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        payload.bytes,
    ))
}

async fn start(current: &Current, note: String, ip: Ipv4Addr) -> Result<Ticket, String> {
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
    )
    .await
}
async fn start_payload(
    current: &Current,
    payload: Payload,
    ip: Ipv4Addr,
) -> Result<Ticket, String> {
    let listener = TcpListener::bind((ip, 0))
        .await
        .map_err(|_| "Couldn’t open a local port. Check your network settings.")?;
    let url = format!(
        "http://{}",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let token = format!("{:032x}", rand::random::<u128>());
    let code = format!("{:06}", rand::random_range(0..1_000_000));
    let qr = QrCode::new(format!("{url}/#{token}"))
        .map_err(|e| e.to_string())?
        .render::<svg::Color>()
        .min_dimensions(400, 400)
        .build();
    let (tx, rx) = oneshot::channel();
    let shared = Arc::new(Mutex::new(Transfer {
        payload: Some(payload),
        code: code.clone(),
        token,
        end: Instant::now() + TTL,
        attempts: 5,
        status: "waiting",
        stop: Some(tx),
    }));
    if let Some(old) = current.0.lock().unwrap().replace(shared.clone()) {
        old.lock().unwrap().finish("cancelled")
    }
    let app = Router::new()
        .route(
            "/",
            get(|| async {
                (
                    [(header::CACHE_CONTROL, "no-store")],
                    Html(include_str!("../phone.html")),
                )
            }),
        )
        .route("/claim", post(receive))
        .layer(axum::extract::DefaultBodyLimit::max(64))
        .with_state(shared.clone());
    tokio::spawn(async move {
        let shutdown = async move {
            let _ = tokio::time::timeout(TTL, rx).await;
            shared.lock().unwrap().expire();
        };
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(shutdown)
            .await;
    });
    Ok(Ticket { url, code, qr })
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

#[tauri::command]
async fn share(state: tauri::State<'_, Current>, note: String) -> Result<Ticket, String> {
    start(
        &state,
        note,
        address()
            .ok_or("Connect to a private Wi-Fi network and check your VPN, then try again.")?,
    )
    .await
}
#[tauri::command]
async fn share_photo(
    state: tauri::State<'_, Current>,
    request: tauri::ipc::Request<'_>,
) -> Result<Ticket, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Choose a photo first.".into());
    };
    let photo = Payload::photo(bytes)?;
    start_payload(
        &state,
        photo,
        address().ok_or("Connect to a private Wi-Fi network first.")?,
    )
    .await
}
#[tauri::command]
fn cancel(state: tauri::State<Current>) {
    if let Some(t) = state.0.lock().unwrap().take() {
        t.lock().unwrap().finish("cancelled")
    }
}
#[tauri::command]
fn status(state: tauri::State<Current>) -> (&'static str, u64) {
    let guard = state.0.lock().unwrap();
    if let Some(t) = guard.as_ref() {
        let mut t = t.lock().unwrap();
        t.expire();
        (
            t.status,
            t.end.saturating_duration_since(Instant::now()).as_secs(),
        )
    } else {
        ("cancelled", 0)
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
        .invoke_handler(tauri::generate_handler![
            share,
            share_photo,
            cancel,
            status,
            offline_qr,
            clipboard_text,
            shortcut_active
        ])
        .build(tauri::generate_context!())
        .expect("QuickDrop failed to launch")
        .run(|_app, _event| {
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
        let mut stream = TcpStream::connect(ticket.url.trim_start_matches("http://")).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let method = if key.is_some() {
            "POST /claim"
        } else {
            "GET /"
        };
        let body = key.unwrap_or("");
        write!(stream,"{method} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        let mut data = String::new();
        stream.read_to_string(&mut data).unwrap();
        data
    }
    #[test]
    fn transfers() {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let current = Current::default();
            let note = "<script>hello</script> 🍃\n你好";
            let new = || start(&current, note.into(), Ipv4Addr::LOCALHOST);
            let active = || current.0.lock().unwrap().clone().unwrap();
            let ticket = new().await.unwrap();
            assert!(ticket.qr.contains("<svg"));
            assert_eq!(ticket.code.len(), 6);
            let page = request(&ticket, None);
            assert!(page.contains("Open transfer") && !page.contains(note));
            assert!(request(&ticket, Some("invalid")).contains("403 Forbidden"));
            let token = active().lock().unwrap().token.clone();
            let data = request(&ticket, Some(&ticket.code));
            assert!(data.ends_with(note) && data.contains("text/plain"));
            assert_eq!(
                active().lock().unwrap().claim(&token),
                Err(StatusCode::GONE)
            );
            let ticket = new().await.unwrap();
            let token = active().lock().unwrap().token.clone();
            assert!(request(&ticket, Some(&token)).ends_with(note));
            assert_eq!(
                active().lock().unwrap().claim(&ticket.code),
                Err(StatusCode::GONE)
            );
            let ticket = new().await.unwrap();
            active().lock().unwrap().end = Instant::now();
            assert!(request(&ticket, Some(&ticket.code)).contains("410 Gone"));
            let ticket = new().await.unwrap();
            for _ in 0..4 {
                assert!(request(&ticket, Some("x")).contains("403 Forbidden"))
            }
            assert!(request(&ticket, Some("x")).contains("410 Gone"));
            assert_eq!(active().lock().unwrap().status, "locked");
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
