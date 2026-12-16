# Tethr

Move files. At wire speed.

## Product contract

Tethr is a Windows desktop app for direct local transfers. Each laptop runs the same portable application. Start Server activates only the selected adapter. Prefer compatible USB4/Thunderbolt networking and wired Ethernet. Wi-Fi searches only while its screen is open (including after disconnection, respecting reconnect backoff); background auto-start never selects it. Ordinary USB-C charging or data cables cannot establish a PC network by themselves. No account, relay, telemetry or Internet service is needed.

There is no home screen: the sidebar leads with three connection screens — Wi-Fi, Ethernet, and Thunderbolt — each showing that method's actual availability, discovery, manual connection, and setup errors. The Wi-Fi screen starts searching as soon as it is opened (radar animation, with Wi-Fi Direct and manual address entry along the bottom); Ethernet and Thunderbolt start from their own action. After connecting, the send workspace lives on the active connection's screen. Pick a device when several are present. Compare a six-digit code on both screens before trusting a new identity. Remember verified identities locally and support revocation. Both peers may send and receive. Stop Server ends the session and asks first if transfers are active.

Send supports files, whole folders, drag-and-drop, queue review and removal. Receive shows the destination and free space. Prompt on incoming transfers even outside Receive, except when the user opts into auto-accept for a trusted peer. Review sender, paths, sizes and conflicts. Default to Keep both. Also offer Replace, Skip, Compare and apply-to-all. Preserve empty folders, names, times and hidden files. Skip links and junctions with a report. Never publish unverified bytes. Stage replacements on the destination filesystem. Detect source changes and disk exhaustion. Preserve recoverable work on disconnect or restart.

During transfer show speed, graph, file, progress, remaining time, pause and cancellation. Queue jobs with ordering and bandwidth controls. Keep history, retry, folder access and diagnostics local. Provide network-only and optional storage benchmarks. Keep the tray active during work, use Windows notifications, taskbar progress, optional Explorer actions and optional startup. Support a standalone exe and per-user installer.

## Design

The primary application uses GPUI (`gpui` + `gpui_platform` on Direct3D 11) with GPUI Kit (`gpui-kit` 1.0) as the only design system — no custom theme or widget code. Controls are Kit's (`Button`, `Tag`, `Alert`, `Switch`, segmented `ToggleGroup`, `Input`/`InputState`, `Progress`/`ProgressCircle`, `Spinner`) painted from Kit's built-in Default Dark theme tokens via `cx.theme()`; the app is dark-only. Inter is registered into the Kit theme as the UI font, and monospace text uses the theme's mono font (Consolas on Windows). Panels, cards and dialogs separate by Kit tonal surfaces and borders. A custom 40 px title bar hosts the app logo and name, drag strip, and Windows caption controls; the [Tethr brand guidelines](docs/brand.md) define the lime app icon, solid dot, open ring and custom wordmark (brand assets only — interface design is entirely GPUI Kit's). Keep Settings at the bottom of the left navigation pane, which is always shown expanded at a fixed width. Target 1000 × 680 logical pixels, resize gracefully and test at 100–200% Windows scaling. Support keyboard actions and reduced motion. Group preferences by General, Transfers, Network and About.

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







