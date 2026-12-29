#[cfg(target_os = "macos")]
pub mod finder;
use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use walkdir::WalkDir;

const MAX_FILE: u64 = 5_000_000_000;
const MAX_TOTAL: u64 = 10_000_000_000;
const MAX_COUNT: usize = 500;
const MAX_NOTE: u64 = 65536;
const CHUNK: usize = 256 * 1024;
const MAX_PATH: usize = 1024;
const BAD_PATH: &str =
    "A name is unsafe or incompatible with Windows or macOS. Rename it and retry.";
const INVALID: &str = "Invalid Nearby transfer or size limit exceeded.";
const DISK: &str =
    "Could not save the transfer. Check Downloads permissions, names and available space.";

#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize)]
pub(super) struct Summary {
    pub count: usize, // zero means a note
    pub bytes: u64,
}
impl Summary {
    pub fn validate(self) -> Result<Self> {
        if self.count > MAX_COUNT
            || self.bytes > MAX_TOTAL
            || (self.count == 0 && !(1..=MAX_NOTE).contains(&self.bytes))
            || (self.count > 0 && self.bytes > self.count as u64 * MAX_FILE)
        {
            Err(INVALID)
        } else {
            Ok(self)
        }
    }
}

pub(super) struct Item {
    source: PathBuf,
    name: String,
    size: u64,
}

pub(super) enum Payload {
    Note(String),
    Files(Vec<Item>),
}
impl Payload {
    pub fn summary(&self) -> Result<Summary> {
        match self {
            Self::Note(text) => Summary {
                count: 0,
                bytes: text.len() as u64,
            },
            Self::Files(items) => Summary {
                count: items.len(),
                bytes: items.iter().map(|i| i.size).sum(),
            },
        }
        .validate()
    }
}

// Only relative, cross-platform components. In particular, never allow drive
// prefixes, NTFS alternate streams, device names, shell metadata or traversal.
fn safe_name(name: &str) -> Result<()> {
    if name.len() > MAX_PATH || name.split('/').count() > 32 {
        return Err(BAD_PATH);
    }
    for part in name.split('/') {
        let lower = part.to_lowercase();
        let stem = lower.split('.').next().unwrap().trim_end();
        if part.is_empty()
            || part.len() > 255
            || part.starts_with('.')
            || part.ends_with([' ', '.'])
            || part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
            || part.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
            || matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
            || ["com", "lpt"].iter().any(|prefix| {
                stem.strip_prefix(prefix)
                    .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
            })
            || matches!(lower.as_str(), "desktop.ini" | "autorun.inf")
            || [".lnk", ".url", ".scf", ".app"]
                .iter()
                .any(|ext| lower.ends_with(ext))
        {
            return Err(BAD_PATH);
        }
    }
    Ok(())
}

pub(super) fn collect(paths: &[PathBuf]) -> Result<Payload> {
    let mut items = Vec::new();
    let mut total = 0;
    for path in paths {
        let parent = path.parent().ok_or(BAD_PATH)?;
        for entry in WalkDir::new(path)
            .follow_root_links(false)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        {
            let entry = entry.map_err(|_| "Could not read the selected folder.")?;
            let name = entry
                .path()
                .strip_prefix(parent)
                .map_err(|_| BAD_PATH)?
                .to_str()
                .ok_or(BAD_PATH)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            safe_name(&name)?;
            if entry.file_type().is_dir() {
                continue;
            }
            if !entry.file_type().is_file() {
                return Err("Choose regular files only, not links or special files.");
            }
            let size = entry
                .metadata()
                .map_err(|_| "Could not read a selected file.")?
                .len();
            if size > MAX_FILE || items.len() == MAX_COUNT || total + size > MAX_TOTAL {
                return Err("Nearby allows 500 files, 5 GB each and 10 GB total.");
            }
            total += size;
            items.push(Item {
                source: entry.into_path(),
                name,
                size,
            });
        }
    }
    if items.is_empty() {
        return Err("No visible files in this selection.");
    }
    Ok(Payload::Files(items))
}

pub(super) async fn send(stream: &mut protocol::Stream, payload: Payload, job: &Job) -> Result<()> {
    let mut buffer = vec![0; CHUNK];
    match payload {
        Payload::Note(note) => {
            stream.write_all(note.as_bytes()).await.map_err(|_| LOST)?;
            job.advance(note.len());
        }
        Payload::Files(items) => {
            for item in items {
                const CHANGED: &str = "A file changed or is no longer readable. Select it again.";
                let meta = fs::symlink_metadata(&item.source).map_err(|_| CHANGED)?;
                if !meta.is_file() || meta.len() != item.size {
                    return Err(CHANGED);
                }
                let mut file = tokio::fs::File::open(item.source)
                    .await
                    .map_err(|_| CHANGED)?;
                stream
                    .write_u16(item.name.len() as u16)
                    .await
                    .map_err(|_| LOST)?;
                stream
                    .write_all(item.name.as_bytes())
                    .await
                    .map_err(|_| LOST)?;
                stream.write_u64(item.size).await.map_err(|_| LOST)?;
                let mut left = item.size;
                while left > 0 {
                    let n = left.min(CHUNK as u64) as usize;
                    file.read_exact(&mut buffer[..n])
                        .await
                        .map_err(|_| CHANGED)?;
                    stream.write_all(&buffer[..n]).await.map_err(|_| LOST)?;
                    job.advance(n);
                    left -= n as u64;
                }
            }
        }
    }
    stream.flush().await.map_err(|_| LOST)
}

