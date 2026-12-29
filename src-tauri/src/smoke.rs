use super::*;
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[tauri::command]
async fn phone_test(input: String) -> Result<(), String> {
    let exe = std::env::current_exe()
        .unwrap()
        .with_file_name("phone-test");
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .map_err(|e| e.to_string())?;
    if !child.wait().unwrap().success() {
        return Err("Phone page failed".into());
    }
    Ok(())
}
#[tauri::command]
fn report(error: String) {
    if !error.is_empty() {
        eprintln!("{error}");
        std::process::exit(1)
    }
    println!("Desktop and phone tests passed");
    std::process::exit(0)
}
#[tauri::command]
async fn restore_test(window: tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use tauri::Manager;
        window.close().map_err(|e| e.to_string())?;
        tokio::time::sleep(Duration::from_millis(400)).await;
        if window.is_visible().unwrap() {
            return Err("Close failed to hide window".into());
        }
        desktop::reveal(window.app_handle());
        tokio::time::sleep(Duration::from_millis(400)).await;
        if !window.is_visible().unwrap() {
            return Err("Restore failed".into());
        }
    }
    Ok(())
}
#[cfg(target_os = "macos")]
#[tauri::command]
fn finder_test(app: tauri::AppHandle) {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("smoke");
    nearby::finder::opened(&app, vec![tauri::Url::from_directory_path(folder).unwrap()]);
}
pub fn run() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(90));
        eprintln!("Desktop timed out");
        std::process::exit(1)
    });
    builder()
        .invoke_handler(tauri::generate_handler![
            share,
            share_files,
            stage_files,
            inbox::receive_phone,
            inbox::review_phone,
            inbox::save_phone,
            cancel,
            status,
            offline_qr,
            clipboard_text,
            shortcut_active,
            nearby::nearby_open,
            nearby::nearby_close,
            nearby::nearby_status,
            nearby::nearby_visible,
            nearby::nearby_pick,
            nearby::nearby_send,
            nearby::nearby_decide,
            #[cfg(target_os = "macos")]
            finder_test,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_next,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_clear,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_nearby,
            #[cfg(target_os = "macos")]
            nearby::finder::finder_read,
            restore_test,
            phone_test,
            report
        ])
        .on_page_load(|web, page| {
            if page.event() == tauri::webview::PageLoadEvent::Finished {
                web.eval(include_str!("../smoke/desktop.js")).unwrap();
            }
        })
        .run(tauri::generate_context!())
        .unwrap()
}
