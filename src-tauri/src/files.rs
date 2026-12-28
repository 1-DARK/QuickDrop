//! Flat, bounded batches: one type byte, u32 big-endian length, then bytes.
//! Only folder entries carry relative names, used inside a ZIP, never on disk.
use super::Payload;
use zeroize::Zeroizing;

// Legacy single-packet transport. Larger batches use stream::Stage.
pub const MAX: usize = 10 * 1024 * 1024;
pub const LIMIT: usize = 50;
pub const BATCH: &str = "application/x-quickdrop-files";

// Wire IDs are stable. 1 requests photo sanitization; 32 is input-only.
pub const EXTENSIONS: [&str; 30] = [
    "jpg", "png", "webp", "pdf", "txt", "csv", "md", "docx", "xlsx", "pptx", "gif", "heic", "heif",
    "zip", "rar", "apk", "exe", "mp4", "mov", "m4v", "webm", "mkv", "avi", "mp3", "wav", "m4a",
    "aac", "flac", "ogg", "opus",
];
const ZIP: u8 = 15;

// Container signatures are a sanity check, not verification of contents or safety.
pub(super) fn matches_container(kind: u8, data: &[u8]) -> bool {
    let ftyp = data.len() >= 12 && &data[4..8] == b"ftyp";
    let riff = data.starts_with(b"RIFF") && data.len() >= 12;
    match kind {
        5 => data.starts_with(b"%PDF-"),
        9..=11 => data.starts_with(b"PK\x03\x04"),
        12 => data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a"),
        13 | 14 => {
            ftyp && matches!(
                &data[8..12],
                b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"heim" | b"heis"
            )
        }
        ZIP => data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06"),
        16 => data.starts_with(b"Rar!\x1a\x07\x00") || data.starts_with(b"Rar!\x1a\x07\x01\x00"),
        17 => data.starts_with(b"PK\x03\x04"),
        18 => {
            data.starts_with(b"MZ")
                && data.get(60..64).is_some_and(|offset| {
                    let start = u32::from_le_bytes(offset.try_into().unwrap()) as usize;
                    data.get(start..)
                        .is_some_and(|tail| tail.starts_with(b"PE\0\0"))
                })
        }
        19 | 21 | 27 => ftyp,
        20 => ftyp || matches!(data.get(4..8), Some(b"moov" | b"mdat" | b"wide")),
        22 | 23 => data.starts_with(b"\x1a\x45\xdf\xa3"),
        24 => riff && &data[8..12] == b"AVI ",
        25 => data.starts_with(b"ID3") || matches!(data, [0xff, b, ..] if b & 0xe6 == 0xe2),
        26 => riff && &data[8..12] == b"WAVE",
        28 => data.starts_with(b"ADIF") || matches!(data, [0xff, b, ..] if b & 0xf6 == 0xf0),
        29 => data.starts_with(b"fLaC"),
        30 | 31 => data.starts_with(b"OggS"),
        _ => false,
    }
}

