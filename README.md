<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/lockup-light.svg" />
    <img alt="Tethr" src="assets/brand/lockup-dark.svg" width="220" />
  </picture>

  <p><strong>Private, encrypted file transfers between Windows PCs — directly over your local network.</strong></p>

  <p>
    <a href="https://github.com/qaizxr/tethr/actions/workflows/ci.yml">
      <img src="https://github.com/qaizxr/tethr/actions/workflows/ci.yml/badge.svg" alt="CI" />
    </a>
    <a href="https://github.com/qaizxr/tethr/releases/latest">
      <img src="https://img.shields.io/github/v/release/qaizxr/tethr?label=release" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D6" alt="Windows x64" />
    <img src="https://img.shields.io/badge/Rust-2024%20edition-000000?logo=rust" alt="Rust 2024 edition" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License" />
    </a>
  </p>
</div>

Tethr transfers files and folders directly between Windows x64 PCs over Ethernet, USB4 / Thunderbolt networking, Wi-Fi, or Wi-Fi Direct. Both machines run the same standalone executable — no accounts, cloud relays, or Internet connection required.

## Table of Contents

- [Features](#features)
- [Requirements](#requirements)
- [Download](#download)
- [Usage](#usage)
- [Security & Privacy](#security--privacy)
- [Known Limitations](#known-limitations)
- [Building from Source](#building-from-source)
- [Project Structure](#project-structure)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Features

- **Direct local transport** — Works over wired Ethernet, USB4 / Thunderbolt interdomain links, local Wi-Fi, and Windows Wi-Fi Direct.
- **Verified TLS 1.3** — Device keys are protected with Windows DPAPI in `%LOCALAPPDATA%\Tethr`, sessions are bound using [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266.html), and an in-person 6-digit code match is required before trust is pinned.
- **Wire-speed transfers** — Uses up to 4 parallel TCP streams, adaptive 512 KiB–4 MiB chunks, selective Zstandard compression, parallel small-file hashing, and pipelined BLAKE3 verification.
- **Safe resume and conflict handling** — Choose *Keep both*, *Replace*, *Skip*, or *Compare* (with BLAKE3 hashes) globally or per file. Partial files are staged in `.tethr-partials` and never published until verified.
- **Single portable executable** — A native Rust + GPUI desktop app with drag-and-drop, tray minimize, Explorer context menu integration, built-in network and drive speed tests, and no external runtime dependencies.
- **Local-first history** — Transfer history and pending queues stay on your PC, along with one-click diagnostics export that omits file paths and device names.

## Requirements

- **To run:** Windows x64 (Tethr ships as a standalone executable with a static C runtime).
- **Network:** Both PCs must be reachable on the same local network, or paired over Wi-Fi Direct. Standard USB-C charging cables do not expose a network adapter.

## Download

Download the latest release from [GitHub Releases](https://github.com/qaizxr/tethr/releases/latest):

| Asset | Description |
| --- | --- |
| `Tethr.exe` | Standalone Windows x64 executable (static CRT) |
| `Tethr-Windows-x64.zip` | Portable archive containing `Tethr.exe` and license files |
| `SHA256SUMS.txt` | SHA-256 verification checksums |

Run `Tethr.exe` directly on both PCs, or copy it to a folder such as `%LOCALAPPDATA%\Programs\Tethr` and create a shortcut.

### Uninstalling

Turn off Explorer integration and sign-in startup in **Settings**, delete the binary, and optionally remove `%LOCALAPPDATA%\Tethr` along with any `Run` registry entry you enabled.

## Usage

1. **Connect both PCs** via Ethernet, a USB4 / Thunderbolt networking cable (see [USB4 interdomain connections](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/usb4-interdomain-connections)), or the same trusted Wi-Fi network. Standard USB-C charging cables do not expose a network adapter.
2. **Open the same connection tab** (**Wi-Fi**, **Ethernet**, or **Thunderbolt**) on both machines. Discovery uses TCP/UDP `47321` by default on the same subnet; you can also connect manually via **Connect using IP**. For **Wi-Fi Direct**, pair the PCs in Windows first, then pick the paired laptop under **Wi-Fi → Wi-Fi Direct**.
3. **Compare the 6-digit code** shown on both screens to verify and trust the peer.
4. **Send and receive:** Drag and drop or browse for files and folders, then click **Start transfer**. On the receiving PC, review the offer, choose a destination and conflict policy, and click **Accept**.

You can also right-click a file or folder in File Explorer and choose **Send with Tethr** after enabling the integration in **Settings**. Launching Tethr with paths while it is already running forwards them to the existing window.

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + ,` | Settings |
| `Ctrl + T` | Transfers |
| `Ctrl + H` | History |

## Security & Privacy

- **Identity & trust:** Persistent keys live in `%LOCALAPPDATA%\Tethr\device.bin` (DPAPI-protected). If a Windows profile is unavailable, Tethr uses a sign-out-scoped `device-session.bin` key and requires confirmation for every connection and transfer. Trust can be revoked at any time in **Settings**; auto-accept is off by default.
- **Local state:** History (capped at 200 entries) and pending queues remain local. Diagnostic exports omit file paths and device names.
- **No cloud dependency:** Tethr never uploads files to a remote service and requires no account or Internet connection.

## Known Limitations

- Binaries are currently unsigned, so Windows SmartScreen may prompt on first launch.
- The custom transfer protocol has not undergone an independent security audit.
- Symlinks and junctions are skipped.
- Modification times are preserved to 1-second precision along with the hidden attribute.
- A single transfer selection is capped at 200,000 items / 32 MiB of metadata.

## Building from Source

### Prerequisites

- Windows x64
- [Rust](https://rustup.rs/) (stable, Edition 2024)
- Visual Studio C++ Build Tools
- Windows SDK

### Build and Run

```powershell
# Run in release mode
cargo run --release
```

### Test and Benchmark

```powershell
# Format check and lint
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings

# Run UI and encrypted loopback tests
cargo test --all-targets

# Run local encrypted 128 MiB loopback throughput benchmark
cargo test --release --test loopback file_throughput -- --ignored --nocapture
```

### Package a Release

```powershell
# Build standalone Tethr.exe, portable ZIP, and SHA256SUMS.txt in target/distribution
./packaging/Build.ps1
```

Pushing a `v*` tag triggers the release workflow, which runs the test suite, builds the Windows artifacts, and publishes them to GitHub Releases.

## Project Structure

```text
src/
├── main.rs          # Desktop entry point, window setup, single-instance forwarding
├── lib.rs           # Shared crate setup and bundled font registration
├── network.rs       # Discovery, pairing, TLS sessions, and transfer orchestration
├── identity.rs      # Device certificates, DPAPI key storage, and trust verification
├── adapters.rs      # Network adapter and link-kind discovery
├── lanes.rs         # Parallel transfer streams
├── shell.rs         # Windows tray, notifications, Explorer menu, and startup
├── prefs.rs         # Settings, history, and local state
├── transfer/        # Manifest handling, sending, receiving, hashing, metering
├── views/           # GPUI interface: connection, transfer, history, settings
└── app/             # Application state, actions, and events
tests/
└── loopback.rs      # Encrypted end-to-end, resume, conflict, and performance tests
assets/              # Brand lockups, icons, and bundled Inter font
packaging/           # Windows build and distribution script
```

## Contributing

Contributions are welcome! To get started:

1. Fork the repository and create a feature or fix branch.
2. Make your change with tests where appropriate.
3. Run `cargo fmt --all`, `cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --all-targets`.
4. Open a pull request describing the change clearly and why it is needed.

For bugs or feature requests, open an [issue](https://github.com/qaizxr/tethr/issues) with steps to reproduce and your Windows version. Please report suspected security vulnerabilities privately through the repository's **Security → Report a vulnerability** flow rather than opening a public issue.

## License

Released under the [MIT License](LICENSE). The bundled Inter font is licensed under the [SIL Open Font License 1.1](assets/inter-OFL.txt).

## Acknowledgements

- UI built with [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui) and [GPUI Kit](https://crates.io/crates/gpui-kit).
- Cryptography and verification powered by [rustls](https://github.com/rustls/rustls), [ring](https://github.com/briansmith/ring), and [BLAKE3](https://github.com/BLAKE3-team/BLAKE3).
- Interface typeface: [Inter](https://rsms.me/inter/).
