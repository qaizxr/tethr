# Tethr for Windows

Move files. At wire speed.

[Brand guidelines and logo files](docs/brand.md)

Tethr is a local transfer application for Windows x64. Both laptops run the same program. The executable stores settings, history and a Windows-user-protected identity in %LOCALAPPDATA%\Tethr. No accounts or Internet services are needed.

## First transfer

1. Run Tethr.exe on both computers. For an optional per-user install, extract the full ZIP and open Install.cmd. It copies the executable into the user's Programs directory and creates a Start menu shortcut.
2. Connect the laptops with Ethernet. For a direct USB-C connection, use computers and a cable that support USB4 or compatible Thunderbolt networking. Windows must expose an IPv4 network adapter. A USB-C charging cable alone is insufficient. A pair of USB-to-Ethernet adapters is another option.
3. Choose the same connection tile on both computers. Selecting an available tile starts the server. Use Wi-Fi only on a trusted network. If Windows asks for firewall access, allow Tethr on that network.
4. Select a nearby laptop. If discovery takes too long, choose **Connect using IP** on one laptop and enter the address and port displayed on the other laptop’s search screen. Both devices need to be on the same subnet. Automatic discovery uses the same port on both laptops, by default TCP and UDP 47321.
5. Compare the six digits on both screens in person. Decline if the codes differ. After pairing, choose **Send files**, add files or folders, review the list and choose **Start transfer**.
6. On the receiving laptop, review the offer and destination, choose a conflict policy and click **Accept**. **Receive files** shows the save location while you wait. The default policy keeps both copies. Compare calculates BLAKE3 hashes for conflicts and shows relative modification times. Use the individual choice buttons to override the shared policy.
7. Open **Transfers** for progress or **History** to review and retry. Closing the window during an active transfer hides it in the Windows tray. Click the Tethr tray icon to restore it.

Use Ctrl + , for Settings, Ctrl + H for History and Ctrl + T for Transfers. Settings includes search and saves valid changes automatically. Under Appearance you can choose the system theme or reduce motion.

## Wi-Fi Direct

On compatible Windows PCs, pair the devices in Windows first. Choose **Wi-Fi Direct** on the home screen and select the paired PC. Tethr waits for Windows to supply the direct link's IPv4 adapter, then starts the usual discovery and code comparison. If the other PC already has the direct adapter active, it can also select that adapter. If no device appears or Windows does not provide IPv4, use a shared Wi-Fi network or Ethernet. Stopping Tethr's server releases its direct session.

## Recovery and privacy

- If Windows cannot create a profile-protected key because the profile is missing, Tethr uses Windows logon encryption for a temporary key in `device-session.bin`. It expires at sign-out. Tethr requires confirmation for each connection and transfer involving a temporary identity. An existing `device.bin` must unlock successfully. Tethr never replaces it with a temporary key.

- Incomplete data remains in the destination's .tethr-partials folder. Resume with the same sender, source path and destination. The sender checks the saved prefix before using it. A different prefix makes the file restart. The receiver verifies the completed file before publishing it.
- Pending sends are saved locally and may run again when you restart the server and reconnect to the same paired device. Remove unwanted entries in Transfers. An offer may need fresh approval. Use Skip or Compare to avoid duplicating already completed files on a batch retry.
- If a cable is removed, Tethr watches for the same wired adapter. Wi-Fi requires a manual selection. If the new address or firewall prevents rediscovery, reconnect by IP. Disk errors and failed checksums can require a manual retry. Settings can discard unfinished downloads in the current destination.
- Trust is bound to device certificates. Forget a device in Settings to require fresh pairing. Auto-accept is off by default. It applies to all trusted devices and uses Keep both. Trust only computers you control. Device names are visible to peers on the selected subnet during discovery.
- Transfer history and pending source paths are local to your Windows profile. History is capped at 200 records. The diagnostic export omits file paths and device names. Clearing history does not remove your files or the transfer queue.
- To uninstall, turn off Explorer integration and sign-in startup in Settings. Exit Tethr, remove the shortcut and executable. Removing the local profile also resets trust and history.

## Performance and limitations

Link speed is the adapter's advertised rate. **Speed test** measures one encrypted TCP stream in one direction. The optional destination drive test writes a temporary 128 MiB file. Operating-system caching can affect its read result.

Transfers run without a bandwidth cap. When files of 64 KiB or larger total at least 8 MiB, Tethr opens up to four parallel streams. It adjusts large-file chunks between 512 KiB and 4 MiB as the send queues fill and drain. Tethr uses recent speed tests and transfers of at least 32 MiB of encoded data to estimate each peer's speed. At 350 MiB/s or above it skips compression. Otherwise it samples large files and stops compressing a file when a chunk saves 10% or less. Measurements expire after two minutes or on disconnect.

Tethr reads and hashes groups of small files in parallel. After success, paired peers can reuse their encrypted control connection for up to 15 seconds. Each batch still follows the receiver's approval settings. The receiver can verify a file or stage up to 32 small files while receiving the next group. For new files of at least 16 MiB, it reads back and hashes saved blocks while later blocks arrive. Resumed files get a full verification pass. Every file must pass its final BLAKE3 check before publication.

Progress counts file data transferred during this attempt. Skipped files and verified resume prefixes do not add to the speed or remaining bytes. Rates use uncompressed file sizes. The ETA covers the remaining data transfer. Tethr shows a separate verification state until the receiver confirms success. The completed average includes verification and excludes approval waits and pauses.

Run `cargo test --release --test loopback file_throughput -- --ignored --nocapture` to time five encrypted 128 MiB transfers on one PC. Each sample includes connection setup, file I/O and verification. Compare medians using the same build profile. To measure the physical link, send the same large file between two PCs over each adapter and time through verification.

This build is a local preview. Validate it with copies of important files. Physical laptop-to-laptop performance, very large transfers, low-space recovery, firewall profiles and sleep/wake behaviour need hardware testing. The custom protocol has no independent security audit. The installer and application are unsigned. Metadata preservation covers modification time to the second and the hidden flag. Links and junctions are skipped. One selection is limited to 200,000 items and 32 MiB of serialized metadata.

## Development

Use Windows x64 with Rust stable, the Visual Studio C++ build tools and a Windows SDK.

- `cargo run --release` launches the application.
- `target\debug\tethr.exe --snap out.png --scene settings` renders a headless snapshot for design checks. Use `search`, `manual`, `nearby`, `pairing`, `offer`, `progress`, or `activity` to preview stages of a transfer with sample data. See [src/scenes.rs](src/scenes.rs) for all scenes.
- `cargo test --all-targets` runs the Rune headless-runtime and encrypted loopback tests.
- `packaging/Build.ps1` builds the portable binary and ZIP.

See [DESIGN.md](DESIGN.md) for the agreed product goals and test plan. Windows describes the supported USB link in [USB4 interdomain connections](https://learn.microsoft.com/en-us/windows-hardware/design/component-guidelines/usb4-interdomain-connections). TLS session binding uses the exporter described in [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266.html).
