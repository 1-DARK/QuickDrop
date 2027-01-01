use super::*;

async fn listener(current: &Current) -> (Shared, Ticket, String) {
    let ticket = start_session(current, None, Ipv4Addr::LOCALHOST, false)
        .await
        .unwrap();
    assert!(ticket.code.is_empty());
    let state = current.0.lock().unwrap().clone().unwrap();
    let token = state.lock().unwrap().token.clone().unwrap();
    (state, ticket, token)
}

fn message(token: &str, kind: u8, data: &[u8]) -> Vec<u8> {
    [&[0x21], token.as_bytes(), &[kind], data].concat()
}

#[test]
fn single_use_authenticated_receipt_and_review_expiry() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        let client = reqwest::Client::new();
        for endpoint in ["claim", "receipt"] {
            assert_eq!(
                client
                    .post(format!("{}/{endpoint}", ticket.url))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404
            );
        }
        let (phone, packet) =
            channel::test_request(&ticket.public_key, &message(&token, 1, b"from mobile"));
        let mut altered = packet.clone();
        altered[80] ^= 1;
        assert_eq!(accept(&state, &altered), Err(StatusCode::BAD_REQUEST));
        assert_eq!(
            accept(&state, &channel::test_claim(&ticket.public_key, &token).1),
            Err(StatusCode::BAD_REQUEST)
        );
        let proof = accept(&state, &packet).unwrap();
        let ack = channel::test_open(&phone, &proof).unwrap();
        assert_eq!(ack[0], 0x22);
        assert_eq!(&ack[1..], &packet[32..56]);
        assert_eq!(accept(&state, &packet), Err(StatusCode::GONE));
        let mut t = state.lock().unwrap();
        assert_eq!(t.status, "received");
        assert!(t.sender.is_none() && t.token.is_none());
        assert_eq!(t.claim(&token), Err(StatusCode::GONE));
        assert_eq!(pending(&mut t).unwrap().bytes, b"from mobile");
        t.end = Instant::now();
        assert!(pending(&mut t).is_err());
        assert!(t.payload.is_none());
    });
}

#[test]
fn oversized_body_is_not_accepted_or_counted_as_an_attempt() {
    use tower::ServiceExt;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let (state, _, _) = listener(&current).await;
        let app = router("/test").with_state(state.clone());
        let request = axum::http::Request::post("/test/upload")
            .body(axum::body::Body::from(vec![0; MAX_PACKET + 1]))
            .unwrap();
        assert_eq!(
            app.oneshot(request).await.unwrap().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        let t = state.lock().unwrap();
        assert_eq!(t.attempts, 2);
        assert_eq!(t.status, "listening");
    });
}

#[test]
fn rejects_wrong_keys_invalid_batches_cancellation_and_timeout() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        for (kind, data) in [
            (1, vec![0xff]),
            (1, vec![b'a'; 16001]),
            (2, b"invalid".to_vec()),
            (3, vec![1]),
        ] {
            let packet = channel::test_request(&ticket.public_key, &message(&token, kind, &data)).1;
            assert_eq!(
                accept(&state, &packet),
                Err(StatusCode::UNPROCESSABLE_ENTITY)
            );
        }
        for expected in [StatusCode::FORBIDDEN, StatusCode::GONE] {
            let wrong =
                channel::test_request(&ticket.public_key, &message(&"x".repeat(32), 1, b"hello")).1;
            assert_eq!(accept(&state, &wrong), Err(expected));
        }
        assert_eq!(state.lock().unwrap().status, "locked");
        for cancel in [true, false] {
            let (state, ticket, token) = listener(&current).await;
            let valid = channel::test_request(&ticket.public_key, &message(&token, 1, b"hello")).1;
            if cancel {
                state.lock().unwrap().finish("cancelled")
            } else {
                state.lock().unwrap().end = Instant::now()
            }
            assert_eq!(accept(&state, &valid), Err(StatusCode::GONE));
            assert!(state.lock().unwrap().payload.is_none());
        }
    });
}

