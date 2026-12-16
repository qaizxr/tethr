<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/lockup-light.svg" />
    <img alt="Tethr" src="assets/brand/lockup-dark.svg" width="220" />
  </picture>

  <h3>Move files. At wire speed.</h3>

  <p>
    Direct, encrypted local file transfers for Windows x64 over Ethernet, USB4 / Thunderbolt, Wi-Fi, and Wi-Fi Direct — no accounts, relays, or Internet required.
  </p>

  <p>
    <a href="https://github.com/qaizxr/tethr/actions/workflows/ci.yml">
      <img src="https://github.com/qaizxr/tethr/actions/workflows/ci.yml/badge.svg" alt="CI" />
    </a>
    <a href="https://github.com/qaizxr/tethr/releases/latest">
      <img src="https://img.shields.io/github/v/release/qaizxr/tethr?label=release" alt="Latest Release" />
    </a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D6" alt="Windows x64" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT License" />
    </a>
  </p>

  <p>
    <a href="https://github.com/qaizxr/tethr/releases/latest"><strong>Download</strong></a> ·
    <a href="#quick-start">Quick Start</a> ·
    <a href="#building-from-source">Build from Source</a> ·
    <a href="DESIGN.md">Design</a> ·
    <a href="docs/brand.md">Brand Guidelines</a>
  </p>
</div>

---

## Features

- **Direct peer-to-peer transport** — Transfer between two Windows PCs over wired Ethernet, USB4/Thunderbolt networking, Wi-Fi, or Windows Wi-Fi Direct with zero cloud relays or accounts.
- **Verified TLS 1.3 encryption** — Each machine stores a Windows-user-protected device identity in `%LOCALAPPDATA%\Tethr`. First-time connections bind TLS sessions via [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266.html) exporters and require an in-person 6-digit code comparison before pinning trust.
- **Wire-speed transfer engine** — Opens up to 4 parallel TCP streams with adaptive 512 KiB–4 MiB chunks, parallel small-file hashing, selective Zstandard compression, and pipelined BLAKE3 verification.
- **Conflict control & resumable transfers** — Choose *Keep both*, *Replace*, *Skip*, or *Compare* (with BLAKE3 hashes and timestamps) globally or per file. Interrupted transfers resume safely from `.tethr-partials` and never publish unverified bytes.
- **Native Windows desktop experience** — Built in Rust with GPUI (`Direct3D 11`), drag-and-drop support, system tray hiding during active transfers, built-in network & drive speed tests, and a single portable executable.

## Download & Install

