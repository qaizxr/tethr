use tethr::{
    adapters::{Adapter, LinkKind},
    identity::Identity,
    network::{ComparedDecision, Event, FinishOutcome, OfferDecision, Peer, Server},
    transfer::*,
};
#[path = "perf/audit.rs"]
mod audit;
use std::{
    collections::HashSet,
    fs,
    net::{Ipv4Addr, SocketAddrV4, TcpListener},
    time::Duration,
};
fn event(server: &Server) -> Event {
    loop {
        match server
            .events
            .recv_timeout(Duration::from_secs(15))
            .expect("server event")
        {
            Event::Progress { .. } | Event::Started { .. } | Event::Found(..) => continue,
            e => return e,
        }
    }
}
fn start(name: &str, wifi: bool) -> (Server, SocketAddrV4) {
    // Other loopback tests must not choose the same ephemeral port between
    // releasing the probe listener and the server reporting Ready.
    static BIND: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _binding = BIND.lock().unwrap_or_else(|e| e.into_inner());
    let ip = Ipv4Addr::LOCALHOST;
    let port = TcpListener::bind((ip, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let adapter = Adapter {
        name: "Test".into(),
        ip,
        prefix: 8,
        speed: 0,
        kind: if wifi {
            LinkKind::Wifi
        } else {
            LinkKind::Ethernet
        },
    };
    let server = Server::start(
        adapter,
        port,
        name.into(),
        Identity::generate().unwrap(),
        HashSet::new(),
    )
    .unwrap();
    let ready = event(&server);
    assert!(matches!(ready, Event::Ready), "{ready:?}");
    (server, SocketAddrV4::new(ip, port))
}
fn connect() -> (Server, Server, Peer, Peer) {
    connect_on(false)
}
fn connect_on(wifi: bool) -> (Server, Server, Peer, Peer) {
    let (a, _) = start("Alpha", wifi);
    let (b, addr) = start("Beta", wifi);
    a.pair(addr);
    let sa = event(&a);
    let Event::Pair(_, code, yes) = sa else {
        panic!("{sa:?}")
    };
    let Event::Pair(_, other, confirm) = event(&b) else {
        panic!()
    };
    assert_eq!(code, other);
    yes.send(true).unwrap();
    confirm.send(true).unwrap();
    let Event::Connected(pb) = event(&a) else {
        panic!()
    };
    let Event::Connected(pa) = event(&b) else {
        panic!()
    };
    (a, b, pa, pb)
}
#[test]
fn encrypted_folder_and_conflicts() {
    let (a, b, _, pb) = connect();
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let dir = from.path().join("資料");
    fs::create_dir_all(dir.join("empty")).unwrap();
    let bytes = vec![42; 3_800_021];
    fs::write(dir.join("a.bin"), &bytes).unwrap();
    fs::write(dir.join("zero"), []).unwrap();
    for policy in [
        Conflict::KeepBoth,
        Conflict::KeepBoth,
        Conflict::Skip,
        Conflict::Replace,
    ] {
        a.send(pb.clone(), vec![dir.clone()]);
        let Event::Offer(_, m, accept) = event(&b) else {
            panic!()
        };
        assert_eq!(m.total(), bytes.len() as u64);
        accept
            .send(OfferDecision::Accept {
                dir: to.path().into(),
                policy,
                overrides: Default::default(),
            })
            .unwrap();
        for s in [&a, &b] {
            let e = event(s);
            assert!(
                matches!(e, Event::Finished(_, FinishOutcome::Completed)),
                "{e:?}"
            )
        }
    }
    assert!(to.path().join("資料/empty").is_dir());
    for file in ["資料/a.bin", "資料/a (1).bin"] {
        assert_eq!(fs::read(to.path().join(file)).unwrap(), bytes)
    }
    a.send(pb, vec![dir]);
    let Event::Offer(_, _, accept) = event(&b) else {
        panic!()
    };
    accept.send(OfferDecision::Decline).unwrap();
    assert!(matches!(
        event(&a),
        Event::Finished(_, FinishOutcome::Failed(_) | FinishOutcome::Cancelled)
    ));
}
#[test]
fn rejects_windows_escape_paths() {
    for path in [
        "../a",
        "/a",
        "a\\b",
        "NUL.txt",
        "C:/tmp",
        "a:b",
        "a/.. /test",
        "dir/.tethr-partials/abc",
        "CON",
        "a./test",
    ] {
        let m = Manifest {
            items: vec![Item {
                path: path.into(),
                size: 1,
                dir: false,
                modified: 0,
                hidden: false,
            }],
            skipped: 0,
        };
        assert!(m.validate().is_err(), "{path}")
    }
}
#[test]
fn local_key_is_reusable() {
    let dir = tempfile::tempdir().unwrap();
    let first = Identity::load(dir.path()).unwrap();
    let second = Identity::load(dir.path()).unwrap();
    assert_eq!(first.id(), second.id());
    assert_eq!(first.session_only(), second.session_only());
    let key = if first.session_only() {
        "device-session.bin"
    } else {
        "device.bin"
    };
    let sealed = fs::read(dir.path().join(key)).unwrap();
    assert!(serde_json::from_slice::<Identity>(&sealed).is_err());
}

#[test]
fn unreadable_persistent_identity_never_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("device.bin");
    fs::write(&file, b"unreadable").unwrap();
    assert!(Identity::load(dir.path()).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"unreadable");
    assert!(!dir.path().join("device-session.bin").exists());
}

#[test]
fn simultaneous_both_directions() {
    let (a, b, pa, pb) = connect();
    let da = tempfile::tempdir().unwrap();
    let db = tempfile::tempdir().unwrap();
    let left = da.path().join("left");
    let right = db.path().join("right");
    fs::write(&left, vec![41; 123456]).unwrap();
    fs::write(&right, vec![42; 123456]).unwrap();
    a.send(pb, vec![left]);
    b.send(pa, vec![right]);
    // Accept neither direction until both offers arrive. Otherwise a fast
    // completion can legitimately reach the other server before its offer.
    let offers = [event(&a), event(&b)];
    for (offer, dir) in offers.into_iter().zip([da.path(), db.path()]) {
        let Event::Offer(_, _, yes) = offer else {
            panic!("Expected an offer, got {offer:?}")
        };
        yes.send(OfferDecision::Accept {
            dir: dir.into(),
            policy: Conflict::KeepBoth,
            overrides: Default::default(),
        })
        .unwrap();
    }
    for s in [&a, &b] {
        for _ in 0..2 {
            let e = event(s);
            assert!(
                matches!(e, Event::Finished(_, FinishOutcome::Completed)),
                "{e:?}"
            )
        }
    }
    assert_eq!(fs::read(da.path().join("right")).unwrap()[0], 42);
    assert_eq!(fs::read(db.path().join("left")).unwrap()[0], 41);
}
#[test]
fn pause_cancel_and_resume_preserve_original() {
    let (a, b, _, pb) = connect();
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let source = dir.path().join("test");
    let dest = out.path().join("test");
    let mut data = vec![0; 128 << 20];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut data);
    fs::write(&source, &data).unwrap();
    fs::write(&dest, "original").unwrap();
    let (_, ctl) = a.send(pb.clone(), vec![source.clone()]);
    let accept = || {
        let Event::Offer(_, _, reply) = event(&b) else {
            panic!()
        };
        reply
            .send(OfferDecision::Accept {
                dir: out.path().into(),
                policy: Conflict::Replace,
                overrides: Default::default(),
            })
            .unwrap();
    };
    accept();
    let partial = out.path().join(".tethr-partials");
    let len = || {
        fs::read_dir(&partial)
            .ok()?
            .next()?
            .ok()?
            .metadata()
            .ok()
            .map(|m| m.len())
    };
    // Windows may cache the directory entry's length until the handle closes.
    // Wait for the receiver to report a verified write.
    loop {
        match b.events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Progress { done, .. } if done > 0 => break,
            Event::Finished(_, r) => panic!("Unexpected early completion {r:?}"),
            _ => {}
        }
    }
    ctl.set_paused(true);
    ctl.cancel();
    for s in [&a, &b] {
        let e = event(s);
        assert!(
            matches!(
                e,
                Event::Finished(_, ref outcome) if !matches!(outcome, FinishOutcome::Completed)
            ),
            "{e:?}"
        )
    }
    assert_eq!(fs::read(&dest).unwrap(), b"original");
    let resumed = len().unwrap();
    assert!(resumed > 0);
    a.send(pb, vec![source]);
    accept();
    for s in [&a, &b] {
        check_progress(s, data.len() as u64 - resumed);
    }
    assert_eq!(fs::read(&dest).unwrap(), data);
}

