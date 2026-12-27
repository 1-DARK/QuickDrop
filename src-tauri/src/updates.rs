use semver::Version;
use serde::Deserialize;
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/1-DARK/QuickDrop/releases/latest";

fn installer() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("QuickDrop-arm64.dmg"),
        ("windows", "x86_64") => Some("QuickDrop-Setup-x64.exe"),
        _ => None,
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

impl Release {
    fn update(&self, current: &Version, filename: &str) -> Option<String> {
        let tag = self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name);
        let version = Version::parse(tag).ok()?;
        (version.pre.is_empty()
            && version.cmp_precedence(current).is_gt()
            && self.assets.iter().any(|asset| asset.name == filename))
        .then(|| version.to_string())
    }
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Option<String> {
    let filename = installer()?;
    let release = reqwest::Client::builder()
        .user_agent("QuickDrop")
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?
        .get(LATEST)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Release>()
        .await
        .ok()?;
    release.update(&app.package_info().version, filename)
}

#[tauri::command]
pub fn download_update() -> Result<(), ()> {
    let filename = installer().ok_or(())?;
    open::that(format!(
        "https://github.com/1-DARK/QuickDrop/releases/latest/download/{filename}"
    ))
    .map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_newer_stable_releases_with_matching_installer() {
        let current = Version::new(0, 9, 0);
        let mut release = Release {
            tag_name: "v0.10.0".into(),
            assets: vec![Asset {
                name: "app.dmg".into(),
            }],
        };
        assert_eq!(
            release.update(&current, "app.dmg").as_deref(),
            Some("0.10.0")
        );
        assert_eq!(release.update(&current, "app.exe"), None);
        for tag in ["0.8.0", "v0.9.0", "0.9.0+build", "v1.0.0-beta.1", "invalid"] {
            release.tag_name = tag.into();
            assert_eq!(release.update(&current, "app.dmg"), None);
        }
    }
}
