use super::*;

fn frame(total: usize, offset: usize, kind: u8, size: usize, data: &[u8]) -> Vec<u8> {
    [
        &(total as u32).to_be_bytes()[..],
        &(offset as u32).to_be_bytes(),
        &[kind],
        &(size as u32).to_be_bytes(),
        data,
    ]
    .concat()
}

#[test]
fn limits_order_and_expiry_are_enforced_before_publication() {
    assert_eq!(TTL, Duration::from_secs(15 * 60));
    for (kind, mb) in [
        (1, 50),
        (5, 100),
        (6, 25),
        (12, 50),
        (18, 500),
        (19, 1000),
        (25, 100),
        (32, 1000),
    ] {
        let limit = mb * 1_000_000;
        let mut s = Stage::new([0; 32], false);
        assert_eq!(
            s.push(&frame(limit + 1, 0, kind, limit + 1, &[])),
            Err(SIZE)
        );
        // At the boundary only the missing slice is rejected.
        assert_eq!(s.push(&frame(limit, 0, kind, limit, &[])), Err(BAD));
    }
    let mut remote = Stage::new([0; 32], true);
    assert_eq!(remote.push(&frame(INTERNET + 1, 0, 6, 1, b"a")), Err(SIZE));
    assert_eq!(remote.push(&frame(INTERNET, 0, 6, 1, b"a")), Ok(false));
    assert_eq!(remote.push(&frame(INTERNET, 0, 6, 1, b"a")), Err(BAD));
    assert_eq!(remote.push(&frame(INTERNET, 2, 6, 1, b"a")), Err(BAD));
    assert_eq!(remote.push(&frame(2, 1, 6, 1, b"a")), Err(BAD));
    remote.started -= TTL;
    assert_eq!(remote.push(&frame(INTERNET, 1, 6, 1, b"a")), Err(BAD));
    assert!(remote.finish().is_err());
    for count in [50, 51] {
        let mut stage = Stage::new([0; 32], false);
        for i in 0..50 {
            assert_eq!(stage.push(&frame(count, i, 6, 1, b"x")), Ok(i + 1 == count));
        }
        if count == 50 {
            assert_eq!(stage.finish().unwrap().files.len(), 50)
        } else {
            assert_eq!(stage.push(&frame(count, 50, 6, 1, b"x")), Err(BAD))
        }
    }
}

#[test]
fn streamed_folder_preserves_subdirectories_and_rejects_unsafe_names() {
    let a = b"project/sub/file.txt\0hello";
    let b = b"project/other\0world";
    let total = a.len() + b.len();
    let mut stage = Stage::new([0; 32], false);
    assert!(!stage.push(&frame(total, 0, 32, a.len(), a)).unwrap());
    assert!(stage.push(&frame(total, a.len(), 32, b.len(), b)).unwrap());
    let mut file = stage.finish().unwrap().files.remove(0);
    let mut zip = vec![];
    while let Some(block) = file.read_block().unwrap() {
        zip.extend_from_slice(&block[4..]);
    }
    let mut archive = zip::ZipArchive::new(io::Cursor::new(zip)).unwrap();
    assert_eq!(archive.len(), 2);
    let mut text = String::new();
    archive
        .by_name("project/sub/file.txt")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "hello");
    for path in [
        "../file",
        "/tmp/file",
        "root/../file",
        "root/./file",
        "root/c:note",
        "root/CON.txt",
        "root/a\\b",
        "root//file",
        "root/",
    ] {
        let data = format!("{path}\0abc");
        let mut s = Stage::new([0; 32], false);
        assert_eq!(
            s.push(&frame(data.len(), 0, 32, data.len(), data.as_bytes())),
            Err(FOLDER)
        );
    }
}

