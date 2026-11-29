<p align="center">
  <img src="assets/deskbridge.png" alt="DeskBridge icon" width="128" height="128">
</p>

<h1 align="center">DeskBridge</h1>

<p align="center">
  <a href="https://github.com/thomastabs/deskbridge/releases/latest"><img src="https://img.shields.io/github/v/release/thomastabs/deskbridge" alt="Latest release"></a>
  <a href="https://github.com/thomastabs/deskbridge/actions/workflows/ci.yml"><img src="https://github.com/thomastabs/deskbridge/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
</p>

A software KVM switch and monitor input manager for a desk shared by a PC and
one or more laptops, written in Rust with an [egui](https://github.com/emilk/egui) GUI.

Press one hotkey (or push the mouse off a screen edge) and the keyboard, the
mouse **and** the monitors all follow you to the other computer, with no cables
to swap. Windows stay where they were, copied text comes along, and files can
be sent from the app.

![The Machines tab: this PC, a connected laptop and the layout editor](docs/images/machines.png)

## How it works

```mermaid
flowchart LR
    KB[Keyboard and mouse] --> PC
    subgraph PC[PC with the keyboard]
        H[Hooks catch input<br/>and the hotkey]
    end
    PC -- "encrypted link (TLS 1.3)<br/>keys, mouse, clipboard text, files" --> L1[Laptop]
    PC -- "encrypted link" --> L2[Another laptop]
    PC -. "DDC/CI: switch input" .-> M1[(AOC monitor)]
    L1 -. "DDC/CI: switch back" .-> M1
    PC -. "DDC/CI" .-> M2[(Lenovo monitor)]
```

The PC keeps a link to every machine and the table of which monitor input
each one is plugged into. Whichever computer is on screen at that moment
switches the monitors, because a monitor usually only listens to the computer
it is showing.

## Screenshots

| Monitors | Files |
|---|---|
| ![Monitors tab with inputs per machine, brightness and scenes](docs/images/monitors.png) | ![Files tab with a finished and a running transfer](docs/images/files.png) |
| **Settings** | **Help (built in, searchable)** |
| ![Settings tab](docs/images/settings.png) | ![Help tab](docs/images/help.png) |
| **Setup wizard** | **Health check** |
| ![Setup wizard, pairing step](docs/images/setup.png) | ![Health check in Settings](docs/images/health.png) |

The interface is also in Portuguese:

![Machines tab in Portuguese](docs/images/machines-pt.png)

These pictures use sample data. To make them again on Linux:
`DESKBRIDGE_SHOWCASE=docs/images cargo run` (it needs a display, for example
`xvfb-run`).

## Status

Unit tests and end-to-end tests (a PC driving two laptops over loopback TLS:
switching, monitor plans, dropped links, files both ways) pass in CI.
DDC/CI input switching has been confirmed on an AOC 24G4ZR and a Lenovo
ThinkVision E24-29, and the link between a PC and a laptop works.

| Feature | State |
|---|---|
| List DDC/CI monitors, read and switch their input (VCP `0x60`) | Implemented, confirmed on real monitors |
| Per-monitor input profiles, capabilities string viewer | Implemented |
| Encrypted link: TLS 1.3, mutual auth, pinned fingerprints | Implemented, tested over loopback |
| Keyboard and mouse forwarding (low-level hooks + `SendInput`) | Implemented, works between a PC and a laptop |
| Switch hotkey (Scroll Lock by default) with a fail-safe | Implemented |
| Screen-edge switching (optional) | Implemented, off by default |
| Monitors switch automatically with keyboard and mouse | Implemented |
| Clipboard text sync on switch | Implemented |
| Tray icon with status colour, close-to-tray, start with Windows | Implemented |
| Choose, name and order the monitors that switch | Implemented |
| Self-updater from GitHub Releases (manual or automatic) | Implemented |
| Machines tab: saved PCs, online status, LAN discovery, one-click pairing | Implemented |
| Remote lock screen, Wake-on-LAN | Implemented |
| Single instance (a second launch opens the running one) | Implemented |
| Installs as a Windows app: Start menu, Windows Search, Settings > Apps, icon | Implemented |
| In-app Help tab (searchable guide) | Implemented |
| Several machines from one keyboard; per-machine monitor inputs | Implemented (0.5) |
| Configurable hotkey and a shortcut per machine | Implemented (0.5) |
| Layout editor for screen edges | Implemented (0.5) |
| Window positions restored when the monitors come back | Implemented (0.5) |
| File transfer from the app: send or drop files and folders | Implemented (0.5) |
| Administrator mode (admin windows); log file; Portuguese interface | Implemented (0.5) |
| Name on screen, file notices, tray menus per machine, Explorer "Send to", screenshots | Implemented (0.7) |
| Back hotkey, wake on shortcut, edges paused in full-screen apps | Implemented (0.7) |
| Brightness/contrast with Day/Night, monitor scenes, input tester, switch repair | Implemented (0.7) |
| Pairing codes, settings export/import, copy diagnostics | Implemented (0.7) |
| Setup wizard, health check with fixes, explained errors | Implemented (0.8) |
| Mini window, time per machine, mouse speed, mute while away, dimming | Implemented (0.8) |
| Phone remote, live preview, shared clipboard history | Implemented (0.8) |
| UAC prompts and the lock screen (needs a SYSTEM service) | Not planned for now |

See [docs/ROADMAP.md](docs/ROADMAP.md) for what is next.

## Quick start (Windows)

1. Download `deskbridge.exe` from the latest
   [release](https://github.com/thomastabs/deskbridge/releases/latest), or
   build it with `cargo build --release`. Run it and press **Install** in the
   bar at the top: DeskBridge then lives in the Start menu and Windows Search,
   and updates itself.
2. In each monitor's on-screen menu, **enable DDC/CI**.
3. Run it on every machine. In **Settings**, choose "the PC with the keyboard
   and mouse" on the PC and "driven by another PC" on the laptops.
4. Open **Machines** on each. They list each other under "Found on your
   network": check the fingerprint matches and press **Add** on both sides.
5. On the PC, open **Monitors** and pick, for each monitor, the input this PC
   and each laptop is plugged into.
6. Press **Scroll Lock** on the PC to go to the next machine, and again to come
   back. Change the hotkey in Settings, or give each machine its own shortcut.

Full walkthrough and troubleshooting: [docs/USAGE.md](docs/USAGE.md).

## Releasing

Bump `version` in `Cargo.toml` and merge to `main`. When `main` has a version
that has no release yet, the Release workflow tags it and publishes it (pushing
a `v0.x.y` tag by hand also works). It builds `deskbridge.exe`, writes `deskbridge.exe.sha256`
and publishes both. Installed copies pick the new version up automatically.

## Documentation

- [Test plan](docs/TEST-PLAN.md) and [test scripts](scripts/test/README.md)
  for a real PC and laptop
- [Help](docs/HELP.md): the in-app guide (also the app's Help tab); in
  Portuguese: [docs/HELP.pt.md](docs/HELP.pt.md)
- [Usage guide](docs/USAGE.md): setup, pairing, input codes, troubleshooting
- [Architecture](docs/ARCHITECTURE.md): components, threads, protocol, security model
- [Roadmap](docs/ROADMAP.md): milestones and open questions
- [Contributing](CONTRIBUTING.md)

## Security

The link carries every keystroke, passwords included. It only runs over TLS 1.3
with mutual authentication, and each side accepts only the machines you added,
by certificate fingerprint. There is no plaintext mode.

Installing software that captures and injects input on a managed work laptop
usually needs IT approval. Endpoint security tools may flag it.

## License

MIT, see [LICENSE](LICENSE).
