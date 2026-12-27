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

fn launch(origin: &str) -> Result<(Tunnel, mpsc::Receiver<String>), String> {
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
                        let _ = tx.send(link);
                        ready = true;
                    }
                }
            }
        }
    });
    Ok((Tunnel(child), rx))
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
    let (helper, rx) = launch(origin)?;
    {
        let mut s = state.lock().unwrap();
        if s.sender.as_ref().map(channel::Sender::public).as_ref() != Some(&ticket.public_key)
            || s.token.is_some()
        {
            return Err("Sharing cancelled.".into());
        }
        s.tunnel = Some(helper);
    }
    let until = Instant::now() + Duration::from_secs(35);
    loop {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let mut s = state.lock().unwrap();
        if s.payload.is_none() {
            return Err("Sharing cancelled.".into());
        }
        match rx.try_recv() {
            Ok(host) => {
                // A separate HTTPS origin supplies the trusted receiver code.
                // Neither the hosting service nor the relay receives the OTP in clear.
                let url = format!(
                    "https://1-dark.github.io/QuickDrop/receive/#v1.{host}.{path}.{}",
                    ticket.public_key
                );
                ticket.qr = super::qr_svg(&url)?;
                ticket.url = url;
                return Ok(ticket);
            }
            Err(mpsc::TryRecvError::Empty) if Instant::now() < until => continue,
            _ => {
                s.finish("failed");
                return Err(
                    "Couldn’t connect to Cloudflare. Check your internet connection and try again."
                        .into(),
                );
            }
        }
    }
}

#[test]
#[ignore = "Creates a public test link for a generated sample only"]
fn live_sample() {
    use std::process::Command;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let sample = "QuickDrop test";
        let local = start(&current, sample.into(), Ipv4Addr::LOCALHOST, true)
            .await
            .unwrap();
        let ticket = publish(&current, local).await.unwrap();
        let state = current.0.lock().unwrap().clone().unwrap();
        let fragment = ticket.url.split_once("#v1.").unwrap().1;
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
        assert_eq!(
            channel::test_open(&phone, &response[..response.len() - 3]).unwrap(),
            b"\x01QuickDrop test"
        );
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(state.lock().unwrap().tunnel.is_none());
    });
}
