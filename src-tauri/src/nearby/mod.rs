//! LAN-only, opt-in desktop transfers. The webview can select a discovered ID
//! and request a native picker, but cannot specify network or filesystem paths.
mod discovery;
mod files;
#[cfg(target_os = "macos")]
pub use files::finder;
mod protocol;
#[cfg(test)]
mod tests;
use discovery::{Discovery, Peer};
use files::{Payload, Summary};
use serde::Serialize;
use std::{
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};

type Result<T> = std::result::Result<T, &'static str>;
const REQUEST: Duration = Duration::from_secs(60);
const CLOSED: &str = "Nearby is off. Open it again to reconnect.";
const BUSY: &str = "Finish the current request first.";
const LOST: &str = "Connection interrupted. Check both laptops and try again.";
const CANCELLED: &str = "Transfer cancelled.";
const EXPIRED: &str = "This request is no longer active.";
fn random_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}
fn valid_label(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && !name.trim().is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" -_".contains(&c))
}

enum Delivery {
    Sent,
    Saved(String),
    Note(String),
}
#[derive(Clone, Serialize)]
struct Progress {
    id: String,
    phase: &'static str,
    incoming: bool,
    peer: String,
    info: Summary,
    code: String,
    done: u64,
    seconds: u64,
    speed: u64,
    message: String,
    note: Option<String>,
}
struct Active {
    view: Progress,
    approve: Option<oneshot::Sender<()>>,
    cancel: Option<oneshot::Sender<()>>,
    since: Instant,
    last: Instant,
}
type Slot = Arc<Mutex<Option<Active>>>;
struct Job {
    slot: Slot,
    approve: oneshot::Receiver<()>,
}
impl Job {
    fn begin(
        slot: &Slot,
        peer: String,
        info: Summary,
        incoming: bool,
    ) -> Result<(Self, oneshot::Receiver<()>)> {
        let mut active = slot.lock().unwrap();
        if active.is_some() {
            return Err(BUSY);
        }
        let (accept, approve) = oneshot::channel();
        let (stop, cancel) = oneshot::channel();
        let view = Progress {
            id: random_id(),
            phase: "connecting",
            incoming,
            peer,
            info,
            code: String::new(),
            done: 0,
            seconds: 60,
            speed: 0,
            message: String::new(),
            note: None,
        };
        *active = Some(Active {
            view,
            approve: Some(accept),
            cancel: Some(stop),
            since: Instant::now(),
            last: Instant::now(),
        });
        Ok((
            Self {
                slot: slot.clone(),
                approve,
            },
            cancel,
        ))
    }
    fn change(&self, f: impl FnOnce(&mut Active)) {
        if let Some(active) = self.slot.lock().unwrap().as_mut() {
            f(active);
        }
    }
    fn pair(&self, pin: String) {
        self.change(|a| {
            a.view.code = pin;
            a.view.phase = "pairing";
            a.since = Instant::now();
        });
    }
    async fn approval(&mut self) -> Result<()> {
        (&mut self.approve).await.map_err(|_| CANCELLED)?;
        self.change(|a| a.view.phase = "waiting");
        Ok(())
    }
    fn start(&self) {
        self.change(|a| {
            a.view.phase = "moving";
            a.since = Instant::now();
            a.last = a.since;
        });
    }
    fn advance(&self, n: usize) {
        self.change(|a| {
            a.view.done += n as u64;
            a.last = Instant::now();
        });
    }
    fn finish(&self, result: Result<Delivery>) {
        self.change(|a| {
            a.approve = None;
            a.cancel = None;
            a.view.phase = "complete";
            a.view.message = match result {
                Ok(Delivery::Sent) => "Delivery confirmed.".into(),
                Ok(Delivery::Saved(path)) => format!("Saved to {path}"),
                Ok(Delivery::Note(note)) => {
                    a.view.note = Some(note);
                    "Note received.".into()
                }
                Err(e) => {
                    a.view.phase = "failed";
                    e.into()
                }
            };
        });
    }
}

