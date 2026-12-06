<p align="center"><img src="gui/ui/logo.png" width="96" alt="periwire"></p>

# PeriWire

[![CI](https://github.com/ImYourBoyRoy/periwire/actions/workflows/ci.yml/badge.svg)](https://github.com/ImYourBoyRoy/periwire/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE) [![Latest release](https://img.shields.io/github/v/release/ImYourBoyRoy/periwire)](https://github.com/ImYourBoyRoy/periwire/releases)

**Plug a USB device into one computer, use it on another.** periwire forwards USB devices over your network so a
flash drive, iPad, webcam, security key or dongle that is physically attached to *computer A* shows up on *computer B*
as if it were plugged in there — natively, with its own drivers.

- **One program, both roles.** The same daemon shares your local devices *and* uses other computers' devices.
- **Safe by default.** Computers pair by certificate fingerprint (mutual TLS, no passwords, no accounts, no cloud).
  Nothing is shared until you share it. Ejecting unmounts first; "force" is a deliberate choice.
- **Self-contained.** One binary per OS. libusb is built in; nothing else to install on the computer that shares.
- **Three equal front ends:** a command line, an [MCP server](docs/MCP.md) for AI assistants, and a desktop app with a
  tray icon. All three drive the same local [control API](docs/API.md).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/img/overview-dark.webp">
    <img src="docs/img/overview-light.webp" alt="The PeriWire desktop app: an overview of shared devices, imported devices, throughput and active connections" width="880">
  </picture>
</p>
<p align="center"><sub>The desktop app in its built-in demo mode (simulated devices). The command line and the <a href="docs/MCP.md">MCP server</a> do the same things.</sub></p>

> Status: early (0.1). Verified end to end on Linux, macOS (import works with the host-controller entitlement or SIP
> relaxed) and Windows Server 2025 (the signed driver is carried inside `periwire.exe` and installed with one click).
> See [platform status](docs/PLATFORMS.md) and [what is tested](docs/TESTING.md).

## Quick start (two computers, 3 minutes)

Install the `periwire` binary on both (see [Install](#install)). Below, **A** has the device, **B** wants to use it.

```bash
# on A — start the daemon, find the device, share it
periwire start                       # background daemon (asks for the password once on Linux); or: sudo periwire service install
periwire devices                     # note the device's busid, e.g. 2-2
periwire share 2-2
periwire id                          # A's fingerprint — you'll compare it on B

# on B — start the daemon (on Linux it runs as root to attach devices: `start` asks for the password itself) and pair with A
periwire start                       # if something is missing, `periwire doctor fix` fixes it (kernel module, root daemon, ...)
periwire trust host A.local          # shows A's fingerprint; compare with A's `periwire id`, answer y
periwire id                          # B's fingerprint…

# back on A — trust B (paste B's fingerprint)
periwire trust add <fingerprint-of-B> --name B

# on B — use it
periwire remote A.local              # what A shares
periwire attach A.local 2-2          # the device now appears on B
periwire status                      # live overview
periwire detach 2-2                  # safe eject: unmounts, then hands it back
```

Something not working? `periwire doctor` checks everything and tells you how to fix it; `periwire doctor fix` does the fixing (one password prompt) and lists what only you can do.

Prefer clicking? Start the desktop app (`periwire-gui`), it does all of the above: switch devices on to share them,
browse another computer, attach with one click, and see live throughput. Try it risk-free in your browser with the
built-in demo mode: open `gui/ui/index.html` through any static file server.

## The desktop app

Share a device with one switch, connect to another computer with one click, and see what is happening live. Six themes (three dark, three light,
or follow the system), and it fits phones and narrow windows too. All images are the app's demo mode; see [the desktop app](docs/GUI.md).

| Share | Connect |
|:--:|:--:|
| <img src="docs/img/share-dark.webp" alt="Share page: every USB device on this computer with a switch to share it" width="440"> | <img src="docs/img/connect-light.webp" alt="Connect page: browse another computer, attach a device, remembered connections" width="440"> |
| **Trust** | **Windows: one-click driver install** |
| <img src="docs/img/trust-dark.webp" alt="Trust page: your fingerprint, trusted computers and the pairing flow" width="440"> | <img src="docs/img/windows-driver-light.webp" alt="Windows: a one-time setup banner with an Install driver button" width="440"> |

<p align="center"><img src="docs/img/themes.webp" alt="The six themes: Clay, Moss and Plum (dark); Linen, Rose and Lagoon (light)" width="880"></p>

## Install

Downloads are on the [releases page](https://github.com/ImYourBoyRoy/periwire/releases). Every package contains both programs: `periwire` (the command line, the
daemon and the MCP server; one self-contained file) and `periwire-gui` (the desktop app with its tray icon).

| Platform | Download | Notes |
|---|---|---|
| Linux (x86_64) | `.deb`, `.AppImage`, or the `.tar.gz` with both binaries | the `.deb` installs `periwire` and `periwire-gui` into `/usr/bin` |
| macOS (Apple silicon and Intel) | `.dmg`, or the `.tar.gz` | not notarised yet: right-click > Open the first time. Importing devices needs Apple's USB host-controller entitlement or a Mac with SIP relaxed; sharing a device works everywhere ([macOS notes](docs/MACOS.md)) |
| Windows (x86_64) | `-setup.exe` installer, or the portable `.zip` | the signed USB driver is inside `periwire.exe`; the app installs it with one click |

Check a download against `SHA256SUMS.txt` on the release page, and where it came from with
`gh attestation verify <file> --repo ImYourBoyRoy/periwire` (each release also carries a dependency list, `periwire.cdx.json`;
see [SECURITY.md](SECURITY.md#verifying-a-download)). To build from source (Rust, see `rust-toolchain.toml`):

```bash
cargo build --release                      # -> target/release/periwire   (CLI, daemon, MCP server)
cargo build --release -p periwire-gui        # -> target/release/periwire-gui (desktop app; needs the system webview, see docs/GUI.md)
```

**One-line install** (downloads the release, checks its SHA-256, unpacks it and runs `periwire self-install`; undo with `periwire self-uninstall`):

```bash
curl -fsSL https://github.com/ImYourBoyRoy/periwire/releases/latest/download/install.sh | sh      # Linux, macOS
```
```powershell
irm https://github.com/ImYourBoyRoy/periwire/releases/latest/download/install.ps1 | iex            # Windows (PowerShell)
```

Keep it current with `periwire self-update` (or the app's *Install update* button); `periwire update` only checks. A copy that was not installed from a package gets the `periwire`
command in every shell with `periwire self-install` ([CLI reference](docs/CLI.md#periwire-self-install--y---dry-run---no-shell--periwire-self-uninstall--y)).

Run the daemon as a service so it starts at boot: `sudo periwire service install` (Linux/systemd), or
`periwire service print` for the launchd/systemd definition. Whenever a daemon runs (from a terminal, as a service, or started by an AI assistant) a taskbar icon appears;
closing the desktop app's window hides it to that icon ([how it works](docs/GUI.md#run)). Turn it off with `--no-tray`.

## Updating

Update the way you installed, then **restart the daemon**: a daemon that was already running keeps the old program in memory until it is restarted, so an updated command line talking to an old daemon is the most common reason an update "didn't take".

| Installed with | Update with |
|---|---|
| the desktop app | **Settings → Check for updates → Install** (the app restarts into the new version, and so does a daemon the app started) |
| a copy you unpacked, the install script, or the AppImage | `periwire self-update` (checks the download's SHA-256 first; `--dry-run` shows the steps) and then **restarts the daemon by itself** |
| the `.deb` | install the new `.deb` (`sudo apt install ./periwire_X.Y.Z_amd64.deb`) |
| the macOS `.dmg` | drag the new *PeriWire* over the old one in Applications |
| Windows installer | run the new `-setup.exe`; or `periwire self-update` for a copy that is not from the installer |
| an AI assistant | `periwire_update_check` says whether a newer release exists; installing stays your decision (run one of the above) |

After `periwire self-update` the daemon has been restarted already (it prints the new version and process); after any other kind of update run **`periwire restart`**
(a root daemon keeps its rights; a service is restarted by its service manager). Confirm with `periwire --version` and `periwire status` (or `periwire doctor`): both warn when the daemon is older than the program you are running,
and `periwire doctor fix` restarts it. Check nothing is shared or attached first (`periwire status`): restarting returns devices to their computer for a moment. `--no-restart` leaves the old daemon running.

Do not copy the new program over the old one by hand while the daemon runs: on Windows the running file is locked and a half-replaced copy is worse than none, and on every system the daemon keeps running the old code anyway.
If you must, `periwire stop` first, replace `periwire` **and** `periwire-gui` together, then `periwire start`. Your identity, trusted computers and settings are not touched by any of this.

## What it can do

| | |
|---|---|
| Share / unshare devices | `periwire share`, `unshare`, per-device switches in the app |
| Use a remote device | `periwire attach`, with `--auto` to reconnect after drops and reboots |
| Read-only mode | `attach --read-only` or the switch in the app write-protects USB storage; `share --read-only` does it for everyone who imports it ([security](docs/SECURITY.md)) |
| Windows driver | `periwire driver install` (or the Install button): the signed virtual USB driver is built into the program |
| Safe eject | `periwire detach` flushes and unmounts first; refuses if files are open unless `--force` |
| Take a device back | `periwire kick` / "Disconnect" — abrupt, the other side loses it immediately |
| Pairing | fingerprint trust (`trust host`, `trust add`), no CA, no passwords |
| Connection check | `periwire linktest HOST [busid]` measures delay, jitter and speed and says whether the link is good enough for a camera, a microphone or a drive; attaching a camera or audio device runs a quick one first and warns |
| Cameras and audio | webcams and USB audio are carried live (isochronous transfers); verified with a webcam on Linux, see [platform notes](docs/PLATFORMS.md#cameras-and-audio-isochronous-devices) |
| Health & diagnostics | `periwire doctor` (and `doctor fix`), `status`, `logs -f`, `watch` |
| Daemon | `periwire start`, `restart`, `stop`; `periwire service install` to keep it running across reboots |
| Automation | `--json` on every command, exit codes, [MCP server](docs/MCP.md), [control API](docs/API.md) |

## Documentation

| Guide | |
|---|---|
| [Getting started](docs/GETTING-STARTED.md) | Step-by-step for the common situations (same LAN, across VLANs/subnets, into a VM) |
| [CLI reference](docs/CLI.md) | Every command, option, output and exit code |
| [MCP server](docs/MCP.md) | Let an AI assistant manage devices; the tool list and safety rules |
| [Desktop app](docs/GUI.md) | Running, building, demo mode, tray behaviour |
| [Control API](docs/API.md) | The JSON protocol the CLI, MCP and GUI share |
| [Architecture](docs/ARCHITECTURE.md) | How it works: USB/IP, TLS, libusb, the daemon |
| [Security model](docs/SECURITY.md) | What is protected, what is trusted, what is not |
| [Platforms](docs/PLATFORMS.md) · [macOS](docs/MACOS.md) | What works where, and the macOS importer |
| [Testing status](docs/TESTING.md) | What is verified on real machines and the checklist for the next round |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Symptoms and fixes |
| [Development](docs/DEVELOPMENT.md) | Building, testing, the lab scripts |
| [Releasing](docs/RELEASING.md) | How a release is made, and the download names the website relies on |
| [AGENTS.md](AGENTS.md) · [llms.txt](llms.txt) | The shortest path for AI assistants and coding agents |
| [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security policy](SECURITY.md) | |

---

## Advanced

**How a device travels.** The sharing side opens the device with libusb (so it works on any OS), and speaks the
[USB/IP](https://docs.kernel.org/usb/usbip_protocol.html) protocol over a mutually authenticated TLS 1.3 connection
(port 3241). The using side hands that stream to the OS's virtual USB host controller: on Linux the kernel's
`vhci_hcd`, on macOS a virtual controller created through `IOUSBHostControllerInterface`. The device enumerates with
its real descriptors and the normal driver binds — storage mounts, cameras stream, HID works. Live streams (webcam video, microphones, speakers) are
carried as isochronous transfers: the sharing side keeps reading a camera ahead so a late request loses nothing, but the computer using it only
queues about 20 ms, so such a device needs a quick link (under about 10 ms round trip: a wired LAN or good Wi-Fi, not a VPN across the country).
`periwire linktest` measures that for you; see [cameras and audio](docs/PLATFORMS.md#cameras-and-audio-isochronous-devices).

**Network paths.** It is plain TCP, so same-subnet, routed (cross-VLAN) and VM setups work wherever TCP port 3241 can
reach the sharing computer. For VMs you do not need hypervisor USB passthrough: run the daemon *inside* the guest and
attach over the virtual network. Internet use needs a port forward or a VPN/overlay (Tailscale, WireGuard); a relay is
on the roadmap.

**Performance.** Throughput is bounded by round trips: mass-storage commands cost three sequential exchanges, so a
5 ms Wi-Fi link yields roughly 7–8 MB/s for a USB stick, while loopback reaches >100 MB/s and wired Ethernet far more.
Latency matters more than bandwidth.

**Files and environment.** Identity, trust list and config live in `~/.config/periwire` (Linux), `~/Library/Application
Support/periwire` (macOS) or the directory in `PERIWIRE_HOME`. The daemon's control socket is `/run/periwire/periwire.sock`
(root), `$XDG_RUNTIME_DIR/periwire.sock` (user) or `PERIWIRE_SOCKET`. `PERIWIRE_TRACE=1` prints every URB.

**Configuration** (`config.json`): `export.enabled`, `export.listen`, `shares[]`, `connections[]` (the remembered
imports, `auto` flag), `export.isochronous` (carry camera and audio devices; on by default, `PERIWIRE_ISO=0` turns it off for one run), `update_check` (the app's automatic check for a newer release; `periwire update` checks by hand). Edit through the CLI/app, not by hand while the daemon runs.

## License

MIT — see [LICENSE](LICENSE).

## Author

Made by [ImYourBoyRoy](https://github.com/ImYourBoyRoy). Source and issues: [github.com/ImYourBoyRoy/periwire](https://github.com/ImYourBoyRoy/periwire).
