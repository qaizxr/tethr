//! Run alone with --release --ignored --nocapture. Time at the public event
//! boundary so setup, disk verification and delayed acknowledgments are visible.
use super::*;
use std::time::Instant;

fn observe(server: &Server, start: Instant) -> (u128, u128, u128, f64) {
    let mut started = 0;
    let mut full = 0;
    let mut rate = 0.;
    loop {
        let event = server.events.recv_timeout(Duration::from_secs(60)).unwrap();
        let ms = start.elapsed().as_millis();
        match event {
            Event::Started { .. } => started = ms,
            Event::Progress {
                done, total, speed, ..
            } if done == total => {
                full = ms;
                rate = speed / 1048576.;
            }
            Event::Finished(_, outcome) => {
                assert!(matches!(outcome, FinishOutcome::Completed), "{outcome:?}");
                return (started, full, ms, rate);
            }
            Event::Progress { .. } | Event::Found(..) => {}
            other => panic!("{other:?}"),
        }
    }
}

#[test]
#[ignore = "manual end-to-end transfer audit"]
fn bottlenecks() {
    let (mut a, b, _, peer) = connect();
    let start = Instant::now();
    a.test(peer.clone());
    println!("network_MiB_s,{:.1}", observe(&a, start).3);
    println!(
        "case,run,files,MiB,scan_ms,offer_ms,accepted_ms,send100_ms,recv100_ms,finish_ms,MiB_s,last_send_sample"
    );
    for (case, count, mib) in [
        ("single", 1, 32),
        ("medium", 32, 32),
        ("lanes64k", 512, 32),
        ("tiny", 1024, 32),
        ("bulk", 1, 256),
        ("zeros", 1, 256),
        ("delayed", 1, 32),
        ("skip", 1, 256),
    ] {
        let from = tempfile::tempdir().unwrap();
        let mut data = vec![0u8; (mib << 20) / count];
        if case != "zeros" {
            let mut rng = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(13);
            rand::RngCore::fill_bytes(&mut rng, &mut data);
        }
        let paths: Vec<_> = (0..count)
            .map(|i| {
                let path = from.path().join(format!("{i}.bin"));
                fs::write(&path, &data).unwrap();
                path
            })
            .collect();
        for run in 1..=3 {
            let to = tempfile::tempdir().unwrap();
            if case == "skip" {
                fs::write(to.path().join("0.bin"), b"existing").unwrap();
            }
            std::thread::scope(|scope| {
                let start = Instant::now();
                a.send(peer.clone(), paths.clone());
                let sender = &mut a;
                let watch = scope.spawn(move || observe(sender, start));
                let Event::Offer(_, manifest, accept) = event(&b) else {
                    panic!("no offer")
                };
                let offer = start.elapsed().as_millis();
                assert_eq!(manifest.total(), (mib << 20) as u64);
                if case == "delayed" {
                    std::thread::sleep(Duration::from_secs(1));
                }
                let accepted = start.elapsed().as_millis();
                accept
                    .send(OfferDecision::Accept {
                        dir: to.path().into(),
                        policy: Conflict::Skip,
                        overrides: Default::default(),
                    })
                    .unwrap();
                let (_, received, done, _) = observe(&b, start);
                let (scan, sent, ack, rate) = watch.join().unwrap();
                let finish = ack.max(done);
                let transferred = if case == "skip" { 0 } else { mib };
                let speed = transferred as f64 * 1000. / (finish - accepted).max(1) as f64;
                println!(
                    "{case},{run},{count},{mib},{scan},{offer},{accepted},{sent},{received},{finish},{speed:.1},{rate:.1}"
                );
            });
            for i in 0..count {
                let bytes = fs::read(to.path().join(format!("{i}.bin"))).unwrap();
                assert!(
                    bytes
                        == if case == "skip" {
                            &b"existing"[..]
                        } else {
                            &data[..]
                        }
                );
            }
        }
    }
}