async fn supervise(
    slot: Slot,
    cancel: oneshot::Receiver<()>,
    transfer: impl std::future::Future<Output = Result<Delivery>>,
) -> Result<Delivery> {
    let stalled = async {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if slot.lock().unwrap().as_ref().is_some_and(|a| {
                a.view.phase == "moving" && a.last.elapsed() >= Duration::from_secs(30)
            }) {
                break;
            }
        }
    };
    tokio::select! {biased;
        _ = cancel => Err(CANCELLED),
        _ = stalled => Err(LOST),
        result = transfer => result,
    }
}

fn notify(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if !window.is_focused().unwrap_or(true) {
            let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
            let _ = app
                .notification()
                .builder()
                .title("Incoming Nearby transfer")
                .body("Open QuickDrop and compare the pairing code before accepting.")
                .show();
        }
    }
}

async fn listen(
    listener: TcpListener,
    acceptor: tokio_rustls::TlsAcceptor,
    net: if_addrs::Ifv4Addr,
    slot: Slot,
    app: AppHandle,
) {
    while let Ok((tcp, addr)) = listener.accept().await {
        let std::net::IpAddr::V4(ip) = addr.ip() else {
            continue;
        };
        if !discovery::allowed(&net, ip) || slot.lock().unwrap().is_some() {
            continue;
        }
        let Ok((stream, name, info)) = protocol::incoming(&acceptor, tcp).await else {
            continue;
        };
        let Ok((mut job, cancel)) = Job::begin(&slot, name, info, true) else {
            continue;
        };
        notify(&app);
        let Some(folder) = dirs::download_dir() else {
            job.finish(Err("No Downloads folder available."));
            continue;
        };
        let result = supervise(
            slot.clone(),
            cancel,
            protocol::receive(stream, info, &mut job, &folder),
        )
        .await;
        job.finish(result);
    }
}

struct Session {
    discovery: Discovery,
    listener: Option<JoinHandle<()>>,
    outgoing: Option<JoinHandle<()>>,
    slot: Slot,
    selection: Option<Payload>,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(task) = self.listener.take() {
            task.abort();
        }
        if let Some(task) = self.outgoing.take() {
            task.abort();
        }
    }
}
#[derive(Default)]
pub struct Nearby(Mutex<Option<Session>>);
impl Nearby {
    pub fn close(&self) {
        self.0.lock().unwrap().take();
    }
}
#[derive(Serialize)]
pub struct Snapshot {
    name: String,
    visible: bool,
    devices: Vec<Peer>,
    transfer: Option<Progress>,
    selection: Option<Summary>,
}
impl Session {
    fn snapshot(&mut self) -> Snapshot {
        self.discovery.refresh();
        let transfer = self.slot.lock().unwrap().as_ref().map(|a| {
            let mut view = a.view.clone();
            view.seconds = REQUEST
                .as_secs()
                .saturating_sub(a.since.elapsed().as_secs());
            if view.phase == "moving" {
                view.speed = (view.done as f64 / a.since.elapsed().as_secs_f64().max(0.1)) as u64;
            }
            view
        });
        Snapshot {
            name: self.discovery.name.clone(),
            visible: self.listener.is_some(),
            devices: self.discovery.devices(),
            transfer,
            selection: self.selection.as_ref().and_then(|p| p.summary().ok()),
        }
    }
}

