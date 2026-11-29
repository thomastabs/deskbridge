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
- [x] Several machines at once (hotkey, per-machine shortcut or edge picks one)
- [x] Configurable hotkey, plus a shortcut per machine
- [x] Layout editor: drag machines to the side of the screens they sit on
- [x] Elevated mode (restart as administrator, elevated start at sign-in) for
      administrator windows
- [ ] SYSTEM service for UAC prompts, Ctrl+Alt+Del and the lock screen
- [ ] Signed release builds

## Milestone 5: documentation and installation

- [x] Installs as a Windows app (Start menu, Search, Settings > Apps, icon)
- [x] In-app Help tab, rendered from `docs/HELP.md`, with search
- [x] Log file with rotation, for bug reports
- [x] Portuguese interface and guide (`docs/HELP.pt.md`)

## Milestone 6: desk comfort (0.5)

- [x] Window positions saved before monitors switch away, restored on return
- [x] File transfer from the app: send files and folders, or drop them on the
      window (0.6: the clipboard carries text only)
- [x] End-to-end tests: a PC and two laptops over loopback TLS

## Milestone 7: quality of life (0.7)

- [x] Machine name on screen when the keyboard arrives
- [x] Corner notice when files arrive (click to open)
- [x] Tray: go to / lock each machine, Back, scenes, screenshot
- [x] Explorer right-click "Send to" each machine
- [x] Send a screenshot of all screens
- [x] Back hotkey and recent switches
- [x] Wake-on-LAN from a machine's shortcut when it is off
- [x] Monitor input tester
- [x] Brightness and contrast, with Day and Night presets
- [x] Monitor scenes ("Both screens", "AOC only")
- [x] Check and retry monitors that missed a switch
- [x] Six-digit pairing codes
- [x] Settings export and import
- [x] Copy diagnostics for bug reports
- [x] Screen edges paused while a full-screen app is in front

## Milestone 8: easier and calmer (0.8)

Plan: [PLAN-0.8.md](PLAN-0.8.md). Tests: [TEST-PLAN.md](TEST-PLAN.md).

- [x] Setup wizard on first run
- [x] Health check with fixes; plain explanations for logged errors
- [x] Dim the monitors left behind
- [x] Mini always-on-top window
- [x] Window position remembered; start hidden in the tray
- [x] Time spent on each machine
- [x] Mouse speed per machine
- [x] Mute while away
- [x] Phone remote (local web page with a QR code)
- [x] Live preview of another machine's screen
- [x] Clipboard history shared between machines
- [x] Test scripts for real hardware (`scripts/test`)

## Open questions

- Do both monitors accept DDC commands while showing the other input? If yes,
  the host alone can switch them both ways (DeskBridge already tries this as a
  fallback).
- Does Windows rearrange windows when a monitor switches away? Yes: 0.5
  restores positions. Keeping the signal alive (a dummy plug) would avoid it.
- Is JSON fast enough for mouse movement at high polling rates, or is a binary
  format needed?
