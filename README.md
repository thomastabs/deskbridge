# DeskBridge

A software KVM switch and monitor input manager for a desk shared by a PC and a
laptop, written in Rust with an [egui](https://github.com/emilk/egui) GUI.

The goal: sit down, press one hotkey (or move the mouse off the screen edge),
and have the keyboard, the mouse **and** the monitors all follow you to the
other computer, with no cables to swap.

## Status

Early stage. Milestone 1 is the only part that exists.

| Feature | State |
|---|---|
| List DDC/CI monitors, read current input | Implemented (untested on real hardware) |
| Switch a monitor's input from the GUI (VCP `0x60`) | Implemented (untested on real hardware) |
| Per-monitor input profiles saved to JSON | Implemented |
| Read a monitor's capabilities string | Implemented |
| Keyboard and mouse forwarding between machines | Not started (traits and protocol sketched) |
| Screen-edge switching, hotkey, clipboard sync | Not started |
| Encrypted link (mutual TLS) | Not started |

See [docs/ROADMAP.md](docs/ROADMAP.md) for the plan.

## Quick start (Windows)

1. Install Rust from <https://rustup.rs> (MSVC toolchain) and the
   "Desktop development with C++" workload from Visual Studio Build Tools.
2. In each monitor's on-screen menu, **enable DDC/CI**.
3. Build and run:

```
cargo run --release
```

4. Press **Refresh**. For each monitor, use **Read capabilities** to see which
   input values it accepts, then set the "This machine" and "Other machine"
   values and press **Save config**.

Full walkthrough and troubleshooting: [docs/USAGE.md](docs/USAGE.md).

## Documentation

- [Usage guide](docs/USAGE.md): setup, finding input codes, troubleshooting
- [Architecture](docs/ARCHITECTURE.md): components, threads, protocol, security model
- [Roadmap](docs/ROADMAP.md): milestones and open questions
- [Contributing](CONTRIBUTING.md)

## Security

The planned keyboard link carries every keystroke, passwords included. It will
not ship without mutual TLS and pinned certificates. Installing software that
captures and injects input on a managed work laptop usually needs IT approval.

## License

MIT, see [LICENSE](LICENSE).