Grab the latest build from [GitHub Releases](https://github.com/qaizxr/tethr/releases/latest):

- **`Tethr.exe`** — Standalone Windows x64 executable (statically linked CRT; no runtime installer required).
- **`Tethr-Windows-x64.zip`** — Portable archive containing `Tethr.exe` and license files.
- **`SHA256SUMS.txt`** — Checksums to verify downloads.

Run `Tethr.exe` directly on both laptops, or copy it to a per-user folder such as `%LOCALAPPDATA%\Programs\Tethr` and create a shortcut.

> **Uninstall:** Disable Explorer integration and sign-in startup in **Settings**, exit Tethr, and delete the executable/shortcut. Delete `%LOCALAPPDATA%\Tethr` to reset trusted devices, settings, and history.

## Quick Start

1. **Connect the two PCs**
   - **Ethernet / USB4 / Thunderbolt (fastest):** Connect directly with an Ethernet cable, a pair of USB-to-Ethernet adapters, or a USB4 / Thunderbolt networking cable and PCs that expose a Windows IPv4 adapter (see Microsoft's [USB4 interdomain connections](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/usb4-interdomain-connections)). A standard USB-C charging cable alone cannot establish a network link.
   - **Wi-Fi:** Connect both PCs to the same trusted network.
2. **Discover your peer**
   - Open the matching connection screen (**Wi-Fi**, **Ethernet**, or **Thunderbolt**) on both laptops. Wi-Fi starts scanning automatically; on wired screens, click **Find the other laptop**. Allow Tethr through Windows Firewall when prompted.
   - Automatic discovery uses TCP/UDP port `47321` by default on the same subnet. You can also click **Connect using IP** and enter the address and port shown on the other laptop.
3. **Verify & pair**
   - Compare the 6-digit security code on both screens in person. Decline if the codes do not match.
4. **Send & accept files**
   - Choose **Send files**, drag and drop or browse files and folders, review the queue, and click **Start transfer**.
   - On the receiving laptop, choose a destination and conflict policy (default: *Keep both*) and click **Accept**.
5. **Track transfers**
   - Monitor live throughput and verification in **Transfers**, or review and retry past jobs in **History**. Closing the window during an active transfer minimizes Tethr to the Windows system tray.

### Wi-Fi Direct

On compatible Windows PCs, pair both laptops in Windows first, then open **Wi-Fi → Wi-Fi Direct** in Tethr and select the paired device. Tethr waits for Windows to bring up the direct IPv4 adapter and proceeds with standard discovery and 6-digit code pairing. Stopping Tethr's server releases the Wi-Fi Direct session.

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + ,` | Open Settings |
| `Ctrl + T` | Open Transfers |
| `Ctrl + H` | Open History |

## Performance & Transfer Pipeline

- **Adaptive parallelism & chunking:** Files ≥ 64 KiB totaling at least 8 MiB use up to 4 parallel streams, scaling chunks between 512 KiB and 4 MiB as send queues fill and drain.
- **Selective compression:** Recent peer speed estimates (valid for 2 minutes or until disconnect) skip compression automatically at ≥ 350 MiB/s. On slower links, large files are sampled and compression stops if a chunk saves ≤ 10%.
- **Overlapped verification:** Small files are read and hashed in parallel and staged in batches of up to 32; new files ≥ 16 MiB overlap disk readback hashing with incoming blocks. Every file must pass a full BLAKE3 check before publication.
- **Accurate metrics:** Progress and rates reflect uncompressed payload bytes moved in the current attempt (excluding skipped files and verified resume prefixes). A dedicated verification state is shown until the receiver confirms integrity.
- **Built-in Speed Test:** Measures an encrypted TCP stream in one direction, with an optional 128 MiB temporary destination drive benchmark.

To run the local encrypted loopback throughput benchmark (five 128 MiB transfers including connection setup, disk I/O, and verification):

```powershell
cargo test --release --test loopback file_throughput -- --ignored --nocapture
```

## Security, Recovery & Privacy

- **Device identity:** Keys are protected with Windows DPAPI in `%LOCALAPPDATA%\Tethr\device.bin`. If a Windows profile is unavailable, Tethr falls back to a logon-scoped temporary key (`device-session.bin`) that expires at sign-out and requires manual confirmation on every connection and transfer. An existing `device.bin` is never silently replaced.
- **Trust management:** Trust is bound to device certificates and can be revoked anytime in **Settings**. Auto-accept is disabled by default (when enabled, it applies only to trusted devices using *Keep both*). Device names are visible to peers on the selected subnet during discovery.
- **Interruption recovery:** Partial transfers stay in `.tethr-partials` inside the destination folder. On resume, the sender validates the saved prefix before continuing (restarting the file if it differs), and the receiver runs a full BLAKE3 verification before publishing. Wired adapters are watched automatically on reconnect; Wi-Fi requires manual reselection.
- **Local-only data:** Transfer history (capped at 200 entries) and pending queues stay strictly on your machine. Diagnostic exports omit file paths and device names.

## Current Limitations

- **Preview status:** Validate with copies of important files. Multi-laptop hardware rates, very large transfers, low-space recovery, firewall edge cases, and sleep/wake behavior require real-hardware testing.
- **Unsigned binary & audit:** Release executables are currently unsigned (Windows SmartScreen may prompt on first run), and the custom transport protocol has not undergone an independent security audit.
- **Filesystem scope:** Preserves modification times (1-second precision) and the hidden attribute. Symlinks and junctions are skipped. A single transfer selection is capped at 200,000 items and 32 MiB of serialized metadata.

## Building from Source

### Prerequisites

- Windows x64
- [Rust](https://rustup.rs/) (stable, Edition 2024)
- Visual Studio C++ Build Tools & Windows SDK

### Commands

```powershell
# Launch the desktop application
cargo run --release

# Run GPUI UI tests and encrypted loopback transport tests
cargo test --all-targets

# Build standalone Tethr.exe, portable ZIP, and SHA256SUMS.txt in target/distribution
./packaging/Build.ps1
```

See [DESIGN.md](DESIGN.md) for product architecture, design goals, and validation scope, and [docs/brand.md](docs/brand.md) for logo usage and icon regeneration.

## License

Tethr is licensed under the [MIT License](LICENSE).  
The bundled Inter typeface is licensed under the [SIL Open Font License 1.1](assets/inter-OFL.txt).
