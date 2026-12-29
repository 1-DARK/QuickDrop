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
        let manifest = encrypted_claim(&shared, &claim).unwrap();
        let opened = channel::test_open(&key, &manifest).unwrap();
        assert_eq!(&opened[..2], &[0x16, 19]);
        assert_eq!(&opened[2..], &(total as u32).to_be_bytes());
        assert!(encrypted_claim(&shared, &claim).is_err());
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