fn run_download(total: usize) {
    let mut stage = Stage::new([0; 32], false);
    let mut offset = 0;
    while offset < total {
        let mut data = vec![(offset / CHUNK) as u8; CHUNK.min(total - offset)];
        if offset == 0 {
            data[..12].copy_from_slice(b"....ftypisom")
        }
        let end = offset + data.len();
        assert_eq!(
            stage.push(&frame(total, offset, 19, total, &data)),
            Ok(end == total)
        );
        offset = end;
    }
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let state = Current::default();
        let marker = Payload {
            mime: files::BATCH,
            bytes: vec![],
        };
        let ticket = start_with_batch(
            &state,
            Some(marker),
            Ipv4Addr::LOCALHOST,
            false,
            Some(stage.finish().unwrap()),
            None,
        )
        .await
        .unwrap();
        let shared = state.0.lock().unwrap().as_ref().unwrap().clone();
        let (key, claim) = channel::test_claim(&ticket.public_key, &ticket.code);
        let manifest = encrypted_claim(&shared, &claim, false).unwrap();
        let opened = channel::test_open(&key, &manifest).unwrap();
        assert_eq!(&opened[..2], &[0x16, 19]);
        assert_eq!(&opened[2..], &(total as u32).to_be_bytes());
        assert!(encrypted_claim(&shared, &claim, false).is_err());
        let mut done = 0;
        while done < total {
            let mut query = vec![0x17];
            query.extend_from_slice(&(done as u32).to_be_bytes());
            let request = channel::seal(&key, &query).unwrap();
            let mut t = shared.lock().unwrap();
            let response = next(&mut t, &request).unwrap();
            assert!(next(&mut t, &request).is_err());
            let clear = channel::test_open(&key, &response).unwrap();
            assert_eq!(clear[0], 0x18);
            assert_eq!(&clear[1..5], &query[1..]);
            let bytes = &clear[37..];
            assert_eq!(bytes.len(), CHUNK.min(total - done));
            if done == 0 {
                assert_eq!(&bytes[..12], b"....ftypisom")
            }
            let from = if done == 0 { 12 } else { 0 };
            assert!(bytes[from..].iter().all(|b| *b == (done / CHUNK) as u8));
            done += bytes.len();
            if done == total {
                assert_eq!(&clear[5..37], t.receipt.as_ref().unwrap().as_slice());
                assert!(t.large.is_none() && t.download.is_none());
            } else {
                assert_eq!(&clear[5..37], &[0; 32]);
            }
        }
    });
}

#[test]
fn multiple_blocks_only_release_receipt_at_end() {
    run_download(CHUNK + 13)
}

#[test]
#[ignore = "Stages 1 GB of encrypted temporary data for a full-size local round trip"]
fn gigabyte_round_trip() {
    run_download(WIFI)
}

fn push_named(
    stage: &mut Stage,
    total: usize,
    offset: usize,
    kind: u8,
    name: &str,
    data: &[u8],
) -> Result<bool, &'static str> {
    let body = [name.as_bytes(), b"\0", data].concat();
    stage.push(&frame(
        total,
        offset,
        kind | files::NAMED,
        body.len(),
        &body,
    ))
}

#[test]
fn names_are_opt_in_cleaned_unique_and_only_in_the_requested_manifest() {
    let pdf = b"%PDF-1.7\n%%EOF";
    let png = include_bytes!("../../tests/fixtures/alpha.png");
    let names = [
        "Trip itinerary.pdf",
        "..\\..\\trip itinerary.PDF",
        "plain.pdf",
    ];
    let total = names.iter().map(|n| n.len() + 1 + pdf.len()).sum::<usize>()
        + "pic.jpeg".len()
        + 1
        + png.len();
    let mut stage = Stage::new([0; 32], false);
    let mut offset = 0;
    for name in names {
        push_named(&mut stage, total, offset, 5, name, pdf).unwrap();
        offset += name.len() + 1 + pdf.len();
    }
    // A named photo keeps the type of its content, not of its claimed extension.
    assert!(push_named(&mut stage, total, offset, 1, "pic.jpeg", png).unwrap());
    let batch = stage.finish().unwrap();
    assert_eq!(
        batch.size(),
        3 * pdf.len() + Payload::photo(png).unwrap().bytes.len()
    );
    assert_eq!(
        batch.names(),
        [
            "Trip itinerary.pdf",
            "trip itinerary (2).PDF",
            "plain.pdf",
            "pic.png"
        ]
    );
    // Older receivers, and receivers that did not ask, get the original manifest.
    let legacy = batch.manifest(false);
    assert_eq!(legacy[0], 0x16);
    assert_eq!(legacy.len(), 1 + 4 * 5);
    let named = batch.manifest(true);
    assert_eq!(named[0], 0x19);
    let first = &named[1..];
    assert_eq!(first[0], 5);
    assert_eq!(&first[1..5], &(pdf.len() as u32).to_be_bytes());
    assert_eq!(first[5] as usize, "Trip itinerary.pdf".len());
    assert_eq!(&first[6..6 + first[5] as usize], b"Trip itinerary.pdf");
}

