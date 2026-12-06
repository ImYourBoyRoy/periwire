# PeriWire for AI assistants and coding agents

PeriWire shares USB devices between computers over the network. This file is the shortest path to using it, or to working
on its code.

## Use it (you are an assistant helping a user)

Install the program from the [releases page](https://github.com/ImYourBoyRoy/periwire/releases), then connect:

```bash
claude mcp add periwire -- periwire mcp        # Claude Code
# any MCP client: { "mcpServers": { "periwire": { "command": "periwire", "args": ["mcp"] } } }
```

The MCP server talks to the local daemon. If it is not running, `periwire_start` starts it (as root on Linux; the system's own prompt asks the user for the password), or `sudo periwire service install` keeps it running. Start with these tools:
`periwire_status` (what is going on), `periwire_doctor` (problems and how to fix them; `periwire_doctor_fix` does the fixing: show the user its plan first, it needs `confirmed_by_user`), `periwire_list_devices`,
`periwire_list_remote {addr}`, then `periwire_share` / `periwire_attach` / `periwire_eject` (`periwire_link_test {addr, busid?}` measures the link first). Every CLI command takes
`--json`; `periwire api` lists the control API methods.

**Rules that matter:**
- Never set `confirmed_by_user` (trust a computer, install the Windows driver, reset identity) unless the user has just
  confirmed it. For trust, they must compare the fingerprint with `periwire id` on the other computer.
- To update PeriWire, see the README's *Updating* section: the user runs `periwire self-update` (or the app's *Install* button, the new package…), which restarts the daemon too (`periwire restart` after any other kind of update); never swap program files by hand under a running daemon. `periwire_update_check` only reports; `periwire_doctor` flags a daemon older than the installed program.
- Eject with the default (safe) mode; use `force` only when the user accepts losing unsaved data.
- The tools move connections only; they cannot read, write or format a device.
- On Linux, attaching needs root (`periwire start` / `periwire doctor fix` get it themselves; or `sudo periwire daemon`); on macOS it needs Apple's host-controller entitlement or SIP relaxed
  ([docs/MACOS.md](docs/MACOS.md)); on Windows the driver is installed with `periwire driver install`.
- Webcams and USB audio (isochronous) are carried, but need a quick link (round trip under about 10 ms): run `periwire_link_test {addr, busid}` before attaching one and tell the user the verdict. Verified with a webcam on Linux only; audio, Windows and macOS importing are not verified (macOS cannot import them).

Docs: [MCP](docs/MCP.md) · [CLI](docs/CLI.md) · [getting started](docs/GETTING-STARTED.md) · [troubleshooting](docs/TROUBLESHOOTING.md) ·
[API](docs/API.md) · [security model](docs/SECURITY.md).

## Work on the code

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --exclude periwire-gui
python3 tools/ui-churn.py --check
```

Layout: `crates/usbip-proto` (wire format and the size limits every peer-controlled length is checked against), `crates/periwire` (daemon, `export/` the sharing side, importers, CLI, MCP, doctor),
`crates/periwire-client` (control-API client), `gui/` (Tauri app; frontend is plain HTML/CSS/JS with a demo mode),
`docs/`, `tools/` (dev scripts, not shipped). Details in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) and
[ARCHITECTURE](docs/ARCHITECTURE.md); contribution rules in [CONTRIBUTING.md](CONTRIBUTING.md); release steps and the download names the website relies on in [docs/RELEASING.md](docs/RELEASING.md).

Conventions: everything the UI can do must also exist in the control API, the CLI and an MCP tool; never `kill -9` a daemon that holds
devices; keep files under ~500 lines and functions under ~100; validate anything a peer sends before allocating or indexing with it; never commit `.env`, `tools/lab.env`, `.state/` or `private/`; commit messages are plain text with no attribution trailers.