#[tauri::command]
pub async fn nearby_open(state: State<'_, Nearby>) -> Result<Snapshot> {
    let mut guard = state.0.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Session {
            discovery: Discovery::open()?,
            listener: None,
            outgoing: None,
            slot: Slot::default(),
            selection: None,
        });
    }
    Ok(guard.as_mut().unwrap().snapshot())
}
#[tauri::command]
pub fn nearby_close(state: State<'_, Nearby>) {
    state.close();
}
#[tauri::command]
pub fn nearby_status(state: State<'_, Nearby>) -> Result<Snapshot> {
    let mut guard = state.0.lock().unwrap();
    Ok(guard.as_mut().ok_or(CLOSED)?.snapshot())
}
#[tauri::command]
pub async fn nearby_visible(app: AppHandle, state: State<'_, Nearby>, visible: bool) -> Result<()> {
    let mut guard = state.0.lock().unwrap();
    let s = guard.as_mut().ok_or(CLOSED)?;
    if s.slot.lock().unwrap().is_some() {
        return Err(BUSY);
    }
    if visible && s.listener.is_none() {
        let net = s.discovery.net.clone();
        let listener = std::net::TcpListener::bind((net.ip, 0)).map_err(|_| LOST)?;
        listener.set_nonblocking(true).map_err(|_| LOST)?;
        let listener = TcpListener::from_std(listener).map_err(|_| LOST)?;
        let (acceptor, cert) = protocol::identity()?;
        s.discovery
            .advertise(listener.local_addr().map_err(|_| LOST)?.port(), &cert)?;
        s.listener = Some(tokio::spawn(listen(
            listener,
            acceptor,
            net,
            s.slot.clone(),
            app,
        )));
    } else if !visible {
        if let Some(task) = s.listener.take() {
            task.abort();
        }
        // A handshake already in progress may race abort. Never reuse its
        // approval slot after the receiver has switched visibility off.
        s.slot = Slot::default();
        s.discovery.hide();
    }
    Ok(())
}
#[tauri::command]
pub async fn nearby_pick(state: State<'_, Nearby>, folder: bool) -> Result<bool> {
    let slot = state.0.lock().unwrap().as_ref().ok_or(CLOSED)?.slot.clone();
    let dialog = rfd::AsyncFileDialog::new();
    let chosen = if folder {
        dialog.pick_folder().await.map(|p| vec![p])
    } else {
        dialog.pick_files().await
    };
    let Some(chosen) = chosen else {
        return Ok(false);
    };
    let paths: Vec<_> = chosen.into_iter().map(|f| f.path().to_owned()).collect();
    let payload = tokio::task::spawn_blocking(move || files::collect(&paths))
        .await
        .map_err(|_| LOST)??;
    let mut guard = state.0.lock().unwrap();
    let s = guard
        .as_mut()
        .filter(|s| Arc::ptr_eq(&s.slot, &slot))
        .ok_or(CLOSED)?;
    s.selection = Some(payload);
    Ok(true)
}
#[tauri::command]
pub async fn nearby_send(
    state: State<'_, Nearby>,
    device: String,
    note: Option<String>,
) -> Result<()> {
    let mut guard = state.0.lock().unwrap();
    let s = guard.as_mut().ok_or(CLOSED)?;
    s.discovery.refresh();
    let peer = s
        .discovery
        .devices()
        .into_iter()
        .find(|p| p.id == device)
        .ok_or("That laptop is no longer available.")?;
    let note = note.map(Payload::Note);
    if matches!(&note, Some(Payload::Note(text)) if text.trim().is_empty()) {
        return Err("Write a note first.");
    }
    let info = note
        .as_ref()
        .or(s.selection.as_ref())
        .ok_or("Select files first.")?
        .summary()?;
    let (mut job, cancel) = Job::begin(&s.slot, peer.name.clone(), info, false)?;
    let payload = note.unwrap_or_else(|| s.selection.take().unwrap());
    let local = s.discovery.net.ip;
    let name = s.discovery.name.clone();
    s.outgoing = Some(tokio::spawn(async move {
        let result = supervise(
            job.slot.clone(),
            cancel,
            protocol::send(local, peer, name, payload, &mut job),
        )
        .await;
        job.finish(result);
    }));
    Ok(())
}
#[tauri::command]
pub fn nearby_decide(state: State<'_, Nearby>, id: String, action: String) -> Result<()> {
    let guard = state.0.lock().unwrap();
    decide(&guard.as_ref().ok_or(CLOSED)?.slot, &id, &action)
}
fn decide(slot: &Slot, id: &str, action: &str) -> Result<()> {
    let mut current = slot.lock().unwrap();
    let a = current
        .as_mut()
        .filter(|a| a.view.id == id)
        .ok_or(EXPIRED)?;
    match action {
        "confirm" if a.view.phase == "pairing" && a.since.elapsed() < REQUEST => a
            .approve
            .take()
            .ok_or(EXPIRED)?
            .send(())
            .map_err(|_| EXPIRED)?,
        "cancel" => a
            .cancel
            .take()
            .ok_or(EXPIRED)?
            .send(())
            .map_err(|_| EXPIRED)?,
        "dismiss" if matches!(a.view.phase, "complete" | "failed") => *current = None,
        _ => return Err(EXPIRED),
    }
    Ok(())
}
