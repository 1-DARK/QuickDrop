//! One-shot phone uploads. No read, list or filesystem operations are exposed
//! on the network. Only the local desktop may inspect or save a pending item.
use super::*;
use axum::{body::to_bytes, extract::Request, response::IntoResponse, Extension};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tokio::sync::Semaphore;

const MAX_PACKET: usize = files::MAX + files::LIMIT * 5 + 34 + 32 + 24 + 16;
const TEXT: &str = "text/plain; charset=utf-8";

#[cfg(test)]
mod tests;

pub(super) fn router(path: &str) -> Router<Shared> {
    Router::new()
        .route(&format!("{path}/upload"), post(upload))
        .layer(Extension(Arc::new(Semaphore::new(1))))
}

async fn upload(
    State(shared): State<Shared>,
    Extension(slots): Extension<Arc<Semaphore>>,
    request: Request,
) -> impl IntoResponse {
    let Ok(_permit) = slots.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let Ok(packet) = to_bytes(request.into_body(), MAX_PACKET).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    match accept(&shared, &packet) {
        Ok(proof) => (
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::CONTENT_TYPE, "application/octet-stream"),
            ],
            proof,
        )
            .into_response(),
        Err(status) => status.into_response(),
    }
}

fn accept(shared: &Shared, packet: &[u8]) -> Result<Vec<u8>, StatusCode> {
    let mut transfer = shared.lock().unwrap();
    transfer.expire();
    if transfer.status != "listening" {
        return Err(StatusCode::GONE);
    }
    let (clear, proof) = transfer
        .sender
        .as_ref()
        .ok_or(StatusCode::GONE)?
        .open_upload(packet)
        .ok_or(StatusCode::BAD_REQUEST)?;
    // 0x21 || 32 ASCII hex characters from the QR || kind || contents.
    let token = std::str::from_utf8(&clear[1..33]).map_err(|_| StatusCode::BAD_REQUEST)?;
    transfer.authorize(token)?;
    let data = &clear[34..];
    let mut large = None;
    let peer: [u8; 32] = packet[..32].try_into().unwrap();
    if transfer
        .upload
        .as_ref()
        .is_some_and(|stage| stage.peer != peer || clear[33] != 3)
    {
        return Err(StatusCode::CONFLICT);
    }
    let payload = match clear[33] {
        1 if data.len() <= 65536
            && std::str::from_utf8(data)
                .is_ok_and(|s| !s.trim().is_empty() && s.encode_utf16().count() <= 16000) =>
        {
            Payload {
                mime: TEXT,
                bytes: data.to_vec(),
            }
        }
        2 => files::prepare(data).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
        3 => {
            let mut stage = transfer
                .upload
                .take()
                .unwrap_or_else(|| stream::Stage::new(peer, false));
            match stage.push(data) {
                Ok(false) => {
                    transfer.upload = Some(stage);
                    return Ok(proof);
                }
                Ok(true) => {
                    large = Some(
                        stage
                            .finish()
                            .map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?,
                    )
                }
                Err(_) => return Err(StatusCode::UNPROCESSABLE_ENTITY),
            }
            Payload {
                mime: files::BATCH,
                bytes: Vec::new(),
            }
        }
        _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    transfer.expire();
    if transfer.status != "listening" {
        return Err(StatusCode::GONE);
    }
    // Close the listener and forget the key *before* making the result available.
    transfer.finish("received");
    transfer.payload = Some(payload);
    transfer.large = large;
    transfer.end = Instant::now() + TTL;
    Ok(proof)
}

#[tauri::command]
pub(super) async fn receive_phone(state: tauri::State<'_, Current>) -> Result<Ticket, String> {
    start_session(&state, None, interface(false)?, false).await
}

// File types and lengths were validated by files::prepare or stream::Stage. The
// extension always comes from the validated type. A phone-provided name is used
// only when the phone opted in, and only after files::clean_name.
fn entries(payload: &Payload) -> Result<Vec<(&'static str, &[u8])>, &'static str> {
    let data = payload.bytes.as_slice();
    let ext = match payload.mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        files::BATCH => {
            let mut rest = data;
            let mut result = Vec::new();
            while !rest.is_empty() {
                let (head, tail) = rest
                    .split_first_chunk::<5>()
                    .ok_or("Invalid file header.")?;
                let ext = files::EXTENSIONS
                    .get(head[0].checked_sub(2).ok_or("Invalid type.")? as usize)
                    .ok_or("Invalid type.")?;
                let len = u32::from_be_bytes(head[1..].try_into().unwrap()) as usize;
                let (bytes, next) = tail.split_at_checked(len).ok_or("Invalid file size.")?;
                result.push((*ext, bytes));
                rest = next;
            }
            return Ok(result);
        }
        _ => return Err("No files to save."),
    };
    Ok(vec![(ext, data)])
}

#[derive(Serialize, ZeroizeOnDrop)]
pub(super) struct Review {
    note: Option<String>,
    #[zeroize(skip)]
    files: Vec<(String, usize)>,
}
fn pending(transfer: &mut Transfer) -> Result<&Payload, &'static str> {
    transfer.expire();
    if transfer.status != "received" {
        return Err("No pending transfer.");
    }
    transfer.payload.as_ref().ok_or("Transfer expired.")
}

