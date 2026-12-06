# Desktop app

`periwire-gui` is a [Tauri 2](https://tauri.app) app: a window plus a tray (menu-bar / system-tray) icon that mirrors the
daemon in real time. It is a control panel only — the **daemon does the work**, so devices keep flowing when the window
is closed and the app can be restarted any time.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="img/overview-dark.webp">
    <img src="img/overview-light.webp" alt="Overview page in the desktop app" width="860">
  </picture>
</p>

## What you get

- **Overview** (above) — live tiles (shared, imported, throughput), an animated topology map, and every active connection with
  speed graphs and Eject / Disconnect buttons.
- **Share** — every USB device on this computer with a switch; "in use by …" and "mounted here" shown on the card.

  <img src="img/share-dark.webp" alt="Share page" width="760">
- **Connect** — browse another computer, attach with one click, optional automatic reconnect, remembered connections. **Check connection** measures the link (delay, jitter, speed) and says in plain words whether it is good enough for a camera, a microphone or a drive;
  a camera or audio device's card shows what it needs and has its own *Check link* button, and attaching one runs a quick check first and shows a warning when the link is weak.

  <img src="img/connect-light.webp" alt="Connect page" width="760">
- **Trust** — your fingerprint (with a visual identicon), trusted computers, and a guided "read fingerprint → compare →
  trust" flow.

  <img src="img/trust-dark.webp" alt="Trust page" width="760">
- **Health** — the `doctor` checks with fixes, and **Fix automatically** when some can be fixed by a program (`periwire doctor fix`: it asks the system for your password once, through the desktop's own dialog; trusting computers stays your decision). **Activity** — the live daemon log.

  <img src="img/health-light.webp" alt="Health page" width="370"> <img src="img/activity-dark.webp" alt="Activity page" width="370">
- **Tray** — icon turns green while anything is connected and amber when the daemon is down; the menu lists imported
  devices with one-click *Eject*, shared devices in use with *Disconnect*, and *Start daemon* when it is not running.
  Closing the window hides it to the tray; the tray menu quits (see *Quitting* below).
- The icon shows whenever a daemon runs, however it was started (see *The taskbar icon follows the daemon* below). Closing the window hides the app to the icon.
- If the daemon is not running the app offers *Start daemon* (and, on Linux, *Start with admin rights* via `pkexec`).
- **Settings** (the last page; the version line at the bottom of the sidebar opens it):
  - *Daemon:* what is running and with which rights, and a switch **Off / As me / Administrator**. Opening the app starts the daemon with the app's own rights (no prompt, no setup); *Off* stops it and keeps it from starting with the app; *Administrator* restarts it
    with administrator rights through the system's own prompt (polkit, the macOS password dialog, UAC), which it needs to import devices on Linux and macOS. *Install service* / *Remove service* put the daemon in the background (systemd, launchd, a scheduled task) so it runs when the app is closed
    and at boot; it asks the system for your password, only you can control it, and the page shows whether it is installed and running. The app writes the daemon's output to `daemon.log` in the config folder.
  - *Updates:* *Check for updates* asks GitHub (one request, nothing else is sent) and a switch turns the automatic check (every few hours) off. When a newer release exists the sidebar line, the page's badge and a banner say so;
    **Install** runs `periwire self-update`, which checks the download's SHA-256 before it replaces anything, then the app **restarts into the new version** (and so does a daemon this app started; a daemon started another way is restarted by `self-update` itself).
    When the daemon's version still differs from the app's, the page says so and offers **Restart daemon** (`periwire restart`). A copy installed from a package (`.deb`) or the macOS disk image is not changed by the app: the page says how to update it and opens the download page.
  - *Terminal command:* whether `periwire` is on your PATH, with *Set up* / *Undo* (`periwire self-install` / `self-uninstall`: PATH and shell profiles).
- Keyboard: `1`–`7` switch pages, `Esc` closes dialogs. Follows the OS light/dark setting; respects reduced motion.

- **Names people recognise.** Devices show their label (hover a card and click the pencil to rename one), or product name, plus a
  kind such as *Storage drive*, *Android device*, *iPad*, *Apple device in DFU mode*. Connection cards show the same, with the raw
  ids tucked behind a click. Computers you browse show the names *they* report.
- **Fits any screen.** Sidebar → icon rail → bottom tab bar on phones and narrow windows; cards reflow to one column.

  <img src="img/mobile-dark.webp" alt="The app on a phone-sized screen" width="260">
- **Reset fingerprint** lives at the bottom of Trust.

## Run

```bash
cargo run --release -p periwire-gui            # development
target/release/periwire-gui --hidden           # start minimised to the tray (autostart entries)
```

**The taskbar icon follows the daemon.** The icon belongs to this app, so whenever a daemon starts (from a terminal, by `sudo`, from the
MCP setup, by the app itself) it starts the app in tray-only mode (`--hidden --follow-daemon`): no window, just the icon, which leaves
again when that daemon stops unless you opened the window. The app allows one instance, so nothing doubles. A daemon running as a
system service has no desktop of its own: `periwire service install` also adds an autostart entry (`/etc/xdg/autostart/periwire-tray.desktop`)
that shows the icon at login. Turn it off with `periwire daemon --no-tray` or `PERIWIRE_NO_TRAY=1`. Closing the window hides it to the
icon; the icon's menu has *Open* and *Quit the app* (the daemon keeps running). On a desktop without a tray the window simply closes the app.

**Quitting.** Whoever started the daemon decides what happens to it. A daemon this app started (*Start daemon* in the window or the tray)
belongs to the app: the tray's first quit entry is *Quit and stop the daemon*, which asks it to stop (it ejects what was imported and hands
shared devices back) before the app leaves, and says how many devices in use that disconnects. A daemon started from a terminal, as a service
or by an AI assistant belongs to that; *Quit the app (the daemon keeps running)* is the first entry and *Quit and stop the daemon* is there
when you want it. Closing the window never stops anything, it only hides the app. On a desktop with no tray, closing the window quits the
app and stops a daemon the app started.

**Finding the app again.** Installing is enough; nobody has to run a command first:
- Linux `.deb`: a launcher entry (*PeriWire*, searchable by "usb", "network", "ipad"…) and icons in all sizes go in the system menu.
- Linux AppImage or unpacked tarball: the first time the app starts it adds the same entry and icon under `~/.local/share` (nothing
  system-wide), pointing at the file it ran from; moving the file updates the entry on the next start, deleting it hides the entry.
  It steps aside when a package or a system-wide entry provides one. `periwire-gui --register-launcher` does only this and exits;
  `PERIWIRE_NO_LAUNCHER=1` turns it off. The same start also gives you the `periwire` command: a link in `~/.local/bin` (for an AppImage, to a copy of the
  program in `~/.local/share/periwire/bin`), unless a `periwire` is already on the PATH. The `.deb` installs `/usr/bin/periwire` itself.
- Windows installer: a Start-menu shortcut (and, if ticked on the last page, a Desktop shortcut). macOS: drag *PeriWire* to Applications
  from the disk image; it then shows in Launchpad.

The app finds the daemon's socket automatically (`PERIWIRE_SOCKET` overrides). It looks for the `periwire` binary next to
itself, then in `PATH`, when asked to start the daemon.

## Build dependencies

Linux: `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev`
(Debian/Ubuntu names). macOS and Windows use the system webview and need nothing extra.
Installers/bundles (`.deb`, `.AppImage`, `.dmg`, Windows `-setup.exe`) need the Tauri CLI: `cargo install tauri-cli --version "^2"`,
then `cd gui/src-tauri && cargo tauri build`. The icons are generated from the artwork in `images/` (the app icon as PNG and SVG, and the bare mark): edit that, then run
`python3 tools/make-icons.py` (needs `playwright` and `pillow`). It writes every size, the `.ico`, the `.icns` and the three tray glyphs.

## Demo mode (no daemon, no devices)

The UI in `gui/ui/` is plain HTML/CSS/JS. Served by any static server and opened in a browser it runs against a
built-in **simulated daemon** (fake devices and traffic), which is safe for exploring, screenshots and design work:

```bash
python3 -m http.server 8765 --directory gui/ui    # then open http://localhost:8765/
```
Add `?demo` to force demo mode inside the desktop app.

## How it talks to the daemon

The Rust side exposes one command, `api(method, params)`, which forwards to the daemon's [control API](API.md), and
runs a background task that subscribes to events, refreshes the tray, and emits `periwire-status`, `periwire-event`,
`periwire-connection` and `periwire-toast` events to the page. There are no network requests from the UI.

## Built-in help

<img src="img/help-dark.webp" alt="The help drawer" width="760">

The **?** button in the top bar (or the `?` key) opens a help drawer with four tabs: *This page* (what the current page shows and how to
use it, in a few plain steps, with the expert detail folded away), *Basics* (three steps to share and use a device), *Terms* (a plain-English
glossary) and *For experts* (protocol, ports, files, speed, limits and a command-line cheat sheet). A fresh install also shows a
*Getting started* card on Overview that ticks itself off as you share a device, trust a computer and attach something; it can be dismissed.
All the text is in `gui/ui/help.js`, and a test (`help_matches_cli`) fails the build if that file mentions a `periwire` command or flag that
does not exist, so the help cannot silently drift from the CLI. Demo mode: `?demo&fresh` shows a brand-new install.

## Read-only switch

On **Connect**, the *Read-only* switch next to *Reconnect automatically* decides how a device is attached (default off = read and
write). Each attached device also has its own *Read-only* switch (open the item); sliding it safely ejects and re-attaches the drive
in the other mode, because the write protection is enforced by the computer the drive is plugged into. Read-only is available for
USB storage; other devices are refused in that mode.

Sharing has the same idea from the owner's side: a shared USB drive card on **Share** has a *Read-only for others* switch. With it on,
every computer that imports the drive gets it write-protected. Changing it disconnects a current user (they reconnect under the new rule).

## Windows: one-click driver install

<img src="img/windows-driver-light.webp" alt="Connect page on Windows with the one-time driver setup banner" width="760">

On Windows, when the virtual USB driver is missing, the **Connect** page shows a "One-time setup" banner with an
**Install driver** button. It asks for confirmation, then calls the daemon (`driver.install`), which unpacks and installs the
signed driver carried inside PeriWire and reports whether Windows wants a restart. The daemon must run as Administrator (for
example via `periwire service install`); otherwise the app says so. Try it in demo mode with `?demo&win`.

## Themes

The palette button in the top-right corner opens the theme picker: three dark themes (Clay, Moss, Plum), three light themes (Linen, Rose, Lagoon), or **Match system**. The choice is remembered on that device.

<img src="img/themes.webp" alt="The six themes" width="860">
