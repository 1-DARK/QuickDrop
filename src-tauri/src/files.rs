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

// Optional original filenames. A stream packet whose type byte has NAMED set
// begins its file with `name\0` (the same layout folder entries use). Names are
// untrusted: always run them through clean_name, which mirrors receiver.js.
pub const NAMED: u8 = 0x80;
pub const NAME_SLACK: usize = MAX_RAW_NAME + 1;
pub const MAX_RAW_NAME: usize = 1024;
const MAX_NAME: usize = 120;

fn hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// Reduce a sender-supplied name to one portable file name whose extension
/// matches the validated content. Never trusts directories or the claimed type.
pub fn clean_name(raw: &str, ext: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = base
        .chars()
        .filter(|c| !c.is_control() && !hidden_format(*c))
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' ']);
    let own = [ext];
    let aliases: &[&str] = if ext == "jpg" { &["jpg", "jpeg"] } else { &own };
    let (stem, suffix) = match name.rsplit_once('.') {
        Some((stem, tail)) if aliases.contains(&tail.to_ascii_lowercase().as_str()) => (stem, tail),
        Some((stem, tail))
            if tail.eq_ignore_ascii_case("jpeg")
                || EXTENSIONS.contains(&tail.to_ascii_lowercase().as_str()) =>
        {
            (stem, ext)
        }
        _ => (name, ext),
    };
    let mut stem = stem.trim_end_matches(['.', ' ']).trim_start().to_owned();
    while stem.len() + 1 + suffix.len() > MAX_NAME {
        stem.pop();
    }
    let stem = stem.trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        return None;
    }
    let mut candidate = format!("{stem}.{suffix}");
    if !safe_component(&candidate) {
        candidate.insert(0, '_');
    }
    safe_component(&candidate).then_some(candidate)
}

/// Final names for a batch: cleaned sender names, otherwise QuickDrop-N.ext.
/// Comparison is case-insensitive so nothing collides on macOS or Windows.
pub fn unique_names(
    entries: impl IntoIterator<Item = (Option<String>, &'static str)>,
) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    entries
        .into_iter()
        .enumerate()
        .map(|(i, (name, ext))| {
            let name = name.unwrap_or_else(|| format!("QuickDrop-{}.{ext}", i + 1));
            let (stem, dot) = name
                .rsplit_once('.')
                .map_or((name.as_str(), String::new()), |(s, e)| {
                    (s, format!(".{e}"))
                });
            let mut candidate = name.clone();
            let mut n = 2;
            while !used.insert(candidate.to_lowercase()) {
                let tag = format!(" ({n})");
                let mut stem = stem.to_owned();
                while stem.len() + tag.len() + dot.len() > MAX_NAME {
                    stem.pop();
                }
                candidate = format!("{stem}{tag}{dot}");
                n += 1;
            }
            candidate
        })
        .collect()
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
    // receiver.js runs the same vectors in src-tauri/smoke/names.cjs.
    #[test]
    fn cleans_names_to_one_safe_portable_file_name() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../tests/fixtures/filenames.json")).unwrap();
        assert!(cases.len() > 20);
        for case in cases {
            let expected = case["expected"].as_str().map(str::to_owned);
            let raw = case["raw"].as_str().unwrap();
            let ext = case["ext"].as_str().unwrap();
            let got = clean_name(raw, ext);
            assert_eq!(got, expected, "{raw:?}");
            if let Some(name) = got {
                assert!(safe_component(&name) && name.len() <= MAX_NAME, "{name:?}");
                assert_eq!(clean_name(&name, ext), Some(name), "must be idempotent");
            }
        }
    }
    #[test]
    fn duplicate_and_missing_names_never_collide() {
        let names = unique_names([
            (Some("Report.pdf".to_owned()), "pdf"),
            (Some("report.PDF".to_owned()), "pdf"),
            (None, "pdf"),
            (Some("QuickDrop-3.pdf".to_owned()), "pdf"),
            (Some("Report.pdf".to_owned()), "pdf"),
        ]);
        assert_eq!(
            names,
            [
                "Report.pdf",
                "report (2).PDF",
                "QuickDrop-3.pdf",
                "QuickDrop-3 (2).pdf",
                "Report (3).pdf"
            ]
        );
        let long = format!("{}.txt", "a".repeat(MAX_NAME - 4));
        let names = unique_names([(Some(long.clone()), "txt"), (Some(long), "txt")]);
        assert!(names.iter().all(|n| n.len() <= MAX_NAME));
        assert_ne!(names[0], names[1]);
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