#[test]
fn unnamed_batches_never_emit_the_named_manifest() {
    let mut stage = Stage::new([0; 32], false);
    assert!(stage.push(&frame(4, 0, 6, 4, b"text")).unwrap());
    let batch = stage.finish().unwrap();
    assert!(!batch.has_names());
    assert_eq!(
        batch.manifest(true),
        [vec![0x16, 6], 4u32.to_be_bytes().to_vec()].concat()
    );
    assert_eq!(batch.names(), ["QuickDrop-1.txt"]);
}

#[test]
fn malformed_or_oversized_names_are_rejected_before_staging() {
    let mut stage = Stage::new([0; 32], false);
    // No terminator, invalid UTF-8, no content, an invalid base type and a name-only file.
    for (kind, body) in [
        (6u8 | files::NAMED, b"no terminator".to_vec()),
        (6 | files::NAMED, b"bad\xff\0text".to_vec()),
        (6 | files::NAMED, b"name.txt\0".to_vec()),
        (files::NAMED, b"x\0y".to_vec()),
        (0x40 | files::NAMED, b"x\0y".to_vec()),
    ] {
        assert!(stage
            .push(&frame(body.len(), 0, kind, body.len(), &body))
            .is_err());
    }
    let long = "a".repeat(files::MAX_RAW_NAME + 1);
    let body = [long.as_bytes(), b"\0x"].concat();
    assert!(stage
        .push(&frame(body.len(), 0, 6 | files::NAMED, body.len(), &body))
        .is_err());
    // A file at its limit with a name is still bounded by the content limit.
    let size = 25_000_007;
    let mut stage = Stage::new([0; 32], false);
    let slice = [&b"a.txt\0"[..], &vec![b'x'; CHUNK - 6]].concat();
    assert_eq!(
        stage.push(&frame(size, 0, 6 | files::NAMED, size, &slice)),
        Err(SIZE)
    );
    // Names cannot smuggle a second type: the extension always follows the content.
    let mut stage = Stage::new([0; 32], false);
    assert!(push_named(&mut stage, 19, 0, 6, "not-really.exe", b"text").unwrap());
    assert_eq!(stage.finish().unwrap().names(), ["not-really.txt"]);
}

#[test]
fn named_folders_use_the_folder_name_for_their_archive() {
    let entry = b"Travel photos/day 1/beach.txt\0hello";
    let mut stage = Stage::new([0; 32], false);
    assert!(stage
        .push(&frame(
            entry.len(),
            0,
            32 | files::NAMED,
            entry.len(),
            entry
        ))
        .unwrap());
    let batch = stage.finish().unwrap();
    assert_eq!(batch.names(), ["Travel photos.zip"]);
    let mut stage = Stage::new([0; 32], false);
    assert!(stage
        .push(&frame(entry.len(), 0, 32, entry.len(), entry))
        .unwrap());
    assert_eq!(stage.finish().unwrap().names(), ["QuickDrop-1.zip"]);
}

#[test]
fn named_manifest_is_sent_only_after_the_receiver_asks() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for (asked, marker) in [(false, 0x16), (true, 0x19)] {
            let mut stage = Stage::new([0; 32], false);
            assert!(push_named(&mut stage, 14, 0, 6, "Weekend.txt", b"hi").unwrap());
            let state = Current::default();
            let ticket = start_with_batch(
                &state,
                Some(Payload {
                    mime: files::BATCH,
                    bytes: vec![],
                }),
                Ipv4Addr::LOCALHOST,
                false,
                Some(stage.finish().unwrap()),
                None,
            )
            .await
            .unwrap();
            let shared = state.0.lock().unwrap().as_ref().unwrap().clone();
            let (key, claim) = channel::test_claim(&ticket.public_key, &ticket.code);
            let opened =
                channel::test_open(&key, &encrypted_claim(&shared, &claim, asked).unwrap())
                    .unwrap();
            assert_eq!(opened[0], marker);
            assert_eq!(opened.windows(11).any(|w| w == b"Weekend.txt"), asked);
        }
    });
}
