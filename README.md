# DeskBridge

A software KVM switch and monitor input manager for a desk shared by a PC and a
laptop, written in Rust with an [egui](https://github.com/emilk/egui) GUI.

Press one hotkey (or push the mouse off a screen edge) and the keyboard, the
mouse **and** the monitors all follow you to the other computer, with no cables
to swap.

## Status

Milestones 1 and 2 are written. Unit tests and a TLS loopback test pass in CI.
DDC/CI input switching has been confirmed on an AOC 24G4ZR and a Lenovo
ThinkVision E24-29; the keyboard and mouse link has not yet been tried between
two machines.

| Feature | State |
|---|---|
| List DDC/CI monitors, read and switch their input (VCP `0x60`) | Implemented, confirmed on real monitors |
| Per-monitor input profiles, capabilities string viewer | Implemented |
| Encrypted link: TLS 1.3, mutual auth, pinned fingerprints | Implemented, tested over loopback |
| Keyboard and mouse forwarding (low-level hooks + `SendInput`) | Implemented, untested between two machines |
| Toggle hotkey (Scroll Lock) with a fail-safe | Implemented |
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
| Configurable hotkey, several clients at once | Not started |

See [docs/ROADMAP.md](docs/ROADMAP.md) for what is next.

## Quick start (Windows)

1. Download `deskbridge.exe` from the latest
   [release](https://github.com/thomastabs/deskbridge/releases/latest), or
   build it with `cargo build --release`. Run it and press **Install** in the
   bar at the top: DeskBridge then lives in the Start menu and Windows Search,
   and updates itself.
2. In each monitor's on-screen menu, **enable DDC/CI**.
3. Run it on both machines. On each, open **Monitors**, press **Refresh**, set
   the "This machine" and "Other machine" input values, and press **Save config**.
4. Open **Machines** on both machines. Each one lists the other under "Found on
   your network": check the fingerprint matches and press **Add** on both.
5. On the laptop pick **Client** and press **Start**. On the PC pick **Host**,
   enter the laptop's IP address and press **Start**.
6. Press **Scroll Lock** on the PC to switch to the laptop, and again to come back.

Full walkthrough and troubleshooting: [docs/USAGE.md](docs/USAGE.md).

## Releasing

Bump `version` in `Cargo.toml`, merge to `main`, then push a matching tag:

```
git tag v0.2.1
git push origin v0.2.1
```

The Release workflow builds `deskbridge.exe`, writes `deskbridge.exe.sha256`
and publishes both. Installed copies pick the new version up automatically.

## Documentation

- [Help](docs/HELP.md): the in-app guide (also the app's Help tab)
- [Usage guide](docs/USAGE.md): setup, pairing, input codes, troubleshooting
- [Architecture](docs/ARCHITECTURE.md): components, threads, protocol, security model
- [Roadmap](docs/ROADMAP.md): milestones and open questions
- [Contributing](CONTRIBUTING.md)

## Security

The link carries every keystroke, passwords included. It only runs over TLS 1.3
with mutual authentication, and each side accepts exactly one peer: the
certificate fingerprint you paired. There is no plaintext mode.

Installing software that captures and injects input on a managed work laptop
usually needs IT approval. Endpoint security tools may flag it.

## License

MIT, see [LICENSE](LICENSE).
