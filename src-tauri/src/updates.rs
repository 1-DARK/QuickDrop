use semver::Version;
use std::time::Duration;
use tauri_plugin_updater::{Update, UpdaterExt};

fn newer_stable(current: &Version, candidate: &Version) -> bool {
    candidate.pre.is_empty() && candidate.cmp_precedence(current).is_gt()
}

async fn latest(app: &tauri::AppHandle) -> Result<Option<Update>, &'static str> {
    const UNSUPPORTED: &str = if cfg!(target_os = "linux") {
        "On Linux, download the latest .deb from github.com/1-DARK/QuickDrop/releases and install it with apt."
    } else {
        "Updates are only available in supported QuickDrop installations."
    };
    // Only packaged builds on supported targets may replace themselves.
    if cfg!(debug_assertions)
        || !cfg!(any(
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "windows", target_arch = "x86_64")
        ))
    {
        return Err(UNSUPPORTED);
    }
    #[cfg(target_os = "macos")]
    if !std::env::current_exe()
        .map_err(|_| UNSUPPORTED)?
        .ends_with("QuickDrop.app/Contents/MacOS/QuickDrop")
    {
        return Err(UNSUPPORTED);
    }
    app.updater_builder()
        .timeout(Duration::from_secs(180))
        .version_comparator(|current, release| newer_stable(&current, &release.version))
        .build()
        .map_err(|_| "Could not start the updater.")?
        .check()
        .await
        .map_err(|_| "Couldn’t check for updates. Check your internet connection and try again.")
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<Option<String>, &'static str> {
    Ok(latest(&app).await?.map(|update| update.version))
}

#[tauri::command]
pub async fn install_update(app: tauri::AppHandle, version: String) -> Result<(), &'static str> {
    // Recheck the manifest; never accept a download URL or signature from the webview.
    let update = latest(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("Release changed. Check again.")?;
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|_| "Could not download or verify the update.")?;
    // Windows exits into NSIS; macOS returns after replacing the bundle.
    update
        .install(bytes)
        .map_err(|_| "Could not install the update.")?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_versions() {
        let current = Version::new(0, 9, 0);
        assert!(newer_stable(&current, &Version::new(0, 10, 0)));
        for tag in ["0.8.0", "0.9.0", "0.9.0+build", "1.0.0-beta.1"] {
            assert!(!newer_stable(&current, &Version::parse(tag).unwrap()));
        }
    }
}
