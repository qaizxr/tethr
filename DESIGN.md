# Tethr

Move files. At wire speed.

## Product contract

Tethr is a Windows desktop app for direct local transfers. Each laptop runs the same portable application. Start Server activates only the selected adapter. Prefer compatible USB4/Thunderbolt networking and wired Ethernet. Wi-Fi is opt-in, including after disconnection. Ordinary USB-C charging or data cables cannot establish a PC network by themselves. No account, relay, telemetry or Internet service is needed.

The centered home screen shows actual network availability. After startup show the local address, discovery, manual connection and setup errors. Pick a device when several are present. Compare a six-digit code on both screens before trusting a new identity. Remember verified identities locally and support revocation. Both peers may send and receive. Stop Server ends the session and asks first if transfers are active.

Send supports files, whole folders, drag-and-drop, queue review and removal. Receive shows the destination and free space. Prompt on incoming transfers even outside Receive, except when the user opts into auto-accept for a trusted peer. Review sender, paths, sizes and conflicts. Default to Keep both. Also offer Replace, Skip, Compare and apply-to-all. Preserve empty folders, names, times and hidden files. Skip links and junctions with a report. Never publish unverified bytes. Stage replacements on the destination filesystem. Detect source changes and disk exhaustion. Preserve recoverable work on disconnect or restart.

During transfer show speed, graph, file, progress, remaining time, pause and cancellation. Queue jobs with ordering and bandwidth controls. Keep history, retry, folder access and diagnostics local. Provide network-only and optional storage benchmarks. Keep the tray active during work, use Windows notifications, taskbar progress, optional Explorer actions and optional startup. Support a standalone exe and per-user installer.

## Design

The primary application uses Rune (pinned dev revision, with its fork patches in `Cargo.toml`) with rune-kit components on the OpenCode theme exactly as shipped — default tokens, elevation, hairline borders, type and radii, no styling overrides (see `src/kit.rs`). Rune draws the Windows caption buttons over the app's own title bar, which shows the app name, not the logo; the [Tethr brand guidelines](docs/brand.md) define the lime app icon, solid dot, open ring and custom wordmark. Keep Settings at the bottom of the left navigation pane, which collapses below 920 logical pixels. Verify design changes with headless snapshots (`--snap`, scenes: default/light/dark/settings). Target 1000 × 680 logical pixels, resize gracefully and test at 100–200% Windows scaling. Support light, dark and system appearance, keyboard actions and reduced motion. Group preferences by General, Appearance, Transfers, Network, Performance and Security.

## Architecture and targets

Keep presentation separate from a Tokio TCP engine. Use TLS 1.3 with persistent device keys, explicit first-use comparison and identity pinning. Discovery is untrusted. Bind connections to the selected local address. Validate all remote lengths and relative paths. Keep disk and network work off the paint thread. Use bounded binary chunks, BLAKE3, selective Zstandard compression, batched metadata and adaptive parallelism. Transfers run without a bandwidth cap.

Targets in MB/s on sufficiently fast hardware are 110–118 for 1 GbE, 275–295 for 2.5 GbE, 550–590 for 5 GbE and 1000–1150 for 10 GbE. These are goals. Validate separately on physical laptops with fast storage.

## Delivery and validation

1. Native shell, gallery and brand.
2. Adapter discovery, server lifecycle and peer discovery.
3. Encrypted pairing, device identity and trust.
4. File and directory transport with explicit acceptance.
5. Progress, interruptions and recovery.
6. Performance profiles and benchmarking.
7. Persistence, preferences and Windows integration.
8. Packaging and validation.

Exercise loopback with independent identities, rejected connections, invalid paths, duplicates, empty folders, Unicode, corrupt chunks, changing files, interruptions and full-duplex jobs. Test long paths, thousands of files, 100 GB+ files, low disk space, sleep, real cable disconnects, scaling, resource use, firewall prompts and transfer rates on two laptops before release. This document records the agreed scope, not release status.







