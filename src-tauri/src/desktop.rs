use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use tauri::{AppHandle, Builder, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = app.show();
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _=window.eval("if (!document.querySelector('dialog[open]')) document.querySelector('textarea')?.focus()");
    }
}
pub fn configure(builder: Builder<Wry>) -> Builder<Wry> {
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let result = app.global_shortcut().on_shortcut(
                if cfg!(feature = "smoke") {
                    "Command+Shift+Alt+D"
                } else {
                    "Command+Shift+D"
                },
                |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        reveal(app)
                    }
                },
            );
            if let Err(err) = &result {
                eprintln!("QuickDrop shortcut unavailable: {err}")
            }
            app.manage(super::ShortcutActive(result.is_ok()));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                super::cancel(window.state());
                window.state::<super::nearby::Nearby>().close();
                if let Some(web) = window.get_webview_window("main") {
                    let _ =
                        web.eval("document.querySelectorAll('dialog[open]').forEach(d=>d.close())");
                }
                let _ = window.hide();
            }
        })
}
pub fn read() -> Result<String, String> {
    // Apple's exported constant for public.utf8-plain-text.
    let kind = unsafe { NSPasteboardTypeString };
    #[cfg(not(feature = "smoke"))]
    let board = NSPasteboard::generalPasteboard();
    #[cfg(feature = "smoke")]
    let board = {
        let b = NSPasteboard::pasteboardWithUniqueName();
        assert!(b.stringForType(kind).is_none());
        assert!(b.setString_forType(
            &objc2_foundation::NSString::from_str("Hello 🍃\n<plain text>"),
            kind
        ));
        b
    };
    let text = board
        .stringForType(kind)
        .map(|s| s.to_string())
        .unwrap_or_default();
    #[cfg(feature = "smoke")]
    board.clearContents();
    if text.trim().is_empty() {
        return Err("Copy some text first, then choose Share clipboard.".into());
    }
    if text.len() > 65536 {
        return Err("Clipboard text exceeds 64 KB. Copy a shorter selection.".into());
    }
    Ok(text)
}
