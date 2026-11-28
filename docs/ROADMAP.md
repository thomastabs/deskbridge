# Roadmap

## Milestone 1: monitor control (scaffold written)

- [x] egui app with Monitors, Link and Log tabs
- [x] DDC/CI worker thread: enumerate, read and set input (`0x60`), capabilities
- [x] Per-monitor input profiles in `deskbridge.json`
- [x] Protocol messages defined, with a round-trip test
- [ ] Compile cleanly on Windows (CI will confirm)
- [ ] Verify on the real monitors: do both accept `0x60`, which values, and do
      they respond while showing the other machine?

## Milestone 2: keyboard and mouse forwarding

- [ ] Host: low-level keyboard and mouse hooks, swallow events while forwarding
- [ ] Client: `SendInput` injection with scan codes
- [ ] TCP link with `Hello`, heartbeat and reconnect
- [ ] Mutual TLS with pinned certificates and a one-time pairing flow
- [ ] Release stuck keys on disconnect, plus a local panic hotkey
- [ ] Hotkey to toggle control between machines

## Milestone 3: seamless switching

- [ ] Screen-edge detection and cursor handoff
- [ ] Switching control also switches the monitors' inputs
- [ ] Debounce and ordering so the monitors and input change together

## Milestone 4: polish

- [ ] Tray icon and auto-start
- [ ] Clipboard sync (text first)
- [ ] Machine and monitor layout editor in the GUI
- [ ] Installer or signed release builds

## Open questions

- Do both monitors accept DDC commands while showing the other input? If yes, a
  host-only agent could handle everything, with nothing installed on the laptop.
- How should the lock screen and elevated windows be handled? Options: run as a
  service, or fall back to the physical keyboard.
- Is JSON fast enough for mouse movement, or is a binary format needed?
