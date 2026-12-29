use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::mpsc,
};

pub struct Tunnel(Child);
impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn executable() -> Result<std::path::PathBuf, String> {
    let name = if cfg!(windows) {
        "cloudflared.exe"
    } else {
        "cloudflared"
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bundled = exe.with_file_name(name);
    if bundled.is_file() {
        return Ok(bundled);
    }
    #[cfg(any(test, debug_assertions))]
    {
        let dev = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tunnel")
            .join(name);
        if dev.is_file() {
            return Ok(dev);
        }
    }
    Err("Internet helper missing. Reinstall the complete QuickDrop package.".into())
}

enum HelperEvent {
    Registered(String),
    RateLimited,
}

// Do not log cloudflared output: it can include temporary hostnames and URLs.
fn rate_limited(line: &str) -> bool {
    let text = line.to_ascii_lowercase();
    [
        "quick tunnel provisioning failed with status 429",
        "too many requests",
        "status_code=429",
        "status code 429",
        "status code: 429",
        "status=429",
        "http 429",
        "error code: 1015",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

fn launch(origin: &str) -> Result<(Tunnel, mpsc::Receiver<HelperEvent>), String> {
    let mut cmd = Command::new(executable()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    // Do not use credentials or named tunnel options from the parent environment.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("TUNNEL_") {
            cmd.env_remove(key);
        }
    }
    let mut child = cmd
        .args([
            "tunnel",
            "--no-autoupdate",
            "--protocol",
            "http2",
            "--url",
            origin,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start the internet helper.")?;
    let log = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut url = None;
        let mut ready = false;
        for line in BufReader::new(log).lines().map_while(Result::ok) {
            if !ready {
                if rate_limited(&line) {
                    let _ = tx.send(HelperEvent::RateLimited);
                    break;
                }
                for word in line.split_whitespace() {
                    if let Some(host) = word
                        .strip_prefix("https://")
                        .and_then(|v| v.strip_suffix(".trycloudflare.com"))
                    {
                        if (1..=63).contains(&host.len())
                            && host.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                        {
                            url = Some(host.to_ascii_lowercase())
                        }
                    }
                }
                if line.contains("Registered tunnel connection") {
                    if let Some(link) = url.take() {
                        let _ = tx.send(HelperEvent::Registered(link));
                        ready = true;
                    }
                }
            }
        }
    });
    Ok((Tunnel(child), rx))
}

const CANCELLED: &str = "Sharing cancelled.";
const UNREACHABLE: &str = "Could not reach either temporary internet address. Check your connection and DNS, then try again or use Wi-Fi.";
const DNS_FAILED: &str =
    "The temporary address still can’t be resolved. Check your internet connection or use Wi-Fi.";
const RESOLVING: &str = "waiting_for_dns";
const LIMITED: &str = "Cloudflare is limiting new internet links. Wait a few minutes before trying again, or use Wi-Fi.";
static RATE_LIMITED_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn throttle() -> SetupError {
    *RATE_LIMITED_AT.lock().unwrap() = Some(Instant::now());
    SetupError::RateLimited
}

// Share a single cache-cycle allowance across both addresses. Don't start a
// second tunnel while the first may simply have a cached negative DNS answer.
const DNS_GRACE: Duration = Duration::from_secs(75);

#[derive(Debug, PartialEq)]
enum SetupError {
    Retry(&'static str),
    Stop(String),
    RateLimited,
}

type SetupResult = Result<String, SetupError>;

async fn wait_for_setup<F>(
    state: &Shared,
    setup: F,
    budget: Duration,
    grace: &mut Duration,
) -> SetupResult
where
    F: std::future::Future<Output = SetupResult>,
{
    tokio::pin!(setup);
    if let Ok(result) = tokio::time::timeout(budget, &mut setup).await {
        return result;
    }
    if state.lock().unwrap().status != RESOLVING || grace.is_zero() {
        return Err(SetupError::Retry(UNREACHABLE));
    }
    // Resume the same future. Restarting it would discard the very hostname
    // whose DNS entry we are waiting for and restart the cache race.
    tokio::time::timeout(std::mem::take(grace), setup)
        .await
        .unwrap_or(Err(SetupError::Retry(DNS_FAILED)))
}

// Only unpublished tunnels may be replaced. Reuse the same waiting transfer,
// never a submitted claim, so retries cannot reset OTP attempts or expiry.
async fn connect_with_retry<F, Fut>(state: &Shared, mut connect: F) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = SetupResult>,
{
    let mut last_error = UNREACHABLE;
    let mut grace = DNS_GRACE;
    for (phase, seconds) in [("connecting", 22), ("retrying", 23)] {
        {
            let mut t = state.lock().unwrap();
            t.expire();
            if t.payload.is_none() || !matches!(t.status, "waiting" | "connecting" | RESOLVING) {
                return Err(CANCELLED.into());
            }
            t.status = phase;
        }
        let result =
            wait_for_setup(state, connect(), Duration::from_secs(seconds), &mut grace).await;
        let mut t = state.lock().unwrap();
        t.expire();
        if !matches!(t.status, "connecting" | "retrying" | RESOLVING) || t.payload.is_none() {
            return Err(CANCELLED.into());
        }
        let error = match result {
            Ok(host) => {
                t.status = "waiting";
                return Ok(host);
            }
            Err(error) => error,
        };
        // Stop and reap the old helper before starting another one. Never hold
        // the transfer lock while waiting for the child process to exit.
        let failed = t.tunnel.take();
        drop(t);
        drop(failed);
        match error {
            SetupError::RateLimited => return Err(LIMITED.into()),
            SetupError::Stop(message) => return Err(message),
            SetupError::Retry(message) => last_error = message,
        }
    }
    Err(last_error.into())
}

async fn ready_host(
    state: &Shared,
    client: &reqwest::Client,
    origin: &str,
    path: &str,
) -> SetupResult {
    let (helper, rx) = launch(origin).map_err(SetupError::Stop)?;
    {
        let mut t = state.lock().unwrap();
        if t.payload.is_none() {
            return Err(SetupError::Stop(CANCELLED.into()));
        }
        t.tunnel = Some(helper);
    }
    let host = loop {
        if state.lock().unwrap().payload.is_none() {
            return Err(SetupError::Stop(CANCELLED.into()));
        }
        match rx.try_recv() {
            Ok(HelperEvent::Registered(host)) => break host,
            Ok(HelperEvent::RateLimited) => return Err(throttle()),
            Err(mpsc::TryRecvError::Empty) => tokio::time::sleep(Duration::from_millis(250)).await,
            Err(_) => {
                return Err(SetupError::Retry(
                    "The internet helper stopped. Check your connection and try again.",
                ))
            }
        }
    };
    // Cloudflare can register the tunnel before publishing the DNS record.
    // Avoid immediately seeding a negative DNS cache. Only retry GET /ready.
    let domain = format!("{host}.trycloudflare.com");
    let probe = format!("https://{domain}/{path}/ready");
    let phase = state.lock().unwrap().status;
    let mut delay = if phase == "retrying" { 6 } else { 2 };
    loop {
        tokio::time::sleep(Duration::from_secs(delay)).await;
        if state.lock().unwrap().payload.is_none() {
            return Err(SetupError::Stop(CANCELLED.into()));
        }
        if matches!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
            return Err(SetupError::Retry(
                "The internet helper stopped before the link was ready.",
            ));
        }
        let check = client.get(&probe).send().await;
        if check
            .as_ref()
            .is_ok_and(|r| r.status() == StatusCode::NO_CONTENT)
        {
            return Ok(host);
        }
        if check
            .as_ref()
            .is_ok_and(|r| r.status() == StatusCode::TOO_MANY_REQUESTS)
        {
            return Err(throttle());
        }
        {
            // A TLS error, HTTP error or slow response alone must not trigger
            // the DNS grace period. Use the operating system's resolver only.
            let unresolved = check
                .as_ref()
                .is_err_and(|e| e.is_connect() || e.is_timeout())
                && matches!(
                    tokio::time::timeout(
                        Duration::from_secs(2),
                        tokio::net::lookup_host((domain.as_str(), 443))
                    )
                    .await,
                    Ok(Err(_))
                );
            let mut t = state.lock().unwrap();
            if t.payload.is_none() {
                return Err(SetupError::Stop(CANCELLED.into()));
            }
            t.status = if unresolved { RESOLVING } else { phase };
        }
        delay = (delay + 1).min(4);
    }
}

pub async fn publish(current: &Current, mut ticket: Ticket) -> Result<Ticket, String> {
    let state = current
        .0
        .lock()
        .unwrap()
        .clone()
        .ok_or("Sharing cancelled.")?;
    let (origin, path) = ticket
        .url
        .rsplit_once('/')
        .ok_or("Invalid local address.")?;
    if !origin.starts_with("http://127.0.0.1:") {
        return Err("Invalid internet share.".into());
    }
    {
        let s = state.lock().unwrap();
        if s.sender.as_ref().map(channel::Sender::public).as_ref() != Some(&ticket.public_key)
            || s.token.is_some()
        {
            return Err(CANCELLED.into());
        }
    }
    if RATE_LIMITED_AT
        .lock()
        .unwrap()
        .is_some_and(|time| time.elapsed() < Duration::from_secs(60))
    {
        return Err(LIMITED.into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Could not check tunnel readiness.")?;
    let host = connect_with_retry(&state, || ready_host(&state, &client, origin, path)).await?;
    let url = format!(
        "https://1-dark.github.io/QuickDrop/receive/#v2.{host}.{path}.{}",
        ticket.public_key
    );
    ticket.qr = super::qr_svg(&url)?;
    ticket.url = url;
    Ok(ticket)
}

#[cfg(test)]
mod tests;

#[test]
#[ignore = "Creates a public test link for a generated sample only"]
fn live_sample() {
    use std::process::Command;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let started = Instant::now();
        let sample = "QuickDrop test";
        let local = start(&current, sample.into(), Ipv4Addr::LOCALHOST, true)
            .await
            .unwrap();
        let ticket = publish(&current, local).await.unwrap();
        println!("Link ready in {:.2?}", started.elapsed());
        let sent = Instant::now();
        let state = current.0.lock().unwrap().clone().unwrap();
        let fragment = ticket.url.split_once("#v2.").unwrap().1;
        let fields: Vec<_> = fragment.split('.').collect();
        assert_eq!(fields[2], ticket.public_key);
        let endpoint = format!(
            "https://{}.trycloudflare.com/{}/claim",
            fields[0], fields[1]
        );
        let claim = |key: &str| {
            use std::io::Write;
            let (phone, packet) = channel::test_claim(&ticket.public_key, key);
            let mut child = Command::new("curl")
                .args([
                    "-s",
                    "--max-time",
                    "8",
                    "-w",
                    "%{http_code}",
                    "--data-binary",
                    "@-",
                    &endpoint,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(&packet).unwrap();
            (phone, child.wait_with_output().unwrap().stdout)
        };
        let (phone, response) = claim(&ticket.code);
        assert!(response.ends_with(b"200"));
        let opened = channel::test_open(&phone, &response[..response.len() - 3]).unwrap();
        assert_eq!(&opened[33..], sample.as_bytes());
        assert_eq!(state.lock().unwrap().status, "claimed");
        let res = reqwest::Client::new()
            .post(endpoint.replace("/claim", "/receipt"))
            .body(opened[1..33].to_vec())
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
        assert_eq!(state.lock().unwrap().status, "delivered");
        println!("Note delivered and confirmed in {:.2?}", sent.elapsed());
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(state.lock().unwrap().tunnel.is_none());
    });
}
