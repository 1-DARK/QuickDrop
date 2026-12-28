//! Build a sharing copy from image data, not the original metadata. Keep the
//! compressed pixels (including animation frames) intact and never fall back to
//! sending the original if a container cannot be safely traversed.
use super::Payload;

const MAX_BYTES: usize = 10 * 1024 * 1024;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

impl Payload {
    pub(super) fn photo(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("Choose a photo up to 10 MiB.".into());
        }
        let (mime, clean) = if bytes.starts_with(PNG) {
            ("image/png", png(bytes))
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            ("image/jpeg", jpeg(bytes))
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            ("image/webp", webp(bytes))
        } else {
            return Err("Choose a JPEG, PNG or WebP photo.".into());
        };
        let bytes = clean.ok_or("Couldn’t remove metadata. Choose another photo.")?;
        Ok(Self { mime, bytes })
    }
}

// Rebuild only a non-default display orientation. Never copy an EXIF directory,
// follow GPS/thumbnail pointers, or carry over any padding from the source.
fn display_exif(data: &[u8]) -> Option<[u8; 26]> {
    let tiff = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = if little {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    let long = if little {
        u32::from_le_bytes
    } else {
        u32::from_be_bytes
    };
    let offset = long(tiff.get(4..8)?.try_into().ok()?) as usize;
    let dir = tiff.get(offset..)?;
    let count = short(dir.get(..2)?.try_into().ok()?) as usize;
    for tag in dir[2..].as_chunks::<12>().0.iter().take(count) {
        if short([tag[0], tag[1]]) == 0x112
            && short([tag[2], tag[3]]) == 3
            && long(tag[4..8].try_into().ok()?) == 1
        {
            let value = short([tag[8], tag[9]]);
            if (2..=8).contains(&value) {
                let mut clean = [0; 26];
                clean[..18].copy_from_slice(b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0");
                clean[18] = value as u8;
                return Some(clean);
            }
        }
    }
    None
}

fn jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = bytes[..2].to_vec();
    let mut pos = 2;
    let mut scanned = false;
    loop {
        if *bytes.get(pos)? != 0xff {
            return None;
        }
        while *bytes.get(pos)? == 0xff {
            pos += 1;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xd9 {
            out.extend_from_slice(b"\xff\xd9");
            return scanned.then_some(out);
        }
        let len = u16::from_be_bytes(bytes.get(pos..pos + 2)?.try_into().ok()?) as usize;
        let body = bytes.get(pos + 2..pos + len)?;
        match marker {
            0xe1 if body.starts_with(b"Exif\0\0") => {
                if let Some(exif) = display_exif(body) {
                    out.extend_from_slice(b"\xff\xe1\0\x22Exif\0\0");
                    out.extend_from_slice(&exif);
                }
            }
            // Adobe's fixed-length color transform is needed for CMYK JPEGs.
            0xee if body.len() == 12 && body.starts_with(b"Adobe") => {
                out.extend_from_slice(&bytes[pos - 2..pos + len])
            }
            0xe0..=0xef | 0xfe => (),
            0xc0..=0xcf | 0xda..=0xdf => out.extend_from_slice(&bytes[pos - 2..pos + len]),
            _ => return None,
        }
        pos += len;
        if marker == 0xda {
            // Progressive JPEGs can have metadata between scans. Skip only
            // stuffed FF bytes and restart markers within the compressed data.
            scanned = true;
            let start = pos;
            loop {
                pos += bytes.get(pos..)?.iter().position(|&b| b == 0xff)?;
                if !matches!(bytes.get(pos + 1)?, 0 | 0xd0..=0xd7) {
                    break;
                }
                pos += 2;
            }
            out.extend_from_slice(&bytes[start..pos]);
        }
    }
}

fn png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut out = PNG.to_vec();
    let mut rest = &bytes[PNG.len()..];
    let mut pixels = false;
    loop {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let (chunk, next) = rest.split_at_checked(len.checked_add(12)?)?;
        let kind = &chunk[4..8];
        if (out.len() == PNG.len()) != (kind == b"IHDR") {
            return None;
        }
        match kind {
            b"IHDR" if len == 13 => out.extend_from_slice(chunk),
            b"IDAT" => {
                pixels |= len > 0;
                out.extend_from_slice(chunk);
            }
            b"IEND" if len == 0 && pixels => {
                out.extend_from_slice(chunk);
                return Some(out);
            }
            b"PLTE" | b"tRNS" | b"gAMA" | b"cHRM" | b"sRGB" | b"acTL" | b"fcTL" | b"fdAT" => {
                out.extend_from_slice(chunk)
            }
            b"eXIf" => {
                if let Some(exif) = display_exif(&chunk[8..8 + len]) {
                    out.extend_from_slice(&26u32.to_be_bytes());
                    let start = out.len();
                    out.extend_from_slice(kind);
                    out.extend_from_slice(&exif);
                    out.extend_from_slice(&crc32fast::hash(&out[start..]).to_be_bytes());
                }
            }
            _ if kind[0].is_ascii_lowercase() => (), // Drop text, timestamps and private chunks.
            _ => return None,
        }
        rest = next;
    }
}

// RIFF chunk sizes exclude both the header and the optional alignment byte.
fn riff_chunk(rest: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let size = u32::from_le_bytes(rest.get(4..8)?.try_into().ok()?) as usize;
    let (chunk, next) = rest.split_at_checked(size.checked_add(8 + size % 2)?)?;
    Some((chunk, &chunk[8..8 + size], next))
}

fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let mut rest = bytes.get(8..)?.get(4..size)?;
    let mut out = bytes[..12].to_vec();
    let mut pixels = false;
    let mut orientation = None;
    while !rest.is_empty() {
        let (chunk, data, next) = riff_chunk(rest)?;
        match &chunk[..4] {
            b"VP8X" if data.len() == 10 && out.len() == 12 => {
                out.extend_from_slice(chunk);
                out[20] &= 0x12; // Only alpha and animation flags survive.
            }
            b"VP8X" => return None,
            b"VP8 " | b"VP8L" => {
                pixels |= !data.is_empty();
                out.extend_from_slice(chunk);
            }
            b"ANMF" => {
                // Frames can have their own optional chunks after the image data.
                let start = out.len();
                out.extend_from_slice(chunk.get(..24)?);
                let mut frame = data.get(16..)?;
                while !frame.is_empty() {
                    let (part, body, tail) = riff_chunk(frame)?;
                    match &part[..4] {
                        b"VP8 " | b"VP8L" => {
                            pixels |= !body.is_empty();
                            out.extend_from_slice(part);
                        }
                        b"ALPH" => out.extend_from_slice(part),
                        _ => (),
                    }
                    frame = tail;
                }
                let size = (out.len() - start - 8) as u32;
                out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
            }
            b"ALPH" | b"ANIM" => out.extend_from_slice(chunk),
            b"EXIF" => orientation = display_exif(data),
            _ => (),
        }
        rest = next;
    }
    if let Some(exif) = orientation.filter(|_| out[12..].starts_with(b"VP8X")) {
        out[20] |= 0x08;
        out.extend_from_slice(b"EXIF\x1a\0\0\0");
        out.extend_from_slice(&exif);
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    pixels.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic 37x21 Pillow images: GPS IFD, camera, timestamp, comments,
    // orientation 6, transparency, progressive scans and mirrored second frames.
    #[test]
    fn real_containers_preserve_pixels_and_only_keep_display_orientation() {
        for source in [
            include_bytes!("../tests/fixtures/baseline.jpg").as_slice(),
            include_bytes!("../tests/fixtures/progressive.jpg"),
            include_bytes!("../tests/fixtures/alpha.png"),
            include_bytes!("../tests/fixtures/moving.png"),
            include_bytes!("../tests/fixtures/lossless.webp"),
            include_bytes!("../tests/fixtures/moving.webp"),
        ] {
            let clean = Payload::photo(source).unwrap();
            assert!(source.windows(14).any(|s| s == b"Private Camera"));
            for marker in [
                b"Private Camera".as_slice(),
                b"Hidden comment",
                b"2020:02:01",
                b"\x88\x25\0\x04",
            ] {
                assert!(!clean.bytes.windows(marker.len()).any(|s| s == marker));
            }
            let mut decoder = image::ImageReader::new(std::io::Cursor::new(&clean.bytes))
                .with_guessed_format()
                .unwrap()
                .into_decoder()
                .unwrap();
            use image::ImageDecoder;
            let exif = decoder.exif_metadata().unwrap().unwrap();
            let orientation = display_exif(&exif).unwrap();
            assert_eq!(orientation[18], 6);
            assert_eq!(exif.strip_prefix(b"Exif\0\0").unwrap_or(&exif), orientation);
            assert_eq!(
                image::load_from_memory(source).unwrap(),
                image::load_from_memory(&clean.bytes).unwrap()
            );
            assert_eq!(Payload::photo(&clean.bytes).unwrap(), clean);
            for cut in [0, 8, 12, source.len() / 2, source.len() - 1] {
                assert!(Payload::photo(&source[..cut]).is_err());
            }
        }
    }

    #[test]
    fn animation_preserves_every_frame_and_delay() {
        use image::{
            codecs::{png::PngDecoder, webp::WebPDecoder},
            AnimationDecoder,
        };
        fn frames(bytes: &[u8]) -> Vec<(image::Delay, image::RgbaImage)> {
            let reader = std::io::Cursor::new(bytes);
            let frames = if bytes.starts_with(PNG) {
                PngDecoder::new(reader)
                    .unwrap()
                    .apng()
                    .unwrap()
                    .into_frames()
            } else {
                WebPDecoder::new(reader).unwrap().into_frames()
            };
            frames
                .map(|frame| {
                    let frame = frame.unwrap();
                    (frame.delay(), frame.into_buffer())
                })
                .collect()
        }
        for source in [
            include_bytes!("../tests/fixtures/moving.png").as_slice(),
            include_bytes!("../tests/fixtures/moving.webp"),
        ] {
            let original = frames(source);
            assert_eq!(original.len(), 2);
            assert_eq!(original, frames(&Payload::photo(source).unwrap().bytes));
        }
    }

    #[test]
    fn jpeg_keeps_only_orientation_and_scan_data() {
        // Big-endian orientation 6, GPS pointer and private bytes.
        let exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x02\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\x88\x25\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0GPS";
        let mut jpeg = b"\xff\xd8\xff\xe1".to_vec();
        jpeg.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        jpeg.extend_from_slice(exif);
        let scan = b"\xff\xda\0\x08\x01\x01\0\0\x3f\0\x11\xff\0\x22\xff\xd0\x33";
        jpeg.extend_from_slice(scan);
        jpeg.extend_from_slice(b"\xff\xfe\0\x05GPS\xff\xed\0\x06IPTC\xff\xe1\0\x05XMP");
        jpeg.extend_from_slice(scan);
        jpeg.extend_from_slice(b"\xff\xd9private trailer");
        let photo = Payload::photo(&jpeg).unwrap();
        assert_eq!(photo.mime, "image/jpeg");
        assert_eq!(&photo.bytes[..12], b"\xff\xd8\xff\xe1\0\x22Exif\0\0");
        assert_eq!(photo.bytes[30], 6);
        assert_eq!(
            &photo.bytes[38..],
            [scan.as_slice(), scan, b"\xff\xd9"].concat()
        );
        assert_eq!(Payload::photo(&photo.bytes).unwrap(), photo);
    }

    #[test]
    fn png_drops_text_exif_and_trailer_without_recompressing() {
        let original = include_bytes!("../icons/icon.png");
        let mut png = original[..33].to_vec();
        for kind in [b"eXIf", b"tEXt", b"zTXt", b"iTXt", b"tIME"] {
            png.extend_from_slice(&7u32.to_be_bytes());
            let start = png.len();
            png.extend_from_slice(kind);
            png.extend_from_slice(b"GPS\0abc");
            png.extend_from_slice(&crc32fast::hash(&png[start..]).to_be_bytes());
        }
        png.extend_from_slice(&original[33..]);
        png.extend_from_slice(b"private trailer");
        assert_eq!(Payload::photo(&png).unwrap().bytes, original);
    }

    #[test]
    fn webp_updates_flags_size_and_removes_private_chunks() {
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x3c\0\0\0\0\0\0\0\0\0".to_vec();
        webp.extend_from_slice(b"ICCP\x03\0\0\0abc\0VP8L\x05\0\0\0\x2f\0\0\0\0\0");
        webp.extend_from_slice(b"EXIF\x03\0\0\0GPS\0XMP \x03\0\0\0GPS\0");
        let size = (webp.len() - 8) as u32;
        webp[4..8].copy_from_slice(&size.to_le_bytes());
        let photo = Payload::photo(&webp).unwrap();
        assert_eq!(photo.mime, "image/webp");
        assert_eq!(&photo.bytes[4..8], &36u32.to_le_bytes());
        assert_eq!(photo.bytes[20], 0x10);
        assert_eq!(&photo.bytes[30..], b"VP8L\x05\0\0\0\x2f\0\0\0\0\0");
    }

    #[test]
    fn truncated_containers_never_fall_back_to_original() {
        for bytes in [
            b"\xff\xd8\xff\xe1\0\x01GPS".as_slice(),
            b"\xff\xd8\xff\xda\0\x02GPS",
            b"RIFF\x0c\0\0\0WEBPEXIF\xff\xff\xff\xff",
            &include_bytes!("../icons/icon.png")[..50],
        ] {
            assert!(Payload::photo(bytes).is_err());
        }
    }
}
