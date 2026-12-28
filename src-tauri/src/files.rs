//! Flat, bounded batches: one type byte, u32 big-endian length, then bytes.
//! Never accept a path or transmit a source filename. No document extraction.
use super::Payload;
use zeroize::Zeroizing;

const MAX: usize = 10 * 1024 * 1024;
const LIMIT: usize = 10;
pub const BATCH: &str = "application/x-quickdrop-files";

pub fn prepare(mut input: &[u8]) -> Result<Payload, String> {
    const BAD: &str = "Choose 1–10 supported files, up to 10 MiB total.";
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
            5 if data.starts_with(b"%PDF-") => (5, data),
            kind @ 6..=8 if !data.contains(&0) && std::str::from_utf8(data).is_ok() => (kind, data),
            kind @ 9..=11 if data.starts_with(b"PK\x03\x04") => (kind, data),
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
    fn rejects_invalid_or_oversized_batches_atomically() {
        for bytes in [
            vec![],
            vec![1, 0],
            vec![5, 0, 0, 0, 8, 0],
            item(6, b""),
            item(6, b"ok").repeat(11),
            item(5, b"not a PDF"),
            item(7, b"\0"),
            item(9, b"MZ"),
            item(255, b"test"),
            [item(6, b"ok"), item(1, b"broken")].concat(),
            item(6, &vec![b'a'; MAX + 1]),
        ] {
            assert!(prepare(&bytes).is_err());
        }
        assert!(prepare(&item(6, b"a").repeat(10)).is_ok());
    }
}
