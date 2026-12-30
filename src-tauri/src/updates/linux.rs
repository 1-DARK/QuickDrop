use super::{DEB, UNSUPPORTED};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

const APPIMAGE: &str = "linux-x86_64-appimage";
const BINARY: &str = "usr/lib/quickdrop/quickdrop";

#[cfg(target_os = "linux")]
pub fn target(app: &tauri::AppHandle) -> Result<&'static str, &'static str> {
    use tauri::Manager;
    let exe = std::env::current_exe().map_err(|_| UNSUPPORTED)?;
    let env = app.env();
    package(
        &exe,
        env.appdir.as_deref().map(Path::new),
        env.appimage.as_deref().map(Path::new),
    )
}

fn package(
    exe: &Path,
    appdir: Option<&Path>,
    image: Option<&Path>,
) -> Result<&'static str, &'static str> {
    // Inherited AppImage variables must never redirect a system installation.
    if exe == Path::new("/usr/lib/quickdrop/quickdrop") {
        return Ok(DEB);
    }
    if let (Some(dir), Some(image)) = (appdir, image) {
        if dir.is_absolute() && dir.join(BINARY) == exe && image.is_absolute() && image.is_file() {
            return Ok(APPIMAGE);
        }
    }
    Err(UNSUPPORTED)
}

fn save_deb(downloads: &Path, bytes: &[u8], version: &str) -> Result<PathBuf, &'static str> {
    // The signed version is shared across platforms. Don't hand another signed
    // artifact to the system's package opener if a manifest is misconfigured.
    if !bytes.starts_with(b"!<arch>\ndebian-binary") {
        return Err("The verified update is not a Debian package.");
    }
    const ERROR: &str = "Could not save the update. Check Downloads permissions and disk space.";
    let mut file = tempfile::Builder::new()
        .prefix(&format!("QuickDrop-{version}-"))
        .suffix(".deb")
        .tempfile_in(downloads)
        .map_err(|_| ERROR)?;
    file.write_all(bytes).map_err(|_| ERROR)?;
    file.as_file().sync_all().map_err(|_| ERROR)?;
    file.keep().map(|(_, path)| path).map_err(|_| ERROR)
}

#[cfg(target_os = "linux")]
pub fn open_installer(bytes: &[u8], version: &str) -> Result<String, &'static str> {
    let downloads = dirs::download_dir().ok_or("Downloads is unavailable.")?;
    let path = save_deb(&downloads, bytes, version)?;
    let name = path.file_name().unwrap().to_string_lossy();
    let opened = std::process::Command::new("/usr/bin/gio")
        .arg("open")
        .arg(&path)
        .status()
        .is_ok_and(|s| s.success());
    let next = if opened {
        "Approve installation in Ubuntu, then restart QuickDrop."
    } else {
        "Open the file with Ubuntu’s package installer, then restart QuickDrop."
    };
    Ok(format!("Verified and saved {name} in Downloads. {next}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_selection_keeps_system_install_separate() {
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("QuickDrop.AppImage");
        std::fs::write(&image, b"test").unwrap();
        let system = Path::new("/usr/lib/quickdrop/quickdrop");
        let bundled = dir.path().join(BINARY);
        assert_eq!(package(system, Some(dir.path()), Some(&image)), Ok(DEB));
        assert_eq!(
            package(&bundled, Some(dir.path()), Some(&image)),
            Ok(APPIMAGE)
        );
        assert!(package(&bundled, None, None).is_err());
        assert!(package(Path::new("/tmp/quickdrop"), Some(dir.path()), Some(&image)).is_err());
    }

    #[test]
    fn saves_only_deb_downloads_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = b"!<arch>\ndebian-binary   ";
        assert!(save_deb(dir.path(), b"not a package", "1.0.1").is_err());
        let first = save_deb(dir.path(), bytes, "1.0.1").unwrap();
        let second = save_deb(dir.path(), bytes, "1.0.1").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), bytes);
    }
}