#[tauri::command]
pub(super) fn review_phone(state: tauri::State<Current>) -> Result<Review, &'static str> {
    let current = state.0.lock().unwrap();
    let mut transfer = current
        .as_ref()
        .ok_or("Sharing cancelled.")?
        .lock()
        .unwrap();
    pending(&mut transfer)?;
    if let Some(batch) = &transfer.large {
        return Ok(Review {
            note: None,
            files: batch
                .names()
                .into_iter()
                .zip(batch.files.iter().map(|f| f.len))
                .collect(),
        });
    }
    let payload = transfer.payload.as_ref().unwrap();
    if payload.mime == TEXT {
        return Ok(Review {
            note: Some(String::from_utf8(payload.bytes.clone()).map_err(|_| "Invalid text.")?),
            files: vec![],
        });
    }
    let items = entries(payload)?;
    Ok(Review {
        note: None,
        files: generic_names(&items)
            .into_iter()
            .zip(items.iter().map(|(_, data)| data.len()))
            .collect(),
    })
}

fn generic_names(files: &[(&'static str, &[u8])]) -> Vec<String> {
    files::unique_names(files.iter().map(|(ext, _)| (None, *ext)))
}

fn save_to(root: &Path, payload: &Payload) -> Result<PathBuf, &'static str> {
    let files = entries(payload)?;
    save_files(root, generic_names(&files), |i, file| {
        file.write_all(files[i].1)
    })
}

fn save_files(
    root: &Path,
    names: Vec<String>,
    mut copy: impl FnMut(usize, &mut fs::File) -> std::io::Result<()>,
) -> Result<PathBuf, &'static str> {
    let folder = root.join(format!("QuickDrop-{:016x}", rand::random::<u64>()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&folder)
        .map_err(|_| "Cannot create a folder in Downloads.")?;
    let mut created = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let path = folder.join(name);
        let result = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| {
                created.push(path);
                copy(i, &mut file)?;
                file.sync_all()
            });
        if result.is_err() {
            for file in created {
                let _ = fs::remove_file(file);
            }
            let _ = fs::remove_dir(folder);
            return Err("Could not save all files. Check Downloads permissions and free space.");
        }
    }
    Ok(folder)
}

#[tauri::command]
pub(super) async fn save_phone(state: tauri::State<'_, Current>) -> Result<String, &'static str> {
    let current = state.0.lock().unwrap();
    let mut transfer = current
        .as_ref()
        .ok_or("Sharing cancelled.")?
        .lock()
        .unwrap();
    let dir = dirs::download_dir().ok_or("Downloads is unavailable.")?;
    let path = save_pending(&dir, &mut transfer)?;
    transfer.finish("saved");
    Ok(path.display().to_string())
}

fn save_pending(dir: &Path, transfer: &mut Transfer) -> Result<PathBuf, &'static str> {
    pending(transfer)?;
    if let Some(batch) = transfer.large.as_mut() {
        save_files(dir, batch.names(), |i, file| {
            let source = &mut batch.files[i];
            source.rewind()?;
            while let Some(block) = source.read_block()? {
                file.write_all(&block[4..])?;
            }
            Ok(())
        })
    } else {
        save_to(dir, transfer.payload.as_ref().unwrap())
    }
}
