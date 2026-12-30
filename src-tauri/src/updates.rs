use semver::Version;
use std::time::Duration;
use tauri_plugin_updater::{Update, UpdaterExt};

fn newer_stable(current: &Version, candidate: &Version) -> bool {
    candidate.pre.is_empty() && candidate.cmp_precedence(current).is_gt()
}

const UNSUPPORTED: &str = "Updates are only available in supported QuickDrop installations.";

const DEB: &str = "linux-x86_64-deb";
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;

async fn latest(app: &tauri::AppHandle) -> Result<Option<Update>, &'static str> {
    // Only packaged builds on supported targets may replace themselves.
    if cfg!(debug_assertions)
        || !cfg!(any(
            all(target_os = "macos", target_arch = "aarch64"),
            all(target_os = "windows", target_arch = "x86_64"),
            all(target_os = "linux", target_arch = "x86_64")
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
    let builder = app.updater_builder();
    #[cfg(target_os = "linux")]
    let builder = builder.target(linux::target(app)?);
    builder
        .timeout(Duration::from_secs(180))
        .version_comparator(|current, release| newer_stable(&current, &release.version))
        .build()
        .map_err(|_| "Could not start the updater.")?
        .check()
        .await
        .map_err(|_| "Couldn’t check for updates. Check your internet connection and try again.")
}

#[derive(serde::Serialize)]
pub struct AvailableUpdate {
    version: String,
    deb: bool,
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<Option<AvailableUpdate>, &'static str> {
    Ok(latest(&app).await?.map(|update| AvailableUpdate {
        version: update.version,
        deb: update.target == DEB,
    }))
}

#[tauri::command]
pub async fn install_update(
    app: tauri::AppHandle,
    version: String,
) -> Result<String, &'static str> {
    // Recheck the manifest; never accept a download URL or signature from the webview.
    let update = latest(&app)
        .await?
        .filter(|update| update.version == version)
        .ok_or("Release changed. Check again.")?;
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|_| "Could not download or verify the update.")?;
    // Never replace a package-managed executable or request a password ourselves.
    #[cfg(target_os = "linux")]
    if update.target == DEB {
        return tokio::task::spawn_blocking(move || linux::open_installer(&bytes, &version))
            .await
            .map_err(|_| "Could not open the Ubuntu installer.")?;
    }
    // Windows exits into NSIS; macOS and AppImage restart after replacement.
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
