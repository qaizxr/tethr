# Tethr bottleneck audit

## Large-file readback retest

The receiver now reads back large blocks through the exclusive staging handle while the network workers receive subsequent blocks. It checks the saved size, reads any remaining tail, and compares the accumulated BLAKE3 digest with the sender's whole-file digest before publishing. Resumed files retain the full readback pass.

The [45 measurements](readback.csv) used three optimized builds on the same Windows PC. Each build ran three blocks of five encrypted 128 MiB transfers. The order rotated so each build ran first, second and third once. Medians were 177.6 MiB/s for the earlier diagnostic baseline (`pre-fixes`), 189.2 MiB/s for the previous release harness (`tuned`) and 216.3 MiB/s for the new receiver (`readback`). The new median was 14.3% higher than the previous build. Individual new-build samples ranged from 135.5 to 428.1 MiB/s. The wide spread limits confidence in the exact improvement. Physical Wi-Fi and Ethernet performance remain unmeasured.

## Follow-up after the five changes

Tethr now uses a hash set to add selections in order, overlaps disk verification with receipt of the next file or batch, and uses recent peer throughput when deciding whether to compress. The transfer meter excludes skipped bytes and valid resume prefixes. It counts sender data after flush and separates verification from the transfer ETA.

The [follow-up audit](followup.csv) ran the updated build, the diagnostic baseline twice, then the updated build again. Each pass ran three trials per case. These are median milliseconds from acceptance to verified completion across six trials per build. The baseline was reconstructed from the earlier instrumented transfer modules. Both builds used encrypted loopback on the same PC.

| Workload | Baseline ms | Updated ms |
|---|---:|---:|
| 32 × 1 MiB | 294.5 | 151.5 |
| 512 × 64 KiB | 2,891.5 | 1,421 |
| 1,024 × 32 KiB | 5,557 | 4,072.5 |
| 256 MiB of zeros | 1,897.5 | 1,571 |
| 256 MiB of seeded random data | 1,143 | 1,752.5 |

The skipped-file test reported zero payload speed in all six updated runs. The diagnostic baseline reported a median last sample of 12,314 MiB/s despite sending no file data.

Large-file performance remains uncertain. After the above audit, verification changed to enter the worker pool once per large file. The [final 128 MiB benchmark](bulk-followup.csv) ran two opposite orders of four five-run blocks. The baseline median was 184.2 MiB/s and the updated median was 176.6 MiB/s, down 4.1%. Results ranged from 126.7 to 232 MiB/s across both builds. These measurements do not establish a large-file improvement or predict physical link throughput. The original audit below used different machine load and should not be used as a matched baseline.

## Original observations

The largest measured delay after acceptance was handling individual files on the receiver. The largest measured delay before sending was adding thousands of individually selected paths.

## Same payload, different file counts

Each row is the median of three transfers of 32 MiB of seeded, incompressible data. The clock starts at acceptance and stops when both endpoints report success. Every destination file was checked independently after timing.

| Files | Size each | Scan | Acceptance to completion | MiB/s |
|---:|---:|---:|---:|---:|
| 1 | 32 MiB | <1 ms | 83 ms | 385.5 |
| 32 | 1 MiB | 5 ms | 142 ms | 225.4 |
| 512 | 64 KiB | 81 ms | 1,209 ms | 26.5 |
| 1,024 | 32 KiB | 203 ms | 2,566 ms | 12.5 |

The 1,024-file transfer took 31 times as long as the single file. In a separate timed receiver build, the middle run by duration spent 1,237 ms writing and verifying batches of temporary files and 1,035 ms applying metadata, checking destinations and publishing files. Together these took 88% of 2,581 ms. The 512-file case also spent about 46% of receiver time publishing. Test overlapping receipt with staging of the previous group and reducing repeated metadata operations. Preserve file checks, ordered conflict resolution and cancellation.

## Other findings

1. **Selection freezes can precede transfer.** An independent reviewer reproduced the ordered list membership loop in `Desktop::add` with 5,000 unique synthetic Windows paths. Three optimized runs gave a median of 1,981 ms. A hash set for membership alongside the ordered list took 4.62 ms. These are isolated CPU timings. Selecting one folder avoids that particular loop over its contents.
2. **Progress overstates delivery.** For 256 MiB of incompressible data, sender progress reached 100% a median of 146 ms before confirmed completion. The receiver spent a median of 130 ms on final verification in the instrumented build. Show a finishing state until the receipt arrives. Skipping an existing 256 MiB file moved zero payload bytes but produced a median final sender sample of 25,685 MiB/s. The meter counts skipped bytes and resume offsets as progress, and the completion card divides progress by elapsed time. Separate bytes transmitted from work completed.
3. **Compression can cost time on fast links.** In the profiled build, a 256 MiB zero-filled file took 747 ms with compression and 426 ms with compression disabled for the experiment. Incompressible data took 460 ms and 437 ms respectively. Highly compressed frames use the control stream and follow a different processing path. This comparison measures the whole path. It cannot isolate codec CPU time. Measure real files across physical links before altering compression policy.
4. **The network test and file transfer measure different work.** A single encrypted memory-stream test measured 659 MiB/s. A 256 MiB incompressible file reached a median 571 MiB/s after acceptance. Waiting one second to accept a 32 MiB file added roughly one second to the sender’s elapsed time, even though the post-acceptance median was 76 ms.

## Reproduction and limits

Run the public-event test alone from the repository root.

```powershell
cargo test --offline --release --test loopback audit::bottlenecks -- --ignored --nocapture
```

The captured runs used an optimized local harness importing the repository’s networking, identity, adapter, lane and transfer modules and the same loopback tests without the GUI. Both peers used generated identities on one Windows machine, with warm caches, temporary directories, the same storage subsystem and no imposed bandwidth limit. The 32 MiB cases passed individual paths. Data generation, setup and the independent post-transfer comparison are outside the transfer timer. Three samples per case give a diagnostic comparison, not a guaranteed speed.

[Raw measurements](results.csv) contain 24 transfers per build. The public test reproduces the `audit` rows. Two temporary diagnostic builds added receiver wall timers (`audit-profile`) and then disabled sender compression (`audit-raw`). The last seven columns are durations for those builds only. Staging includes the small-file verification work. Publication includes attribute and path checks. The remaining time includes other work and waiting. The first six timing columns are timestamps in milliseconds from the send request. Rates use logical bytes per second in MiB. The last sender sample is an instantaneous event rate. A skipped file contributes zero to measured payload throughput.

Physical Ethernet, Wi-Fi, Wi-Fi Direct, slow disks and packet loss remain untested. Repeat the same cases across two PCs before attributing a delay to a specific network adapter.
