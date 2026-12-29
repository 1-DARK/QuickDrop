use super::*;
use std::io::Write;

async fn waiting(current: &Current) -> Shared {
    start(current, "sample".into(), Ipv4Addr::LOCALHOST, true)
        .await
        .unwrap();
    current.0.lock().unwrap().as_ref().unwrap().clone()
}

#[test]
fn fresh_address_preserves_otp_and_deadline() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let state = waiting(&current).await;
        let (code, deadline) = {
            let mut t = state.lock().unwrap();
            assert_eq!(t.claim("not a code"), Err(StatusCode::FORBIDDEN));
            (t.code.clone(), t.end)
        };
        let mut calls = 0;
        let result = connect_with_retry(&state, || {
            calls += 1;
            let mut t = state.lock().unwrap();
            assert_eq!(t.claim(&code), Err(StatusCode::GONE));
            std::future::ready(match t.status {
                "connecting" => Err(SetupError::Retry("DNS unavailable")),
                "retrying" => Ok("fresh-address".into()),
                _ => panic!("unexpected setup state"),
            })
        })
        .await
        .unwrap();
        assert_eq!(result, "fresh-address");
        assert_eq!(calls, 2);
        let mut t = state.lock().unwrap();
        assert_eq!(t.attempts, 1);
        assert_eq!(t.end, deadline);
        assert!(t.claim(&code).is_ok());
        assert_eq!(t.claim(&code), Err(StatusCode::GONE));
    });
}

#[test]
fn only_dns_gets_extra_time_and_keeps_the_same_setup() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let state = waiting(&current).await;
        let short = Duration::from_millis(1);
        state.lock().unwrap().status = "retrying";
        let mut grace = Duration::from_secs(1);
        let no_dns_issue = wait_for_setup(&state, std::future::pending(), short, &mut grace).await;
        assert_eq!(no_dns_issue.unwrap_err(), SetupError::Retry(UNREACHABLE));
        assert_eq!(grace, Duration::from_secs(1));

        state.lock().unwrap().status = RESOLVING;
        let mut starts = 0;
        let delayed = async {
            starts += 1;
            tokio::time::sleep(Duration::from_millis(20)).await;
            Ok("same-address".to_owned())
        };
        let ready = wait_for_setup(&state, delayed, short, &mut grace).await;
        assert!(grace.is_zero());
        assert_eq!(ready.unwrap(), "same-address");
        assert_eq!(starts, 1);
        let repeated = wait_for_setup(&state, std::future::pending(), short, &mut grace).await;
        assert_eq!(repeated.unwrap_err(), SetupError::Retry(UNREACHABLE));
        let mut fresh_grace = short;
        let offline = wait_for_setup(&state, std::future::pending(), short, &mut fresh_grace).await;
        assert_eq!(offline.unwrap_err(), SetupError::Retry(DNS_FAILED));
    });
}

#[test]
fn throttling_stops_setup_without_another_tunnel() {
    assert!(rate_limited(
        "quick tunnel provisioning failed with status 429"
    ));
    assert!(rate_limited("ERR quick tunnel request status_code=429"));
    assert!(rate_limited("HTTP 429 Too Many Requests"));
    assert!(!rate_limited("address generated in 429 ms"));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let state = waiting(&current).await;
        let mut calls = 0;
        let result = connect_with_retry(&state, || {
            calls += 1;
            std::future::ready(Err(SetupError::RateLimited))
        })
        .await;
        assert_eq!(result.unwrap_err(), LIMITED);
        assert_eq!(calls, 1);
    });
}

#[test]
fn retries_are_bounded_and_cancellation_is_final() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        for cancel in [false, true] {
            let state = waiting(&current).await;
            let mut calls = 0;
            let result = connect_with_retry(&state, || {
                calls += 1;
                if cancel {
                    state.lock().unwrap().finish("cancelled");
                }
                std::future::ready(Err(SetupError::Retry("unavailable")))
            })
            .await;
            assert_eq!(calls, if cancel { 1 } else { 2 });
            assert_eq!(
                result.unwrap_err(),
                if cancel { CANCELLED } else { "unavailable" }
            );
            assert!(state.lock().unwrap().tunnel.is_none());
        }
    });
}

#[test]
#[ignore = "Creates a public link for generated test data and opens the hosted receiver in Chrome"]
fn live_browser() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let current = Current::default();
        let total = stream::CHUNK + 13;
        let mut stage = stream::Stage::new([0; 32], true);
        for offset in (0..total).step_by(stream::CHUNK) {
            let mut frame = Vec::new();
            frame.extend_from_slice(&(total as u32).to_be_bytes());
            frame.extend_from_slice(&(offset as u32).to_be_bytes());
            frame.push(6); // Generated UTF-8 text file, never a user file.
            frame.extend_from_slice(&(total as u32).to_be_bytes());
            frame.resize(13 + stream::CHUNK.min(total - offset), b'k');
            stage.push(&frame).unwrap();
        }
        let marker = Payload {
            mime: files::BATCH,
            bytes: vec![],
        };
        let local = start_with_batch(
            &current,
            Some(marker),
            Ipv4Addr::LOCALHOST,
            true,
            Some(stage.finish().unwrap()),
            None,
        )
        .await
        .unwrap();
        let started = Instant::now();
        let ticket = publish(&current, local).await.unwrap();
        println!("Link ready in {:.2?}", started.elapsed());
        let mut child = Command::new("node")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/smoke/someone.cjs"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        // Pass the link and OTP via stdin, not logs or command-line arguments.
        writeln!(
            child.stdin.take().unwrap(),
            "{} {} {total}",
            ticket.url,
            ticket.code
        )
        .unwrap();
        assert!(child.wait().unwrap().success());
        let state = current.0.lock().unwrap().clone().unwrap();
        assert_eq!(state.lock().unwrap().status, "delivered");
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(state.lock().unwrap().tunnel.is_none());
    });
}
