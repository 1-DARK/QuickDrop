//! Bounded file transfers. Only authenticated ciphertext reaches temporary storage.
use super::*;
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
};
use zip::{
    write::{SimpleFileOptions, StreamWriter},
    CompressionMethod, ZipWriter,
};

pub const CHUNK: usize = 2 * 1024 * 1024;
pub const WIFI: usize = 1_000_000_000;
pub const INTERNET: usize = 100_000_000;
const BAD: &str = "Invalid or out-of-order file chunk. Start a new transfer.";
const DISK: &str = "Could not stage files. Check free space and try again.";
const FOLDER: &str = "Choose a folder with portable, unique relative names.";
const SIZE: &str = "Selection exceeds the file or transfer limit, including ZIP overhead.";

fn limit(kind: u8) -> usize {
    match kind {
        1 | 12..=14 => 50_000_000,
        6..=8 => 25_000_000,
        5 | 9..=11 | 25..=31 => INTERNET,
        15..=18 => 500_000_000,
        19..=24 | 32 => WIFI,
        _ => 0,
    }
}

// A new key per file, independent of the transport. Verify block positions on
// every read. Keep lengths and keys in memory; never trust a length from disk.
pub struct Spool {
    pub kind: u8,
    pub len: usize,
    // Sender-supplied name, bounded but untrusted. Use filename(), never this.
    pub name: Option<String>,
    file: File,
    key: Zeroizing<[u8; 32]>,
    blocks: Vec<usize>,
    next: usize,
    buffer: Zeroizing<Vec<u8>>,
}
impl Spool {
    fn new(kind: u8) -> Result<Self, &'static str> {
        Ok(Self {
            kind,
            len: 0,
            name: None,
            file: tempfile::tempfile().map_err(|_| DISK)?,
            key: Zeroizing::new(rand::random()),
            blocks: vec![],
            next: 0,
            buffer: Zeroizing::new(Vec::new()),
        })
    }
    pub fn ext(&self) -> &'static str {
        files::EXTENSIONS[self.kind as usize - 2]
    }
    // Only valid once the type is final: photos become JPEG, PNG or WebP on completion.
    pub fn filename(&self) -> Option<String> {
        files::clean_name(self.name.as_deref()?, self.ext())
    }
    fn complete(&mut self) -> Result<(), &'static str> {
        self.flush().map_err(|_| DISK)?;
        self.buffer = Zeroizing::new(Vec::new());
        self.rewind().map_err(|_| DISK)
    }
    pub fn rewind(&mut self) -> io::Result<()> {
        self.file.rewind()?;
        self.next = 0;
        Ok(())
    }
    pub fn read_block(&mut self) -> io::Result<Option<Zeroizing<Vec<u8>>>> {
        let Some(&size) = self.blocks.get(self.next) else {
            return Ok(None);
        };
        let mut record = vec![0; size];
        self.file.read_exact(&mut record)?;
        let clear = channel::open(&self.key, &record).ok_or_else(|| io::Error::other(DISK))?;
        if !clear.starts_with(&(self.next as u32).to_be_bytes()) {
            return Err(io::Error::other(DISK));
        }
        self.next += 1;
        Ok(Some(clear))
    }
}
impl Write for Spool {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        if self.buffer.is_empty() {
            self.buffer.reserve(CHUNK + 4);
            self.buffer
                .extend_from_slice(&(self.blocks.len() as u32).to_be_bytes());
        }
        let count = data.len().min(CHUNK + 4 - self.buffer.len());
        self.buffer.extend_from_slice(&data[..count]);
        self.len += count;
        if self.buffer.len() == CHUNK + 4 {
            self.flush()?
        }
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            let record =
                channel::seal(&self.key, &self.buffer).ok_or_else(|| io::Error::other(DISK))?;
            self.file.write_all(&record)?;
            self.blocks.push(record.len());
            self.buffer.zeroize();
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Batch {
    pub files: Vec<Spool>,
    index: usize,
}
impl Batch {
    pub fn size(&self) -> usize {
        self.files.iter().map(|f| f.len).sum()
    }
    pub fn names(&self) -> Vec<String> {
        files::unique_names(self.files.iter().map(|f| (f.filename(), f.ext())))
    }
    pub fn has_names(&self) -> bool {
        self.files.iter().any(|f| f.name.is_some())
    }
    // 0x16: kind, u32 size per file. 0x19 adds u8 length and UTF-8 name, but only
    // for a receiver that asked for it, so older browser pages never see it.
    pub fn manifest(&self, names: bool) -> Vec<u8> {
        let names = (names && self.has_names()).then(|| self.names());
        let mut out = vec![if names.is_some() { 0x19 } else { 0x16 }];
        for (i, file) in self.files.iter().enumerate() {
            out.push(file.kind);
            out.extend_from_slice(&(file.len as u32).to_be_bytes());
            if let Some(names) = &names {
                out.push(names[i].len() as u8);
                out.extend_from_slice(names[i].as_bytes());
            }
        }
        out
    }
    fn read(&mut self) -> io::Result<Zeroizing<Vec<u8>>> {
        while let Some(file) = self.files.get_mut(self.index) {
            if let Some(block) = file.read_block()? {
                return Ok(block);
            }
            self.index += 1;
        }
        Err(io::Error::other(DISK))
    }
}

type Archive = ZipWriter<StreamWriter<Spool>>;
pub struct Stage {
    pub peer: [u8; 32],
    pub remote: bool,
    pub total: usize,
    pub offset: usize,
    pub started: Instant,
    batch: Batch,
    active: Option<Spool>,
    archive: Option<Box<Archive>>,
    paths: Vec<String>,
    buffered: Zeroizing<Vec<u8>>,
    kind: u8,
    size: usize,
    remaining: usize,
}
impl Stage {
    pub fn new(peer: [u8; 32], remote: bool) -> Self {
        Self {
            peer,
            remote,
            total: 0,
            offset: 0,
            started: Instant::now(),
            batch: Batch::default(),
            active: None,
            archive: None,
            paths: vec![],
            buffered: Zeroizing::new(vec![]),
            kind: 0,
            size: 0,
            remaining: 0,
        }
    }
    fn folder_entry(&mut self, block: &[u8], named: bool) -> Result<usize, &'static str> {
        let end = block
            .iter()
            .take(1025)
            .position(|b| *b == 0)
            .ok_or(FOLDER)?;
        let path = std::str::from_utf8(&block[..end]).map_err(|_| FOLDER)?;
        let (root, _) = path.split_once('/').ok_or(FOLDER)?;
        if !path.split('/').all(files::safe_component)
            || self.size <= end + 1
            || self.paths.iter().any(|name| {
                name.to_lowercase() == path.to_lowercase() || name.split('/').next() != Some(root)
            })
        {
            return Err(FOLDER);
        }
        if self.archive.is_none() {
            let mut spool = Spool::new(15)?;
            // The archive takes its folder's name, never a path inside it.
            spool.name = named.then(|| root.to_owned());
            self.archive = Some(Box::new(ZipWriter::new_stream(spool)))
        }
        self.paths.push(path.to_owned());
        self.archive
            .as_mut()
            .unwrap()
            .start_file(
                path,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .map_err(|_| FOLDER)?;
        Ok(end + 1)
    }
    // u32 total source bytes | u32 absolute offset | kind | u32 file size | slice.
    // Every slice is full-sized except the last slice of each file.
    pub fn push(&mut self, packet: &[u8]) -> Result<bool, &'static str> {
        let (header, mut data) = packet.split_first_chunk::<13>().ok_or(BAD)?;
        let total = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let offset = u32::from_be_bytes(header[4..8].try_into().unwrap()) as usize;
        let raw = header[8];
        let kind = raw & !files::NAMED;
        let named = raw != kind;
        let size = u32::from_be_bytes(header[9..].try_into().unwrap()) as usize;
        let max = if self.remote { INTERNET } else { WIFI };
        // A named file's size includes its name and separator, like folder entries.
        let slack = if named && kind != 32 {
            files::NAME_SLACK
        } else {
            0
        };
        if total > max || limit(kind) == 0 || size > limit(kind) + slack || size == 0 {
            return Err(SIZE);
        }
        if offset != self.offset
            || (offset != 0 && self.total != total)
            || offset >= total
            || self.started.elapsed() >= TTL
        {
            return Err(BAD);
        }
        self.total = total;
        let first = self.remaining == 0;
        if first {
            if size > total - offset
                || self.batch.files.len() + self.paths.len() >= files::LIMIT
                || (offset != 0 && (kind == 32) != self.archive.is_some())
            {
                return Err(BAD);
            }
            self.kind = raw;
            self.size = size;
            self.remaining = size;
        }
        if raw != self.kind || size != self.size || data.len() != CHUNK.min(self.remaining) {
            return Err(BAD);
        }
        self.offset += data.len();
        self.remaining -= data.len();
        if kind == 32 {
            if first {
                data = &data[self.folder_entry(data, named)?..]
            }
            self.archive
                .as_mut()
                .ok_or(BAD)?
                .write_all(data)
                .map_err(|_| DISK)?;
        } else {
            // Only photo sanitization and UTF-8 validation require a whole file;
            // these are capped independently at 50 MB and 25 MB respectively.
            let buffered = matches!(kind, 1 | 6..=8);
            if first {
                let mut name = None;
                if named {
                    let end = data
                        .iter()
                        .take(files::MAX_RAW_NAME + 1)
                        .position(|b| *b == 0)
                        .ok_or(BAD)?;
                    let text = std::str::from_utf8(&data[..end]).map_err(|_| BAD)?;
                    if self.size <= end + 1 {
                        return Err(BAD);
                    }
                    if self.size - end - 1 > limit(kind) {
                        return Err(SIZE);
                    }
                    name = (!text.is_empty()).then(|| text.to_owned());
                    data = &data[end + 1..];
                }
                if !buffered && !files::matches_container(kind, data) {
                    return Err("File contents do not match the extension.");
                }
                let mut spool = Spool::new(kind)?;
                spool.name = name;
                self.active = Some(spool);
            }
            let file = self.active.as_mut().ok_or(BAD)?;
            if buffered {
                self.buffered.extend_from_slice(data);
                if self.remaining == 0 {
                    if kind == 1 {
                        let photo = Payload::photo(&self.buffered).map_err(|_| "Invalid photo.")?;
                        file.kind = match photo.mime {
                            "image/jpeg" => 2,
                            "image/png" => 3,
                            "image/webp" => 4,
                            _ => return Err(BAD),
                        };
                        file.write_all(&photo.bytes).map_err(|_| DISK)?;
                    } else {
                        if self.buffered.contains(&0)
                            || std::str::from_utf8(&self.buffered).is_err()
                        {
                            return Err("Invalid UTF-8 text.");
                        }
                        file.write_all(&self.buffered).map_err(|_| DISK)?;
                    }
                    self.buffered.zeroize();
                }
            } else {
                file.write_all(data).map_err(|_| DISK)?
            }
            if self.remaining == 0 {
                let mut file = self.active.take().ok_or(BAD)?;
                file.complete()?;
                self.batch.files.push(file);
            }
        }
        if self.offset != total {
            return Ok(false);
        }
        if let Some(zip) = self.archive.take() {
            let mut file = zip.finish().map_err(|_| DISK)?.into_inner();
            file.complete()?;
            self.batch.files.push(file);
        }
        if self.batch.size() > max {
            return Err(SIZE);
        }
        Ok(true)
    }
    pub fn finish(self) -> Result<Batch, &'static str> {
        if self.offset != self.total || self.batch.files.is_empty() || self.started.elapsed() >= TTL
        {
            return Err(BAD);
        }
        Ok(self.batch)
    }
}