#[test]
fn partial_upload_is_private_and_discarded_on_cancel_or_expiry() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        for cancel in [true, false] {
            let (state, ticket, token) = listener(&current).await;
            let frame = [0, 0, 0, 2, 0, 0, 0, 0, 6, 0, 0, 0, 1, b'x'];
            let part = message(&token, 3, &frame);
            let (phone, packet) = channel::test_request(&ticket.public_key, &part);
            let proof = accept(&state, &packet).unwrap();
            assert_eq!(
                &channel::test_open(&phone, &proof).unwrap()[1..],
                &packet[32..56]
            );
            let other = channel::test_request(&ticket.public_key, &part).1;
            assert_eq!(accept(&state, &other), Err(StatusCode::CONFLICT));
            let mut t = state.lock().unwrap();
            assert_eq!(t.upload.as_ref().unwrap().offset, 1);
            assert!(pending(&mut t).is_err());
            if cancel {
                t.finish("cancelled");
            } else {
                t.end = Instant::now();
                t.expire();
            }
            assert!(t.upload.is_none() && t.large.is_none() && t.sender.is_none());
            drop(t);
            assert_eq!(accept(&state, &packet), Err(StatusCode::GONE));
        }
    });
}

#[test]
fn phone_folder_is_saved_as_one_archive_and_never_extracted() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let root = tempfile::tempdir().unwrap();
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        let record = b"project/sub/file.txt\0hello";
        let size = (record.len() as u32).to_be_bytes();
        let batch = [&size[..], &[0; 4], &[32], &size, record].concat();
        let packet = channel::test_request(&ticket.public_key, &message(&token, 3, &batch)).1;
        accept(&state, &packet).unwrap();
        let mut t = state.lock().unwrap();
        let folder = save_pending(root.path(), &mut t).unwrap();
        assert_eq!(folder.read_dir().unwrap().count(), 1);
        let archive = fs::File::open(folder.join("QuickDrop-1.zip")).unwrap();
        let mut zip = zip::ZipArchive::new(archive).unwrap();
        assert_eq!(
            zip.by_index(0).unwrap().name().unwrap(),
            "project/sub/file.txt"
        );
    });
}

#[test]
fn sanitized_files_require_explicit_save_and_never_overwrite() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let root = tempfile::tempdir().unwrap();
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        let png = include_bytes!("../../tests/fixtures/alpha.png");
        let pdf = b"%PDF-1.7\n%%EOF";
        let batch = [
            &[1u8][..],
            &(png.len() as u32).to_be_bytes(),
            png,
            &[5],
            &(pdf.len() as u32).to_be_bytes(),
            pdf,
        ]
        .concat();
        let packet = channel::test_request(&ticket.public_key, &message(&token, 2, &batch)).1;
        accept(&state, &packet).unwrap();
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
        let mut t = state.lock().unwrap();
        let payload = pending(&mut t).unwrap();
        let folder = save_to(root.path(), payload).unwrap();
        assert_eq!(
            fs::read(folder.join("QuickDrop-1.png")).unwrap(),
            Payload::photo(png).unwrap().bytes
        );
        assert_eq!(fs::read(folder.join("QuickDrop-2.pdf")).unwrap(), pdf);
        assert_ne!(folder, save_to(root.path(), payload).unwrap());
        t.finish("saved");
        assert!(pending(&mut t).is_err());
    });
}

