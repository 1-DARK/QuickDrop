use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use std::fs;
use tauri_plugin_updater::RemoteRelease;

fn decode(text: &str) -> String {
    String::from_utf8(STANDARD.decode(text).unwrap()).unwrap()
}

#[test]
#[ignore = "requires packaged and signed release assets in dist/"]
fn signed_release() {
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let key = config["plugins"]["updater"]["pubkey"].as_str().unwrap();
    let public = PublicKey::decode(&decode(key)).unwrap();
    let release: RemoteRelease =
        serde_json::from_slice(&fs::read("../dist/latest.json").unwrap()).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(release.version.to_string(), version);
    for (platform, file) in [
        ("darwin-aarch64", "QuickDrop.app.tar.gz"),
        ("windows-x86_64", "QuickDrop-Setup-x64.exe"),
        ("linux-x86_64-deb", "QuickDrop-linux-amd64.deb"),
        ("linux-x86_64-appimage", "QuickDrop-linux-amd64.AppImage"),
    ] {
        assert_eq!(
            release.download_url(platform).unwrap().as_str(),
            format!("https://github.com/1-DARK/QuickDrop/releases/download/v{version}/{file}")
        );
        let signature = Signature::decode(&decode(release.signature(platform).unwrap())).unwrap();
        let bytes = fs::read(format!("../dist/{file}")).unwrap();
        public.verify(&bytes, &signature, true).unwrap();
        assert!(signature
            .trusted_comment()
            .split('\t')
            .any(|field| field == format!("version:{version}")));
    }
}