fn check_progress(server: &Server, payload: u64) {
    let mut last = None;
    loop {
        match server.events.recv_timeout(Duration::from_secs(30)).unwrap() {
            Event::Progress {
                done, total, speed, ..
            } => {
                assert_eq!(total, payload);
                assert!(done >= last.unwrap_or(0) && done <= payload);
                if payload == 0 {
                    assert_eq!(speed, 0.0);
                }
                last = Some(done);
            }
            Event::Finished(_, outcome) => {
                assert!(matches!(outcome, FinishOutcome::Completed), "{outcome:?}");
                assert_eq!(last, Some(payload));
                return;
            }
            Event::Found(..) | Event::Started { .. } => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn progress_excludes_skipped_bytes_on_both_peers() {
    let (a, b, _, peer) = connect();
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let big = source.path().join("big");
    let small = source.path().join("small");
    fs::write(&big, vec![11; 8 << 20]).unwrap();
    fs::write(&small, b"new").unwrap();
    fs::write(dest.path().join("big"), b"keep me").unwrap();
    for remaining in [3, 0] {
        a.send(peer.clone(), vec![big.clone(), small.clone()]);
        let Event::Offer(_, _, accept) = event(&b) else {
            panic!("missing offer")
        };
        accept
            .send(OfferDecision::Accept {
                dir: dest.path().into(),
                policy: Conflict::Skip,
                overrides: Default::default(),
            })
            .unwrap();
        for server in [&a, &b] {
            check_progress(server, remaining);
        }
    }
    assert_eq!(fs::read(dest.path().join("big")).unwrap(), b"keep me");
    assert_eq!(fs::read(dest.path().join("small")).unwrap(), b"new");
}

#[test]
fn verification_publishes_conflicting_names_in_manifest_order() {
    let (a, b, _, peer) = connect();
    let source = tempfile::tempdir().unwrap();
    let dest = tempfile::tempdir().unwrap();
    let first = source.path().join("data.bin");
    let second = source.path().join("data (1).bin");
    let data = vec![3; 9 << 20];
    fs::write(&first, &data).unwrap();
    fs::write(&second, b"second").unwrap();
    fs::write(dest.path().join("data.bin"), b"original").unwrap();
    a.send(peer, vec![first, second]);
    let Event::Offer(_, _, accept) = event(&b) else {
        panic!("missing offer")
    };
    accept
        .send(OfferDecision::Accept {
            dir: dest.path().into(),
            policy: Conflict::KeepBoth,
            overrides: Default::default(),
        })
        .unwrap();
    for server in [&a, &b] {
        check_progress(server, data.len() as u64 + 6);
    }
    assert_eq!(fs::read(dest.path().join("data.bin")).unwrap(), b"original");
    assert_eq!(fs::read(dest.path().join("data (1).bin")).unwrap(), data);
    assert_eq!(
        fs::read(dest.path().join("data (1) (1).bin")).unwrap(),
        b"second"
    );
}
#[tokio::test]
async fn corrupted_chunk_is_never_published() {
    use tokio::io::AsyncWriteExt;
    let dir = tempfile::tempdir().unwrap();
    let (mut a, mut b) = tokio::io::duplex(2048);
    let manifest = Manifest {
        items: vec![Item {
            path: "bad".into(),
            size: 1,
            dir: false,
            modified: 0,
            hidden: false,
        }],
        skipped: 0,
    };
    a.write_u64(0).await.unwrap();
    a.write_u32(1).await.unwrap();
    a.write_u32(1).await.unwrap();
    a.write_all(&[0; 33]).await.unwrap();
    let mut m = Meter::new(Control::default(), |_, _, _, _, _| {});
    let overrides = Default::default();
    let cfg = ReceiveConfig {
        dir: dir.path(),
        peer: "test",
        manifest: &manifest,
        policy: Conflict::KeepBoth,
        overrides: &overrides,
    };
    let e = receive(&mut b, cfg, &mut m).await.unwrap_err();
    assert!(e.to_string().contains("Corrupt chunk"));
    assert!(!dir.path().join("bad").exists());
}

#[tokio::test]
async fn failed_file_verification_blocks_later_publication() {
    use tokio::io::AsyncWriteExt;
    let dest = tempfile::tempdir().unwrap();
    let (mut sender, mut receiver) = tokio::io::duplex(256 << 10);
    let mut manifest = Manifest {
        items: vec![],
        skipped: 0,
    };
    // A large file uses its own worker. The following small file uses a
    // different verification group and must never overtake the first.
    for (path, size) in [("first", 65537), ("second", 3)] {
        let data = vec![23; size];
        let digest = blake3::hash(&data);
        manifest.items.push(Item {
            path: path.into(),
            size: size as u64,
            dir: false,
            modified: 0,
            hidden: false,
        });
        sender.write_u64(0).await.unwrap();
        sender.write_u32(size as u32).await.unwrap();
        sender.write_u32(size as u32).await.unwrap();
        sender.write_all(digest.as_bytes()).await.unwrap();
        sender.write_all(&data).await.unwrap();
        let expected = if path == "first" {
            &[7; 32]
        } else {
            digest.as_bytes()
        };
        sender.write_all(expected).await.unwrap();
    }
    let mut meter = Meter::new(Control::default(), |_, _, _, _, _| {});
    let overrides = Default::default();
    let cfg = ReceiveConfig {
        dir: dest.path(),
        peer: "test",
        manifest: &manifest,
        policy: Conflict::KeepBoth,
        overrides: &overrides,
    };
    let err = receive(&mut receiver, cfg, &mut meter).await.unwrap_err();
    assert!(
        err.to_string().contains("File verification failed"),
        "{err}"
    );
    assert!(!dest.path().join("first").exists());
    assert!(!dest.path().join("second").exists());
}

#[test]
fn compare_and_override_per_file() {
    let (a, b, _, pb) = connect();
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let mut paths = vec![];
    for n in ["one", "two"] {
        let path = from.path().join(n);
        fs::write(&path, "new").unwrap();
        paths.push(path);
        fs::write(to.path().join(n), "old").unwrap();
    }
    a.send(pb, paths);
    let Event::Offer(_, _, reply) = event(&b) else {
        panic!()
    };
    reply
        .send(OfferDecision::Compare {
            dir: to.path().into(),
        })
        .unwrap();
    let Event::Compared(_, _, yes, comparison) = event(&b) else {
        panic!()
    };
    assert_eq!(comparison.len(), 2);
    assert!(comparison[0].1.contains("Different BLAKE3"));
    yes.send(ComparedDecision::Accept {
        dir: to.path().into(),
        policy: Conflict::Skip,
        overrides: [(1, Conflict::Replace)].into(),
    })
    .unwrap();
    for s in [&a, &b] {
        let e = event(s);
        assert!(
            matches!(e, Event::Finished(_, FinishOutcome::Completed)),
            "{e:?}"
        )
    }
    assert_eq!(fs::read(to.path().join("one")).unwrap(), b"old");
    assert_eq!(fs::read(to.path().join("two")).unwrap(), b"new");
}
#[test]
fn network_benchmark_round_trip() {
    let (a, _b, _, pb) = connect();
    a.test(pb);
    let mut total = 0;
    loop {
        match a.events.recv_timeout(Duration::from_secs(20)).unwrap() {
            Event::Progress { done, .. } => total = done,
            Event::Finished(_, outcome) => {
                assert!(matches!(outcome, FinishOutcome::Completed), "{outcome:?}");
                break;
            }
            _ => {}
        }
    }
    assert!(total >= 1 << 20);
    println!("Encrypted loopback test, {total} bytes acknowledged");
}

#[test]
fn parallel_lanes_preserve_order() {
    check_lanes(false, (20 << 20) + 83);
}

#[test]
fn wifi_preserves_order() {
    check_lanes(true, (20 << 20) + 83);
}

#[test]
fn mixed_compression_across_three_lanes() {
    let mut data = vec![0; 12 << 20];
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(123);
    // First chunk compresses to a lane payload, second falls back to raw.
    rand::RngCore::fill_bytes(&mut rng, &mut data[..1 << 20]);
    rand::RngCore::fill_bytes(&mut rng, &mut data[4 << 20..8 << 20]);
    transfer_and_verify(true, data);
}

#[test]
fn compressed_chunks_on_control_stream() {
    transfer_and_verify(false, vec![17; 8 << 20]);
}

#[test]
#[ignore = "manual encrypted file throughput measurement"]
fn file_throughput() {
    for _ in 0..5 {
        check_lanes(false, 128 << 20);
    }
}

fn check_lanes(wifi: bool, size: usize) {
    let mut data = vec![0u8; size];
    let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(42);
    rand::RngCore::fill_bytes(&mut rng, &mut data[..size.min(4 << 20)]);
    for offset in (4 << 20..size).step_by(4 << 20) {
        data.copy_within(0..(size - offset).min(4 << 20), offset);
        data[offset] ^= (offset >> 22) as u8;
    }
    transfer_and_verify(wifi, data);
}

fn transfer_and_verify(wifi: bool, data: Vec<u8>) {
    let size = data.len();
    let (a, b, _, pb) = connect_on(wifi);
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let path = from.path().join("large.bin");
    fs::write(&path, &data).unwrap();
    let start = std::time::Instant::now();
    a.send(pb, vec![path]);
    let Event::Offer(_, _, yes) = event(&b) else {
        panic!()
    };
    yes.send(OfferDecision::Accept {
        dir: to.path().into(),
        policy: Conflict::KeepBoth,
        overrides: Default::default(),
    })
    .unwrap();
    for s in [&a, &b] {
        let e = event(s);
        assert!(
            matches!(e, Event::Finished(_, FinishOutcome::Completed)),
            "{e:?}"
        )
    }
    println!(
        "{:.1} MiB/s",
        size as f64 / 1048576.0 / start.elapsed().as_secs_f64()
    );
    assert_eq!(fs::read(to.path().join("large.bin")).unwrap(), data);
}

#[test]
fn changed_source_does_not_abort_remaining_files() {
    let (a, b, _, pb) = connect();
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let first = from.path().join("modified");
    let last = from.path().join("unchanged");
    fs::write(&first, "old").unwrap();
    fs::write(&last, "ready").unwrap();
    a.send(pb, vec![first.clone(), last]);
    let Event::Offer(_, _, yes) = event(&b) else {
        panic!()
    };
    fs::write(&first, "different size").unwrap();
    yes.send(OfferDecision::Accept {
        dir: to.path().into(),
        policy: Conflict::KeepBoth,
        overrides: Default::default(),
    })
    .unwrap();
    for s in [&a, &b] {
        let e = event(s);
        assert!(
            matches!(
                e,
                Event::Finished(_, ref outcome) if !matches!(outcome, FinishOutcome::Completed)
            ),
            "{e:?}"
        )
    }
    assert!(!to.path().join("modified").exists());
    assert_eq!(fs::read(to.path().join("unchanged")).unwrap(), b"ready");
}

#[test]
fn many_small_files_and_long_paths() {
    let (a, b, _, pb) = connect();
    let from = tempfile::tempdir().unwrap();
    let to = tempfile::tempdir().unwrap();
    let dir = from.path().join("project");
    let deep = std::path::PathBuf::from("nested-file-path-".repeat(10))
        .join("another-directory-".repeat(8));
    fs::create_dir_all(dir.join(&deep)).unwrap();
    fs::write(dir.join(&deep).join("sample"), "test").unwrap();
    for i in 0..1024 {
        fs::write(dir.join(format!("{i}.txt")), i.to_string()).unwrap()
    }
    a.send(pb, vec![dir]);
    let Event::Offer(_, _, yes) = event(&b) else {
        panic!()
    };
    yes.send(OfferDecision::Accept {
        dir: to.path().into(),
        policy: Conflict::KeepBoth,
        overrides: Default::default(),
    })
    .unwrap();
    for s in [&a, &b] {
        let e = event(s);
        assert!(
            matches!(e, Event::Finished(_, FinishOutcome::Completed)),
            "{e:?}"
        )
    }
    assert_eq!(
        fs::read(to.path().join("project").join(deep).join("sample")).unwrap(),
        b"test"
    );
    for i in 0..1024 {
        assert_eq!(
            fs::read_to_string(to.path().join("project").join(format!("{i}.txt"))).unwrap(),
            i.to_string()
        );
    }
}

#[test]
fn cleanup_only_removes_private_partial_files() {
    let d = tempfile::tempdir().unwrap();
    let stage = d.path().join(".tethr-partials");
    fs::create_dir(&stage).unwrap();
    let private = stage.join(format!("{}.tethrpart", "a".repeat(64)));
    let unrelated = stage.join("notes.tethrpart");
    fs::write(&private, "partial").unwrap();
    fs::write(&unrelated, "keep").unwrap();
    assert_eq!(discard_partials(d.path()).unwrap(), 1);
    assert!(!private.exists());
    assert_eq!(fs::read(unrelated).unwrap(), b"keep");
}