pub(super) fn safe_component(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !part.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
        && !part.chars().any(char::is_control)
        && !matches!(stem.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        && !matches!(
            stem.as_bytes(),
            [b'C', b'O', b'M', b'0'..=b'9'] | [b'L', b'P', b'T', b'0'..=b'9']
        )
}

pub fn prepare(mut input: &[u8]) -> Result<Payload, String> {
    const BAD: &str = "Invalid single-packet selection. Choose up to 50 non-empty files.";
    if input.is_empty() || input.len() > MAX + 5 * LIMIT {
        return Err(BAD.into());
    }
    let mut out = Zeroizing::new(Vec::with_capacity(input.len()));
    let mut total = 0;
    let mut count = 0;
    while !input.is_empty() {
        count += 1;
        let (header, rest) = input.split_first_chunk::<5>().ok_or(BAD)?;
        let len = u32::from_be_bytes(header[1..].try_into().unwrap()) as usize;
        if count > LIMIT || len == 0 || len > MAX - total || len > rest.len() {
            return Err(BAD.into());
        }
        total += len;
        let (data, next) = rest.split_at(len);
        input = next;
        let photo;
        let (kind, bytes) = match header[0] {
            1 => {
                photo = Payload::photo(data)?;
                if count == 1 && input.is_empty() {
                    return Ok(photo);
                }
                let kind = match photo.mime {
                    "image/jpeg" => 2,
                    "image/png" => 3,
                    "image/webp" => 4,
                    _ => return Err(BAD.into()),
                };
                (kind, photo.bytes.as_slice())
            }
            kind @ 6..=8 if !data.contains(&0) && std::str::from_utf8(data).is_ok() => (kind, data),
            kind if matches_container(kind, data) => (kind, data),
            _ => {
                return Err(
                    "Unsupported file or content doesn’t match its extension. Nothing was shared."
                        .into(),
                )
            }
        };
        if out.len() + bytes.len() + 5 > MAX + 5 * LIMIT {
            return Err(BAD.into());
        }
        out.push(kind);
        out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
        out.extend_from_slice(bytes);
    }
    Ok(Payload {
        mime: BATCH,
        bytes: std::mem::take(&mut *out),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(kind: u8, bytes: &[u8]) -> Vec<u8> {
        [&[kind][..], &(bytes.len() as u32).to_be_bytes(), bytes].concat()
    }
    #[test]
    fn sanitizes_each_photo_and_preserves_documents() {
        let png = include_bytes!("../tests/fixtures/alpha.png");
        let jpg = include_bytes!("../tests/fixtures/progressive.jpg");
        let pdf = item(5, b"%PDF-1.7\n%%EOF");
        let text = item(6, "hello 🍃".as_bytes());
        let mixed = [item(1, png), item(1, jpg), pdf.clone(), text.clone()].concat();
        let result = prepare(&mixed).unwrap();
        assert_eq!(result.mime, BATCH);
        assert_eq!(
            result.bytes,
            [
                item(3, &Payload::photo(png).unwrap().bytes),
                item(2, &Payload::photo(jpg).unwrap().bytes),
                pdf,
                text
            ]
            .concat()
        );
        assert_eq!(prepare(&item(1, jpg)).unwrap().mime, "image/jpeg");
    }
    #[test]
    fn preserves_supported_containers_and_rejects_bad_headers() {
        let mut exe = vec![0; 68];
        exe[..2].copy_from_slice(b"MZ");
        exe[60] = 64;
        exe[64..].copy_from_slice(b"PE\0\0");
        let headers: [&[u8]; 20] = [
            b"GIF89a",
            b"....ftypheic",
            b"....ftypmif1",
            b"PK\x03\x04",
            b"Rar!\x1a\x07\x01\0",
            b"PK\x03\x04",
            &exe,
            b"....ftypisom",
            b"....moov",
            b"....ftypM4V ",
            b"\x1a\x45\xdf\xa3",
            b"\x1a\x45\xdf\xa3",
            b"RIFF....AVI ",
            b"ID3",
            b"RIFF....WAVE",
            b"....ftypM4A ",
            b"\xff\xf1",
            b"fLaC",
            b"OggS",
            b"OggS",
        ];
        for (kind, header) in (12..=31).zip(headers) {
            let data = item(kind, header);
            assert_eq!(prepare(&data).unwrap().bytes, data);
            assert!(prepare(&item(kind, b"not a matching header")).is_err());
        }
        assert!(prepare(&item(18, b"MZ")).is_err());
    }

    #[test]
    fn rejects_invalid_or_oversized_batches_atomically() {
        for bytes in [
            vec![],
            vec![1, 0],
            vec![5, 0, 0, 0, 8, 0],
            item(6, b""),
            item(6, b"ok").repeat(LIMIT + 1),
            item(5, b"not a PDF"),
            item(7, b"\0"),
            item(9, b"MZ"),
            item(255, b"test"),
            [item(6, b"ok"), item(1, b"broken")].concat(),
            item(6, &vec![b'a'; MAX + 1]),
        ] {
            assert!(prepare(&bytes).is_err());
        }
        assert!(prepare(&item(6, b"a").repeat(LIMIT)).is_ok());
    }
}
