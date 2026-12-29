//! QuickDrop Nearby v1: TLS 1.3, a bounded offer, mutual confirmation, then
//! a single payload and receipt. Discovery is untrusted; the users authenticate
//! this particular connection by comparing the TLS exporter on both screens.
use super::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpSocket, TcpStream},
    time::timeout,
};
use tokio_rustls::{
    rustls::{
        self,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    },
    TlsAcceptor, TlsConnector, TlsStream,
};

pub(super) type Stream = TlsStream<TcpStream>;
const HOST: &str = "nearby.quickdrop.local";
const HANDSHAKE: Duration = Duration::from_secs(8);
const INVALID: &str = "Invalid Nearby request.";
const TLS: &str = "Could not establish a secure connection. Reopen Nearby on both laptops.";
const DECLINED: &str = "The other laptop declined or disconnected.";
const EXPIRED: &str = "Request expired. Try sending again.";
const ALLOW: u8 = 1;
const RECEIPT: u8 = 2;

pub(super) fn identity() -> Result<(TlsAcceptor, Vec<u8>)> {
    let key = rcgen::generate_simple_self_signed(vec![HOST.into()]).map_err(|_| TLS)?;
    let cert = key.cert.der().clone();
    let server = rustls::ServerConfig::builder_with_provider(crate::network::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| TLS)?
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.clone()],
            PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into(),
        )
        .map_err(|_| TLS)?;
    Ok((TlsAcceptor::from(Arc::new(server)), cert.to_vec()))
}

async fn connect(local: Ipv4Addr, peer: &Peer) -> Result<Stream> {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(peer.cert.clone()))
        .map_err(|_| TLS)?;
    let config = rustls::ClientConfig::builder_with_provider(crate::network::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| TLS)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let socket = TcpSocket::new_v4().map_err(|_| LOST)?;
    socket.bind((local, 0).into()).map_err(|_| LOST)?;
    let socket = socket.connect(peer.addr.into()).await.map_err(|_| LOST)?;
    let stream = TlsConnector::from(Arc::new(config))
        .connect(HOST.try_into().unwrap(), socket)
        .await
        .map_err(|_| TLS)?;
    if stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|v| v.first())
        .map(|c| c.as_ref())
        != Some(peer.cert.as_slice())
    {
        return Err(TLS);
    }
    Ok(stream.into())
}

fn code(stream: &Stream) -> Result<String> {
    let label = b"EXPORTER-QuickDrop-Nearby-v1";
    let bytes = match stream {
        Stream::Client(s) => s.get_ref().1.export_keying_material([0u8; 8], label, None),
        Stream::Server(s) => s.get_ref().1.export_keying_material([0u8; 8], label, None),
    }
    .map_err(|_| TLS)?;
    Ok(format!("{:08}", u64::from_be_bytes(bytes) % 100_000_000))
}

#[derive(Serialize, serde::Deserialize)]
struct Offer {
    sender: String,
    info: Summary,
}

pub(super) async fn incoming(
    acceptor: &TlsAcceptor,
    tcp: TcpStream,
) -> Result<(Stream, String, Summary)> {
    timeout(HANDSHAKE, async {
        let mut stream = acceptor.accept(tcp).await.map_err(|_| TLS)?;
        let len = stream.read_u16().await.map_err(|_| LOST)? as usize;
        if !(1..=512).contains(&len) {
            return Err(INVALID);
        }
        let mut bytes = vec![0; len];
        stream.read_exact(&mut bytes).await.map_err(|_| LOST)?;
        let offer: Offer = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        if !valid_label(&offer.sender) {
            return Err(INVALID);
        }
        Ok((stream.into(), offer.sender, offer.info.validate()?))
    })
    .await
    .map_err(|_| TLS)?
}

async fn peer_approval(stream: &mut Stream) -> Result<()> {
    match stream.read_u8().await {
        Ok(ALLOW) => Ok(()),
        _ => Err(DECLINED),
    }
}

async fn pair(stream: &mut Stream, job: &mut Job) -> Result<()> {
    let pin = code(stream)?;
    job.pair(pin);
    timeout(REQUEST, async {
        let local = job.approval();
        tokio::pin!(local);
        let peer_confirmed = tokio::select! {
            result = peer_approval(stream) => {
                result?;
                // The peer may still cancel after confirming. Until we send
                // our approval, EOF means cancellation and any data is early.
                tokio::select! {
                    biased;
                    byte = stream.read_u8() => return Err(if byte.is_err() { DECLINED } else { INVALID }),
                    result = &mut local => result?,
                }
                true
            }
            result = &mut local => {
                result?;
                false
            }
        };
        stream.write_u8(ALLOW).await.map_err(|_| LOST)?;
        stream.flush().await.map_err(|_| LOST)?;
        if !peer_confirmed {
            peer_approval(stream).await?;
        }
        Ok::<(), &'static str>(())
    })
    .await
    .map_err(|_| EXPIRED)??;
    job.start();
    Ok(())
}

pub(super) async fn send(
    local: Ipv4Addr,
    peer: Peer,
    name: String,
    payload: Payload,
    job: &mut Job,
) -> Result<Delivery> {
    let mut stream = timeout(HANDSHAKE, async {
        let mut s = connect(local, &peer).await?;
        let header = serde_json::to_vec(&Offer {
            sender: name,
            info: payload.summary()?,
        })
        .map_err(|_| INVALID)?;
        s.write_u16(header.len() as u16).await.map_err(|_| LOST)?;
        s.write_all(&header).await.map_err(|_| LOST)?;
        s.flush().await.map_err(|_| LOST)?;
        Ok::<_, &'static str>(s)
    })
    .await
    .map_err(|_| TLS)??;
    pair(&mut stream, job).await?;
    files::send(&mut stream, payload, job).await?;
    if stream.read_u8().await.ok() != Some(RECEIPT) {
        return Err("Delivery not confirmed. Check the other laptop before sending again.");
    }
    Ok(Delivery::Sent)
}

pub(super) async fn receive(
    mut stream: Stream,
    info: Summary,
    job: &mut Job,
    downloads: &std::path::Path,
) -> Result<Delivery> {
    pair(&mut stream, job).await?;
    let delivery = files::receive(&mut stream, info, job, downloads).await?;
    // A lost receipt must not silently discard files already saved locally.
    let _ = timeout(Duration::from_secs(3), async {
        stream.write_u8(RECEIPT).await?;
        stream.flush().await
    })
    .await;
    Ok(delivery)
}
