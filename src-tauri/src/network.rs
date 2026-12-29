//! Without configured TLS, LAN clients can only use the encrypted data API.
//! Browser code and the sender key must be supplied independently of that API.
use super::address;
use axum::{http::StatusCode, response::IntoResponse, Router};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{
    collections::HashMap,
    future::Future,
    net::{IpAddr, Ipv4Addr},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
    task::JoinSet,
    time::timeout,
};
use tokio_rustls::{
    rustls::{
        self,
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer, ServerName},
    },
    TlsAcceptor,
};
use tower::ServiceExt;

#[derive(Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Settings {
    wifi_host: Option<String>,
    internet_host: Option<String>,
    internet_port: Option<u16>,
}

pub struct Endpoint {
    pub listener: TcpListener,
    pub tls: Option<TlsAcceptor>,
    pub origin: String,
}

// AWS-LC does not support our Windows GNU cross-build. Explicitly select
// ring (conventional TLS, no hybrid post-quantum groups) on both targets.
#[allow(deprecated)]
pub(crate) fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn identity(dir: &Path, name: &str, host: &str) -> Result<TlsAcceptor, String> {
    let server_name = ServerName::try_from(host)
        .map_err(|_| "Use a DNS name or IP, not a URL, in network.json.")?;
    let cert = dir.join(format!("{name}-chain.pem"));
    let key = dir.join(format!("{name}-key.pem"));
    let chain = CertificateDer::pem_file_iter(&cert)
        .map_err(|_| format!("HTTPS requires a trusted certificate at {}. See README → Local HTTPS setup, or use Offline QR.", cert.display()))?
        .collect::<Result<Vec<_>, _>>().map_err(|_| "Invalid HTTPS certificate chain.")?;
    let leaf = rustls::server::ParsedCertificate::try_from(
        chain.first().ok_or("Empty HTTPS certificate chain.")?,
    )
    .map_err(|_| "Invalid HTTPS certificate.")?;
    rustls::client::verify_server_name(&leaf, &server_name)
        .map_err(|_| "The HTTPS certificate does not match the sharing address.")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = key
            .metadata()
            .map_err(|_| "Missing HTTPS private key.")?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err("Your HTTPS private key must be owner-only (chmod 600).".into());
        }
    }
    let key =
        PrivateKeyDer::from_pem_file(key).map_err(|_| "Missing or invalid HTTPS private key.")?;
    let config = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|_| "Cannot configure TLS.")?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|_| "HTTPS key and certificate do not match.")?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