pub struct Download {
    pub key: Zeroizing<[u8; 32]>,
    pub offset: usize,
    pub started: Instant,
}

// Authenticate every request with the channel established by the single claim.
// Only the last response discloses the receipt needed to confirm delivery.
pub async fn part(
    State(shared): State<Shared>,
    packet: Bytes,
) -> impl axum::response::IntoResponse {
    let mut t = shared.lock().unwrap();
    t.expire();
    let response = next(&mut t, &packet);
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_TYPE, "application/octet-stream"),
        ],
        response,
    )
}
fn next(t: &mut Transfer, packet: &[u8]) -> Result<Vec<u8>, StatusCode> {
    let download = t.download.as_mut().ok_or(StatusCode::GONE)?;
    let request = channel::open(&download.key, packet).ok_or(StatusCode::FORBIDDEN)?;
    if request.len() != 5
        || request[0] != 0x17
        || request[1..] != (download.offset as u32).to_be_bytes()
    {
        return Err(StatusCode::CONFLICT);
    }
    let batch = t.large.as_mut().ok_or(StatusCode::GONE)?;
    let block = batch
        .read()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut clear = Zeroizing::new(Vec::with_capacity(37 + block.len()));
    clear.push(0x18);
    clear.extend_from_slice(&request[1..]);
    download.offset += block.len() - 4;
    let last = download.offset == batch.size();
    if last {
        clear.extend_from_slice(t.receipt.as_ref().ok_or(StatusCode::GONE)?.as_slice())
    } else {
        clear.resize(37, 0)
    }
    clear.extend_from_slice(&block[4..]);
    let reply = channel::seal(&download.key, &clear).ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    if last {
        t.large = None;
        t.download = None;
    }
    Ok(reply)
}

#[cfg(test)]
mod tests;
