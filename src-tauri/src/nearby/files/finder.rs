//! Finder supplies paths through macOS open events, never through webview IPC.
use super::*;
use std::{collections::VecDeque, os::unix::fs::FileExt};

#[derive(Default)]
pub struct Finder {
    pending: Mutex<VecDeque<Vec<PathBuf>>>,
    current: Mutex<Option<Payload>>,
}

pub fn opened(app: &AppHandle, urls: Vec<tauri::Url>) {
    let Ok(paths) = urls
        .iter()
        .map(|u| u.to_file_path())
        .collect::<std::result::Result<Vec<_>, _>>()
    else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    app.state::<Finder>()
        .pending
        .lock()
        .unwrap()
        .push_back(paths);
    crate::desktop::reveal(app);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.eval("window.checkFinder?.()");
    }
}

#[tauri::command]
pub async fn finder_next(state: State<'_, Finder>) -> Result<Option<Vec<(String, u64)>>> {
    let Some(paths) = state.pending.lock().unwrap().pop_front() else {
        return Ok(None);
    };
    let payload = tokio::task::spawn_blocking(move || collect(&paths))
        .await
        .map_err(|_| LOST)??;
    let Payload::Files(items) = &payload else {
        return Err(INVALID);
    };
    let list = items.iter().map(|i| (i.name.clone(), i.size)).collect();
    *state.current.lock().unwrap() = Some(payload);
    Ok(Some(list))
}

#[tauri::command]
pub fn finder_clear(state: State<'_, Finder>) {
    state.current.lock().unwrap().take();
}

#[tauri::command]
pub fn finder_nearby(state: State<'_, Finder>, nearby: State<'_, Nearby>) -> Result<bool> {
    let mut guard = nearby.0.lock().unwrap();
    let session = guard.as_mut().ok_or(CLOSED)?;
    session.selection = Some(state.current.lock().unwrap().take().ok_or(INVALID)?);
    Ok(true)
}

#[tauri::command]
pub async fn finder_read(
    state: State<'_, Finder>,
    index: usize,
    offset: u64,
    length: usize,
) -> Result<tauri::ipc::Response> {
    let (path, size) = {
        let current = state.current.lock().unwrap();
        let Some(Payload::Files(items)) = current.as_ref() else {
            return Err(INVALID);
        };
        let item = items.get(index).ok_or(INVALID)?;
        (item.source.clone(), item.size)
    };
    if length > 2 * 1024 * 1024 || offset > size || length as u64 > size - offset {
        return Err(INVALID);
    }
    tokio::task::spawn_blocking(move || {
        const CHANGED: &str = "A Finder file changed or is unreadable. Select it again.";
        if fs::canonicalize(&path).map_err(|_| CHANGED)? != path {
            return Err(CHANGED);
        }
        let file = fs::File::open(path).map_err(|_| CHANGED)?;
        let meta = file.metadata().map_err(|_| CHANGED)?;
        if !meta.is_file() || meta.len() != size {
            return Err(CHANGED);
        }
        let mut data = vec![0; length];
        file.read_exact_at(&mut data, offset).map_err(|_| CHANGED)?;
        Ok(tauri::ipc::Response::new(data))
    })
    .await
    .map_err(|_| LOST)?
}
