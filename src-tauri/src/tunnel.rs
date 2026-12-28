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
    let until = Instant::now() + Duration::from_secs(45);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Could not check tunnel readiness.")?;
    let mut hostname = None;
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if state.lock().unwrap().payload.is_none() {
            return Err("Sharing cancelled.".into());
        }
        if Instant::now() >= until {
            return Err("The tunnel did not become ready. Try again or use Wi-Fi.".into());
        }
        if hostname.is_none() {
            match rx.try_recv() {
                Ok(host) => hostname = Some(host),
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => return Err("The tunnel helper stopped. Check your connection.".into()),
            }
        }
        let host = hostname.as_deref().unwrap();
        // Registration can precede DNS propagation. Only retry a harmless probe,
        // never the OTP or a one-shot download.
        let probe = format!("https://{host}.trycloudflare.com/{path}/ready");
        if !client
            .get(probe)
            .send()
            .await
            .is_ok_and(|res| res.status() == StatusCode::NO_CONTENT)
        {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        if state.lock().unwrap().payload.is_none() {
            return Err("Sharing cancelled.".into());
        }
        let url = format!(
            "https://1-dark.github.io/QuickDrop/receive/#v2.{host}.{path}.{}",
            ticket.public_key
        );
        ticket.qr = super::qr_svg(&url)?;
        ticket.url = url;
        return Ok(ticket);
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
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(state.lock().unwrap().tunnel.is_none());
    });
}
