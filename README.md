<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/brand/lockup-light.svg" />
    <img alt="Tethr" src="assets/brand/lockup-dark.svg" width="200" />
  </picture>

  <p><strong>Direct, encrypted local file transfers for Windows.</strong></p>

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
</div>

Tethr transfers files and folders directly between Windows x64 PCs over Ethernet, USB4 / Thunderbolt networking, Wi-Fi, or Wi-Fi Direct. Both machines run the same standalone executable—no accounts, cloud relays, or Internet connection required.

## Highlights

- **Direct transport:** Supports wired Ethernet, USB4/Thunderbolt interdomain links, local Wi-Fi, and Windows Wi-Fi Direct.
- **Verified TLS 1.3:** Protects device keys with Windows DPAPI in `%LOCALAPPDATA%\Tethr`, binds sessions via [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266.html), and requires an in-person 6-digit code match before pinning trust.
- **High throughput:** Uses up to 4 parallel TCP streams, adaptive 512 KiB–4 MiB chunks, selective Zstandard compression, parallel small-file hashing, and pipelined BLAKE3 verification.
- **Safe resume & conflicts:** Offers *Keep both*, *Replace*, *Skip*, and *Compare* (with BLAKE3 hashes) globally or per file. Partial files stage in `.tethr-partials` and are never published until verified.
- **Single portable binary:** Native Rust + GPUI desktop app with drag-and-drop, tray minimize, built-in network/drive speed tests, and zero external runtime dependencies.

## Download

Download the latest release from [GitHub Releases](https://github.com/qaizxr/tethr/releases/latest):

- `Tethr.exe` — Standalone Windows x64 executable (static CRT)
- `Tethr-Windows-x64.zip` — Portable archive with `Tethr.exe` and licenses
- `SHA256SUMS.txt` — SHA-256 verification checksums

Run `Tethr.exe` directly on both PCs, or place it in a folder such as `%LOCALAPPDATA%\Programs\Tethr` and create a shortcut. To uninstall, turn off Explorer integration and sign-in startup in **Settings**, delete the binary, and optionally remove `%LOCALAPPDATA%\Tethr`.

## Usage

1. **Connect both PCs** via Ethernet, a USB4/Thunderbolt networking cable (see [USB4 interdomain connections](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/usb4-interdomain-connections)), or the same trusted Wi-Fi network. Standard USB-C charging cables do not expose a network adapter.
2. **Open the same connection tab** (**Wi-Fi**, **Ethernet**, or **Thunderbolt**) on both machines. Discovery uses TCP/UDP `47321` by default on the same subnet; you can also pair manually via **Connect using IP**. For **Wi-Fi Direct**, pair the PCs in Windows first, then pick the paired laptop under **Wi-Fi → Wi-Fi Direct**.
3. **Compare the 6-digit code** in person on both screens to verify and trust the peer.
4. **Send & receive:** Drag and drop or browse files and folders, then click **Start transfer**. On the receiving PC, review the offer, choose a destination and conflict policy, and click **Accept**.

| Shortcut | Action |
| --- | --- |
| `Ctrl + ,` | Settings |
| `Ctrl + T` | Transfers |
| `Ctrl + H` | History |

## Security & Notes

- **Identity & trust:** Persistent keys live in `%LOCALAPPDATA%\Tethr\device.bin` (DPAPI-protected). If a Windows profile is unavailable, Tethr uses a sign-out-scoped `device-session.bin` key and requires confirmation for every connection and transfer. Trust can be revoked anytime in **Settings**; auto-accept is off by default.
- **Local state:** History (capped at 200 entries) and pending queues remain local; diagnostic exports omit file paths and device names.
- **Current limitations:** Binaries are currently unsigned (Windows SmartScreen may prompt on first launch) and the custom protocol has not had an independent security audit. Symlinks and junctions are skipped, modification times are preserved to 1-second precision along with the hidden attribute, and a single transfer selection is capped at 200,000 items / 32 MiB of metadata.

## Building from Source

Requires Windows x64, [Rust](https://rustup.rs/) (stable, Edition 2024), Visual Studio C++ Build Tools, and the Windows SDK.

```powershell
# Run in release mode
cargo run --release

# Run UI and encrypted loopback tests
cargo test --all-targets

# Run local encrypted 128 MiB loopback throughput benchmark
cargo test --release --test loopback file_throughput -- --ignored --nocapture

# Build standalone Tethr.exe, portable ZIP, and SHA256SUMS.txt in target/distribution
./packaging/Build.ps1
```

## License

Released under the [MIT License](LICENSE). The bundled Inter font is licensed under the [SIL Open Font License 1.1](assets/inter-OFL.txt).