pub(super) async fn receive(
    stream: &mut (impl tokio::io::AsyncRead + Unpin),
    info: Summary,
    job: &Job,
    downloads: &Path,
) -> Result<Delivery> {
    info.validate()?;
    if info.count == 0 {
        let mut text = vec![0; info.bytes as usize];
        stream.read_exact(&mut text).await.map_err(|_| LOST)?;
        job.advance(text.len());
        return Ok(Delivery::Note(
            String::from_utf8(text).map_err(|_| INVALID)?,
        ));
    }
    // A new random directory for each acceptance. Dropping it removes partial
    // files on disconnect, timeout, declining a request, or cancellation.
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let dir = builder
        .prefix("QuickDrop-")
        .tempdir_in(downloads)
        .map_err(|_| DISK)?;
    let mut left = info.bytes;
    let mut buffer = vec![0; CHUNK];
    for _ in 0..info.count {
        let len = stream.read_u16().await.map_err(|_| LOST)? as usize;
        if !(1..=MAX_PATH).contains(&len) {
            return Err(BAD_PATH);
        }
        stream
            .read_exact(&mut buffer[..len])
            .await
            .map_err(|_| LOST)?;
        let name = std::str::from_utf8(&buffer[..len]).map_err(|_| BAD_PATH)?;
        safe_name(name)?;
        let path = dir.path().join(name);
        let mut size = stream.read_u64().await.map_err(|_| LOST)?;
        if size > MAX_FILE || size > left {
            return Err(INVALID);
        }
        left -= size;
        fs::create_dir_all(path.parent().ok_or(BAD_PATH)?).map_err(|_| DISK)?;
        let mut file = tokio::fs::File::create_new(path).await.map_err(|_| DISK)?;
        while size > 0 {
            let n = size.min(CHUNK as u64) as usize;
            stream
                .read_exact(&mut buffer[..n])
                .await
                .map_err(|_| LOST)?;
            file.write_all(&buffer[..n]).await.map_err(|_| DISK)?;
            job.advance(n);
            size -= n as u64;
        }
        file.flush().await.map_err(|_| DISK)?;
    }
    if left != 0 {
        return Err(INVALID);
    }
    Ok(Delivery::Saved(dir.keep().display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cancellation_removes_incomplete_folder() {
        let dir = tempfile::tempdir().unwrap();
        let info = Summary {
            count: 1,
            bytes: (CHUNK + 5) as u64,
        };
        let slot = Slot::default();
        let (job, cancel) = Job::begin(&slot, "Sender".into(), info, true).unwrap();
        job.start();
        let (mut writer, mut reader) = tokio::io::duplex(4096);
        let send = async {
            writer.write_u16(8).await.unwrap();
            writer.write_all(b"copy.dat").await.unwrap();
            writer.write_u64(info.bytes).await.unwrap();
            writer.write_all(&vec![42; CHUNK]).await.unwrap();
            loop {
                let view = slot.lock().unwrap().as_ref().unwrap().view.clone();
                if view.done > 0 {
                    assert_eq!(view.done, CHUNK as u64);
                    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
                    decide(&slot, &view.id, "cancel").unwrap();
                    break;
                }
                tokio::task::yield_now().await;
            }
        };
        let receive = supervise(
            slot.clone(),
            cancel,
            receive(&mut reader, info, &job, dir.path()),
        );
        let (_, result) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(send, receive)
        })
        .await
        .unwrap();
        assert!(matches!(result, Err(CANCELLED)));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn duplicate_names_and_inconsistent_totals_are_not_saved() {
        let dir = tempfile::tempdir().unwrap();
        for (count, bytes) in [(2, 2), (1, 0), (1, 2)] {
            let info = Summary { count, bytes };
            let (job, _cancel) = Job::begin(&Slot::default(), "Sender".into(), info, true).unwrap();
            let mut packet = Vec::new();
            for _ in 0..count {
                packet.extend_from_slice(&[0, 1, b'x']);
                packet.extend_from_slice(&1u64.to_be_bytes());
                packet.push(42);
            }
            assert!(receive(&mut packet.as_slice(), info, &job, dir.path())
                .await
                .is_err());
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn portable_paths_and_size_bounds() {
        for bad in [
            "",
            "../secret",
            "a/../b",
            "a//b",
            "/tmp/a",
            "C:/evil",
            "a\\b",
            "a/b:stream",
            "AUX.txt",
            "lpt1",
            "NUL .txt",
            "x/desktop.ini",
            "photo.jpg.lnk",
            "a. ",
            "\u{202e}txt.exe",
        ] {
            assert!(safe_name(bad).is_err(), "{bad}");
        }
        safe_name("Trip/日本/IMG 01.png").unwrap();
        for (count, bytes) in [
            (501, 2),
            (2, MAX_TOTAL + 1),
            (1, MAX_FILE + 1),
            (0, MAX_NOTE + 1),
            (0, 0),
        ] {
            assert!(Summary { count, bytes }.validate().is_err());
        }
        for (count, bytes) in [(500, MAX_TOTAL), (2, MAX_TOTAL), (1, MAX_FILE), (1, 0)] {
            assert!(Summary { count, bytes }.validate().is_ok());
        }
    }
}
