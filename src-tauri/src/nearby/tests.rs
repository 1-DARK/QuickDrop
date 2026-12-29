use super::*;
use std::{fs, net::SocketAddrV4, path::PathBuf};
use tokio::time::{sleep, timeout};

fn progress(slot: &Slot) -> Option<Progress> {
    slot.lock().unwrap().as_ref().map(|a| a.view.clone())
}
async fn pairing(slot: &Slot) -> Progress {
    loop {
        if let Some(view) = progress(slot) {
            if view.phase == "pairing" {
                return view;
            }
            assert_ne!(view.phase, "failed", "{}", view.message);
        }
        sleep(Duration::from_millis(5)).await;
    }
}

#[derive(Clone, Copy)]
enum Decision {
    Accept,
    Decline,
    SenderCancels,
    ReceiverCancels,
}

async fn exchange(
    payload: Payload,
    downloads: PathBuf,
    decision: Decision,
) -> (Progress, Progress) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let (acceptor, cert) = protocol::identity().unwrap();
    let peer = Peer {
        id: random_id(),
        name: "Mac ABCD".into(),
        cert,
        addr: SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.local_addr().unwrap().port()),
    };
    let sender = Slot::default();
    let receiver = Slot::default();
    let (mut send_job, stop) = Job::begin(
        &sender,
        peer.name.clone(),
        payload.summary().unwrap(),
        false,
    )
    .unwrap();
    let send = async {
        let result = supervise(
            sender.clone(),
            stop,
            protocol::send(
                Ipv4Addr::LOCALHOST,
                peer,
                "Windows 1234".into(),
                payload,
                &mut send_job,
            ),
        )
        .await;
        send_job.finish(result);
    };
    let receive = async {
        let (tcp, _) = listener.accept().await.unwrap();
        let (stream, name, info) = protocol::incoming(&acceptor, tcp).await.unwrap();
        let (mut job, stop) = Job::begin(&receiver, name, info, true).unwrap();
        let result = supervise(
            receiver.clone(),
            stop,
            protocol::receive(stream, info, &mut job, &downloads),
        )
        .await;
        job.finish(result);
    };
    let users = async {
        let (a, b) = tokio::join!(pairing(&sender), pairing(&receiver));
        assert_eq!(a.code, b.code);
        assert_eq!(a.code.len(), 8);
        assert!(decide(&receiver, &a.id, "confirm").is_err());
        let (first, id) = if matches!(decision, Decision::ReceiverCancels) {
            (&receiver, &b.id)
        } else {
            (&sender, &a.id)
        };
        decide(first, id, "confirm").unwrap();
        sleep(Duration::from_millis(30)).await;
        assert_eq!(progress(first).unwrap().phase, "waiting");
        assert_eq!(progress(&sender).unwrap().done, 0);
        assert_eq!(fs::read_dir(&downloads).unwrap().count(), 0);
        match decision {
            Decision::Accept => decide(&receiver, &b.id, "confirm").unwrap(),
            Decision::Decline => decide(&receiver, &b.id, "cancel").unwrap(),
            Decision::SenderCancels | Decision::ReceiverCancels => {
                decide(first, id, "cancel").unwrap();
                timeout(Duration::from_secs(2), async {
                    while [&sender, &receiver]
                        .iter()
                        .any(|s| progress(s).unwrap().phase != "failed")
                    {
                        sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .expect("cancellation must not wait for pairing expiry");
                assert!(decide(&sender, &a.id, "confirm").is_err());
                assert!(decide(&receiver, &b.id, "confirm").is_err());
            }
        }
    };
    timeout(Duration::from_secs(10), async {
        tokio::join!(send, receive, users);
    })
    .await
    .unwrap();
    (progress(&sender).unwrap(), progress(&receiver).unwrap())
}

#[tokio::test]
async fn tls_note_and_receipt_require_both_approvals() {
    let dir = tempfile::tempdir().unwrap();
    let note = "Hello 🍃\n<plain text>";
    let (a, b) = exchange(
        Payload::Note(note.into()),
        dir.path().into(),
        Decision::Accept,
    )
    .await;
    assert_eq!(a.phase, "complete", "{}", a.message);
    assert_eq!(b.note.as_deref(), Some(note));
    assert_eq!(a.done, b.done);
    assert_eq!(a.done, note.len() as u64);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn cancelling_after_confirmation_ends_both_pairing_prompts() {
    let dir = tempfile::tempdir().unwrap();
    for decision in [Decision::SenderCancels, Decision::ReceiverCancels] {
        let (a, b) = exchange(
            Payload::Note("not sent".into()),
            dir.path().into(),
            decision,
        )
        .await;
        assert_eq!((a.done, b.done), (0, 0));
        assert!(b.note.is_none());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn tls_folder_decline_then_multichunk_delivery() {
    let source = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = source.path().join("Samples");
    fs::create_dir_all(root.join("Nested")).unwrap();
    let data: Vec<_> = (0..1_048_615).map(|n| (n % 251) as u8).collect();
    fs::write(root.join("Nested/data.bin"), &data).unwrap();
    fs::write(root.join("empty.txt"), []).unwrap();
    fs::write(root.join(".hidden"), b"omit").unwrap();
    let selected = || files::collect(std::slice::from_ref(&root)).unwrap();
    let (a, b) = exchange(selected(), dir.path().into(), Decision::Decline).await;
    assert_eq!((a.phase, b.phase), ("failed", "failed"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let (a, b) = exchange(selected(), dir.path().into(), Decision::Accept).await;
    assert_eq!(a.phase, "complete", "{}", a.message);
    assert_eq!(b.phase, "complete", "{}", b.message);
    assert_eq!(b.info.count, 2);
    let saved = fs::read_dir(dir.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("Samples");
    assert_eq!(fs::read(saved.join("Nested/data.bin")).unwrap(), data);
    assert!(saved.join("empty.txt").is_file());
    assert!(!saved.join(".hidden").exists());
}

#[test]
fn only_local_subnet_and_fresh_approvals() {
    let net = if_addrs::Ifv4Addr {
        ip: Ipv4Addr::new(192, 168, 2, 1),
        netmask: Ipv4Addr::new(255, 255, 255, 0),
        prefixlen: 24,
        broadcast: Some(Ipv4Addr::new(192, 168, 2, 255)),
    };
    assert!(discovery::allowed(&net, Ipv4Addr::new(192, 168, 2, 3)));
    for ip in [
        net.ip,
        Ipv4Addr::LOCALHOST,
        Ipv4Addr::new(192, 168, 3, 3),
        Ipv4Addr::new(8, 8, 8, 8),
        net.broadcast.unwrap(),
    ] {
        assert!(!discovery::allowed(&net, ip));
    }
    let slot = Slot::default();
    let (job, _) = Job::begin(&slot, "Mac".into(), Summary { count: 0, bytes: 1 }, true).unwrap();
    job.pair("12345678".into());
    job.change(|a| a.since = Instant::now() - REQUEST);
    assert!(decide(&slot, &progress(&slot).unwrap().id, "confirm").is_err());
}