fn use_viewer(dir: &Path, settings: &Settings, ip: Ipv4Addr) -> bool {
    ip.is_private()
        && settings.wifi_host.is_none()
        && ["wifi-chain.pem", "wifi-key.pem"].iter().all(|name| {
            std::fs::symlink_metadata(dir.join(name))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
}

#[test]
fn viewer_only_for_unconfigured_private_networks() {
    let dir = tempfile::tempdir().unwrap();
    let ip = Ipv4Addr::new(192, 168, 1, 20);
    let mut settings = Settings::default();
    assert!(use_viewer(dir.path(), &settings, ip));
    assert!(!use_viewer(dir.path(), &settings, Ipv4Addr::LOCALHOST));
    settings.wifi_host = Some("drop.example".into());
    assert!(!use_viewer(dir.path(), &settings, ip));
    std::fs::write(dir.path().join("wifi-key.pem"), b"invalid").unwrap();
    assert!(!use_viewer(dir.path(), &Settings::default(), ip));
}

pub async fn bind(ip: Ipv4Addr, internet: bool) -> Result<Endpoint, String> {
    let dir = dirs::config_dir()
        .ok_or("No application configuration directory.")?
        .join("app.quickdrop.notepad");
    let test = ip.is_loopback() && cfg!(any(test, feature = "smoke"));
    let settings = if test {
        Settings::default()
    } else {
        match std::fs::read(dir.join("network.json")) {
            Ok(data) => {
                serde_json::from_slice(&data).map_err(|_| "Invalid QuickDrop network.json.")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(_) => return Err("Cannot read network.json.".into()),
        }
    };
    let (bind_ip, port, host, tls) = if test || (internet && settings.internet_host.is_none()) {
        if !ip.is_loopback() || settings.internet_port.is_some() {
            return Err(
                "Invalid tunnel configuration. Set internetHost for direct sharing.".into(),
            );
        }
        (ip, 0, ip.to_string(), None)
    } else if let Some(host) = settings.internet_host.clone().filter(|_| internet) {
        let port = settings.internet_port.unwrap_or(8443);
        if port == 0 {
            return Err("Set a fixed internetPort for direct sharing.".into());
        }
        let tls = identity(&dir, "internet", &host)?;
        (
            address().ok_or("Connect to a private network first.")?,
            port,
            host,
            Some(tls),
        )
    } else if !internet && use_viewer(&dir, &settings, ip) {
        (ip, 0, ip.to_string(), None)
    } else {
        let host = settings.wifi_host.unwrap_or_else(|| ip.to_string());
        let tls = identity(&dir, "wifi", &host)?;
        (ip, 0, host, Some(tls))
    };
    let listener = TcpListener::bind((bind_ip, port))
        .await
        .map_err(|_| "Could not open the sharing port.")?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let scheme = if tls.is_some() { "https" } else { "http" };
    Ok(Endpoint {
        listener,
        tls,
        origin: format!("{scheme}://{host}:{port}"),
    })
}

// Bound handshake, header and body work even for callers without a valid code.
// One request per connection; don't trust client-supplied forwarding headers.
struct Budget {
    since: Instant,
    total: u8,
    peers: HashMap<IpAddr, u8>,
}
impl Budget {
    fn admit(&mut self, ip: IpAddr, now: Instant) -> bool {
        if now.duration_since(self.since) >= Duration::from_secs(1) {
            self.since = now;
            self.total = 0;
            self.peers.clear();
        }
        if self.total >= 32 {
            return false;
        }
        let used = self.peers.entry(ip).or_default();
        if *used >= 12 {
            return false;
        }
        *used += 1;
        self.total += 1;
        true
    }
}

async fn connection(io: impl AsyncRead + AsyncWrite + Unpin + Send + 'static, app: Router) {
    let service = hyper::service::service_fn(move |request| {
        let app = app.clone();
        async move {
            // Only the bounded, single-slot upload handler reads large bodies.
            let seconds = if request.uri().path().ends_with("/upload") {
                80
            } else {
                10
            };
            match timeout(Duration::from_secs(seconds), app.oneshot(request)).await {
                Ok(res) => res,
                Err(_) => Ok(StatusCode::REQUEST_TIMEOUT.into_response()),
            }
        }
    });
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(5))
        .keep_alive(false)
        .max_buf_size(16384);
    let _ = timeout(
        Duration::from_secs(100),
        builder.serve_connection(TokioIo::new(io), service),
    )
    .await;
}

pub async fn serve(endpoint: Endpoint, app: Router, shutdown: impl Future<Output = ()>) {
    let mut active = JoinSet::new();
    let mut budget = Budget {
        since: Instant::now(),
        total: 0,
        peers: HashMap::new(),
    };
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            biased;
            _ = &mut shutdown => break,
            Some(_) = active.join_next(), if !active.is_empty() => (),
            result = endpoint.listener.accept() => {
                let Ok((socket, peer)) = result else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                if active.len() >= 16 || !budget.admit(peer.ip(), Instant::now()) { continue; }
                let tls = endpoint.tls.clone();
                let router = app.clone();
                active.spawn(async move {
                    if let Some(tls) = tls {
                        if let Ok(Ok(stream)) = timeout(Duration::from_secs(5), tls.accept(socket)).await {
                            connection(stream, router).await;
                        }
                    } else { connection(socket, router).await; }
                });
            }
        }
    }
    drop(endpoint.listener);
    // Flush the final acknowledgement without keeping slow connections alive.
    let _ = timeout(Duration::from_secs(3), async {
        while active.join_next().await.is_some() {}
    })
    .await;
}

#[test]
fn https_checks_identity_and_never_serves_plain_http() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempfile::tempdir().unwrap();
    let host = "127.0.0.1";
    assert!(identity(dir.path(), "wifi", host).is_err());
    let cert = rcgen::generate_simple_self_signed(vec![host.to_owned()]).unwrap();
    std::fs::write(dir.path().join("wifi-chain.pem"), cert.cert.pem()).unwrap();
    std::fs::write(
        dir.path().join("wifi-key.pem"),
        cert.signing_key.serialize_pem(),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            dir.path().join("wifi-key.pem"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
    }
    assert!(identity(dir.path(), "wifi", "other.example").is_err());
    let tls = identity(dir.path(), "wifi", host).unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let endpoint = Endpoint {
            listener,
            tls: Some(tls),
            origin: format!("https://{addr}"),
        };
        let router =
            Router::new().route("/", axum::routing::get(|| async { "encrypted receiver" }));
        let server = tokio::spawn(serve(endpoint, router, std::future::pending()));
        let mut roots = rustls::RootCertStore::empty();
        roots.add(cert.cert.der().clone()).unwrap();
        let client = rustls::ClientConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let socket = tokio::net::TcpStream::connect(addr).await.unwrap();
        let mut stream = tokio_rustls::TlsConnector::from(Arc::new(client))
            .connect(ServerName::try_from(host).unwrap(), socket)
            .await
            .unwrap();
        let req = b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
        stream.write_all(req).await.unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).await.unwrap();
        assert!(bytes.ends_with(b"encrypted receiver"));
        let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
        socket.write_all(req).await.unwrap();
        let mut bytes = Vec::new();
        let _ = socket.read_to_end(&mut bytes).await;
        assert!(!bytes.starts_with(b"HTTP"));
        server.abort();
    });
}

#[test]
fn budget_limits_each_peer_and_total_work() {
    let now = Instant::now();
    let mut budget = Budget {
        since: now,
        total: 0,
        peers: HashMap::new(),
    };
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    for _ in 0..12 {
        assert!(budget.admit(ip, now));
    }
    assert!(!budget.admit(ip, now));
    for i in 1..=20 {
        assert!(budget.admit(Ipv4Addr::new(192, 0, 2, i).into(), now));
    }
    assert!(!budget.admit(Ipv4Addr::new(192, 0, 2, 21).into(), now));
    assert!(budget.admit(ip, now + Duration::from_secs(1)));
}
