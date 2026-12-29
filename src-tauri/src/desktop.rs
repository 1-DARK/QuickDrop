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
// Smoke tests share a private pasteboard across the UI and receipt threads.
fn with_board<T>(f: impl FnOnce(&NSPasteboard) -> T) -> T {
    #[cfg(not(feature = "smoke"))]
    let board = NSPasteboard::generalPasteboard();
    #[cfg(feature = "smoke")]
    let board = {
        use objc2_foundation::NSString;
        static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let name = NAME.get_or_init(|| {
            let b = NSPasteboard::pasteboardWithUniqueName();
            assert!(
                b.setString_forType(&NSString::from_str("Hello 🍃\n<plain text>"), unsafe {
                    NSPasteboardTypeString
                })
            );
            b.name().to_string()
        });
        NSPasteboard::pasteboardWithName(&NSString::from_str(name))
    };
    f(&board)
}

pub fn read() -> Result<(String, isize), String> {
    with_board(read_board)
}

fn read_board(board: &NSPasteboard) -> Result<(String, isize), String> {
    let change = board.changeCount();
    let text = board
        .stringForType(unsafe { NSPasteboardTypeString })
        .map(|s| s.to_string())
        .unwrap_or_default();
    if board.changeCount() != change {
        return Err("Clipboard changed. Try sharing again.".into());
    }
    if text.trim().is_empty() {
        return Err("Copy some text first, then choose Share clipboard.".into());
    }
    if text.len() > 65536 {
        return Err("Clipboard text exceeds 64 KB. Copy a shorter selection.".into());
    }
    Ok((text, change))
}

pub fn matches(change: isize, note: &str) -> bool {
    with_board(|board| {
        board.changeCount() == change
            && read_board(board).is_ok_and(|(text, id)| id == change && text == note)
    })
}

pub fn clear_if_unchanged(change: isize) {
    with_board(|board| clear_board(board, change));
}

fn clear_board(board: &NSPasteboard, change: isize) {
    // A fresh copy, even of identical text, belongs to the user.
    if board.changeCount() == change {
        board.clearContents();
    }
}

#[cfg(test)]
#[test]
fn clipboard_preserves_new_copies() {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let copy = |text: &str| {
        board.clearContents();
        assert!(
            board.setString_forType(&objc2_foundation::NSString::from_str(text), unsafe {
                NSPasteboardTypeString
            })
        );
    };
    copy("sent");
    let (_, original) = read_board(&board).unwrap();
    for text in ["sent", "new copy"] {
        copy(text);
        clear_board(&board, original);
        assert_eq!(read_board(&board).unwrap().0, text);
    }
    clear_board(&board, board.changeCount());
    assert!(read_board(&board).is_err());
}
