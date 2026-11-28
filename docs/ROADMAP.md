# Roadmap

## Milestone 1: monitor control

- [x] egui app with Monitors, Link and Log tabs
- [x] DDC/CI worker thread: enumerate, read and set input (`0x60`), capabilities
- [x] Per-monitor input profiles saved to `deskbridge.json`
- [x] Compiles and passes tests on Windows CI
- [ ] Verify on the real monitors (AOC 24G4ZRE, Lenovo ThinkVision E24-29): do
      both accept `0x60`, which values, and do they respond while showing the
      other machine?

## Milestone 2: keyboard and mouse forwarding

- [x] Host: low-level keyboard and mouse hooks, events swallowed while forwarding
- [x] Client: `SendInput` injection with scan codes, absolute mouse positioning
- [x] Link with `Hello`, version check, heartbeat, timeout and reconnect
- [x] Mutual TLS 1.3 with pinned certificates and fingerprint pairing
- [x] Release held keys and buttons on disconnect or switch
- [x] Toggle hotkey (Scroll Lock) that always returns input to the host
- [ ] Test between the PC and the laptop (or a Hyper-V VM as the client)

## Milestone 3: seamless switching

- [x] Optional screen-edge switching with cursor handoff
- [x] Switching keyboard and mouse also switches the monitors' inputs
- [x] Clipboard text sync on every switch
- [ ] Tune edge switching on real hardware (dead zones, corners, uneven monitors)
- [ ] Order monitor and input switching so nothing lands on a dark screen

## Milestone 4: polish

- [x] Tray icon with status colour, close to tray, start with Windows
- [x] Single-instance guard; a second launch brings the running copy forward
- [x] Self-updater from GitHub Releases
- [x] Machines tab: saved PCs, live status via LAN discovery, one-click pairing,
      remote lock, Wake-on-LAN
- [ ] Several clients at once (hotkey or edge picks which PC gets the keyboard)
- [ ] Configurable hotkey
- [ ] Machine and monitor layout editor in the GUI
- [ ] Optional elevated mode or service for UAC prompts and the lock screen
- [ ] Signed release builds or an installer

## Milestone 5: documentation and installation

- [x] Installs as a Windows app (Start menu, Search, Settings > Apps, icon)
- [x] In-app Help tab, rendered from `docs/HELP.md`, with search

## Open questions

- Do both monitors accept DDC commands while showing the other input? If yes,
  the host alone can switch them both ways (DeskBridge already tries this as a
  fallback).
- Does Windows rearrange windows when a monitor switches away? If so, look at
  keeping the signal alive or restoring window positions.
- Is JSON fast enough for mouse movement at high polling rates, or is a binary
  format needed?