#[test]
#[ignore = "Opens a one-shot private LAN listener and sends generated files using Chrome"]
fn lan_upload_browser() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let ticket = start_session(&current, None, address().unwrap(), false)
            .await
            .unwrap();
        let state = current.0.lock().unwrap().clone().unwrap();
        let token = state.lock().unwrap().token.clone().unwrap();
        assert!(ticket.url.contains("#send.lan."));
        let status = std::process::Command::new("node")
            .arg("smoke/lan.cjs")
            .env("SAMPLE_QR", format!("{}.{token}", ticket.url))
            .status()
            .unwrap();
        assert!(status.success());
        let mut t = state.lock().unwrap();
        let items = entries(pending(&mut t).unwrap()).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "png");
        assert_eq!(items[1], ("txt", b"QuickDrop private sample".as_slice()));
    });
}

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
fn phone_names_are_opt_in_cleaned_unique_and_saved_without_overwriting() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let root = tempfile::tempdir().unwrap();
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        let phone = channel::Sender::new();
        let pdf = b"%PDF-1.7\n%%EOF";
        let files = [
            ("Trip itinerary.pdf", 5u8),
            ("..\\trip ITINERARY.pdf", 5),
            ("notes.exe", 6),
        ];
        let contents = [pdf.as_slice(), pdf.as_slice(), b"plain text"];
        let records: Vec<Vec<u8>> = files
            .iter()
            .zip(contents)
            .map(|((name, _), data)| [name.as_bytes(), b"\0", data].concat())
            .collect();
        let total: usize = records.iter().map(Vec::len).sum();
        let mut offset = 0;
        for (i, ((_, kind), record)) in files.iter().zip(&records).enumerate() {
            let body = frame(total, offset, kind | files::NAMED, record.len(), record);
            let packet =
                channel::test_request_from(&phone, &ticket.public_key, &message(&token, 3, &body))
                    .1;
            accept(&state, &packet).unwrap();
            offset += record.len();
            assert_eq!(
                state.lock().unwrap().status,
                if i == 2 { "received" } else { "listening" }
            );
        }
        let mut t = state.lock().unwrap();
        assert_eq!(
            t.large.as_ref().unwrap().names(),
            ["Trip itinerary.pdf", "trip ITINERARY (2).pdf", "notes.txt"]
        );
        let folder = save_pending(root.path(), &mut t).unwrap();
        assert_eq!(fs::read(folder.join("Trip itinerary.pdf")).unwrap(), pdf);
        assert_eq!(
            fs::read(folder.join("trip ITINERARY (2).pdf")).unwrap(),
            pdf
        );
        assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"plain text");
        assert_eq!(folder.read_dir().unwrap().count(), 3);
        assert!(folder
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("QuickDrop-"));
    });
}

#[test]
fn a_phone_that_does_not_opt_in_keeps_generic_names() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let root = tempfile::tempdir().unwrap();
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        // Without the flag the desktop never looks for a name, so even text that
        // looks like one is rejected as binary, not interpreted.
        let unflagged = frame(24, 0, 6, 24, b"Private name.txt\0secret");
        let rejected = channel::test_request(&ticket.public_key, &message(&token, 3, &unflagged)).1;
        assert_eq!(
            accept(&state, &rejected),
            Err(StatusCode::UNPROCESSABLE_ENTITY)
        );
        let plain = frame(8, 0, 6, 8, b"opt out ");
        let packet = channel::test_request(&ticket.public_key, &message(&token, 3, &plain)).1;
        accept(&state, &packet).unwrap();
        let mut t = state.lock().unwrap();
        let names = t.large.as_ref().unwrap().names();
        assert_eq!(names, ["QuickDrop-1.txt"]);
        let folder = save_pending(root.path(), &mut t).unwrap();
        assert_eq!(
            fs::read(folder.join("QuickDrop-1.txt")).unwrap(),
            b"opt out "
        );
    });
}

#[test]
fn named_phone_folder_archive_is_named_after_its_folder() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let root = tempfile::tempdir().unwrap();
        let current = Current::default();
        let (state, ticket, token) = listener(&current).await;
        let record = b"Travel photos/beach.txt\0hello";
        let batch = frame(record.len(), 0, 32 | files::NAMED, record.len(), record);
        let packet = channel::test_request(&ticket.public_key, &message(&token, 3, &batch)).1;
        accept(&state, &packet).unwrap();
        let mut t = state.lock().unwrap();
        let folder = save_pending(root.path(), &mut t).unwrap();
        assert!(folder.join("Travel photos.zip").is_file());
    });
}
