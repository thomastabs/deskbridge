# Architecture

DeskBridge runs the same binary on both computers. The **Host** has the
keyboard and mouse plugged in; the **Client** receives forwarded input.

```mermaid
flowchart LR
    subgraph Host["Host (PC)"]
        HH[Input hooks] --> HC[Controller]
        HG[GUI] --> HC
        HC --> HL[Link]
        HC --> HM[Monitor worker]
    end
    subgraph Client["Client (laptop)"]
        CL[Link] --> CC[Controller]
        CG[GUI] --> CC
        CC --> CI[SendInput]
        CC --> CM[Monitor worker]
    end
    HL <-->|TLS 1.3, mutual auth, pinned| CL
    HM -->|DDC/CI| MON[(Monitors)]
    CM -->|DDC/CI| MON
```

## Modules

| File | Responsibility |
|---|---|
| `src/main.rs` | Window setup, starts the eframe app |
| `src/app.rs` | egui UI: Monitors, Link and Log tabs |
| `src/core.rs` | Controller: who has the keyboard, switching, link and capture lifecycle |
| `src/link.rs` | TLS connection: listen/connect, handshake, heartbeat, reconnect |
| `src/tls.rs` | rustls configs and the pinned-fingerprint verifier |
| `src/identity.rs` | Self-signed certificate, fingerprints, data folder |
| `src/protocol.rs` | Messages between the two machines |
| `src/input/windows.rs` | Low-level hooks (capture) and `SendInput` (injection) |
| `src/input/geometry.rs` | Screen-edge maths, platform independent and unit tested |
| `src/input/unsupported.rs` | Stubs so the app builds on other platforms |
| `src/monitor.rs` | DDC/CI worker thread, retries with fresh handles |
| `src/app/machines.rs` | Machines tab |
| `src/discovery.rs` | UDP beacons on port 45455: who is on the network |
| `src/wol.rs` | Wake-on-LAN magic packets |
| `src/tray/` | Tray icon, show/hide, start with Windows, single instance |
| `src/updater.rs` | GitHub Releases check, SHA-256 verified self-update |
| `src/config.rs` | Settings in `%APPDATA%\DeskBridge\deskbridge.json` |

## Threads

- **GUI thread:** egui. Never blocks; polls channels every frame.
- **Controller (`deskbridge-core`):** a single thread that owns all state and
  handles GUI commands, link events and hook events in order. It is separate
  from the GUI so switching works while the window is minimised.
- **Link (`deskbridge-link`):** a single-threaded tokio runtime with one TLS
  connection. Messages to send arrive on an unbounded channel; received
  messages are passed to the controller through a callback.
- **Hooks (`deskbridge-hooks`, host only):** installs `WH_KEYBOARD_LL` and
  `WH_MOUSE_LL` and runs the message loop they need. The hook procedures only
  read atomics and push events to a channel, so they return quickly (Windows
  removes hooks that are too slow).
- **Monitor worker:** owns every DDC `Display` handle, since DDC calls are slow
  and the handles may not be `Send`.

## Switching sequence

Host to client (hotkey or screen edge):

1. The hook sees Scroll Lock (or the cursor reaching the configured edge) and
   tells the controller.
2. The controller turns on forwarding: the hooks swallow local input, and the
   cursor is parked in the middle of the desktop so relative movement never
   gets stuck at a border.
3. It sends the clipboard text, then `Enter { edge, pos }`.
4. While its own signal is still on screen, it switches every monitor to the
   client's input over DDC.
5. The client places its cursor on the matching edge and starts injecting.

Client back to host:

- **Hotkey on the host:** forwarding stops inside the hook immediately (a
  fail-safe that works even if the controller is busy). The host sends
  `Leave`, the client releases held keys, sends its clipboard and switches the
  monitors back to the host's input.
- **Screen edge on the client:** the client detects the cursor pushing past the
  edge, releases held keys, sends `Leave { pos }` and switches the monitors.
  The host puts its cursor at the matching point.
- In both cases the host also retries switching the monitors itself 1.5 s
  later, in case the client could not. Some monitors accept DDC from an input
  that is not on screen.

If the link drops, both sides undo remote mode: the host gets its input back
and the client releases every held key and switches the monitors to the host.

## Wire protocol

Newline-delimited JSON over the TLS stream (`src/protocol.rs`).

- `Hello { version, name }` first, in both directions. A version mismatch ends
  the session with a message in the Log tab.
- `KeyEvent`: **scan codes** plus the extended flag, so keyboard layouts can
  differ between machines.
- `MouseMove` (relative pixels), `MouseButton`, `MouseWheel` (120 per notch).
- `Enter { edge, pos }`, `Leave { pos }`: who owns the keyboard and mouse.
- `Clipboard { text }` (up to 1 MB), `SwitchMonitors`, `Heartbeat` (every
  second; 5 seconds of silence ends the session).

## Input capture and injection (Windows)

- Capture: `SetWindowsHookExW` with `WH_KEYBOARD_LL` and `WH_MOUSE_LL`. Events
  flagged as injected are ignored, so the app never captures its own output.
- Injection: `SendInput` with `KEYEVENTF_SCANCODE`. Mouse moves use absolute
  virtual-desktop coordinates, so the client's pointer acceleration is not
  applied a second time.
- Held keys and buttons are tracked and released on switch or disconnect.
- Limits: injected input cannot reach elevated windows, UAC prompts or the lock
  screen unless DeskBridge runs elevated. `Ctrl+Alt+Del` cannot be sent.

## Security model

- Each machine generates a self-signed certificate on first run
  (`%APPDATA%\DeskBridge\identity-*.der`).
- Pairing is done by copying each machine's SHA-256 fingerprint to the other.
- TLS 1.3 only, with mutual authentication. Each side's verifier accepts
  exactly one certificate: the pinned fingerprint. Chains, names and dates are
  not used, which is the same trust model as SSH host keys.
- There is no plaintext mode. The client only listens on the configured port.
- Discovery beacons (name, version, role, port, fingerprint) are plain UDP
  broadcasts on the LAN. They are never trusted: adding a machine still asks
  the user to compare fingerprints, and the link only accepts the pinned
  certificate. Turn discovery off on untrusted networks.
- Remote commands (lock screen) only travel over the authenticated link.
- The private key is stored unencrypted in the user's profile. Anyone with
  access to that profile could impersonate the machine.

## Key decisions

| Decision | Reason |
|---|---|
| Rust + egui | One small binary, no runtime to install on the laptop |
| `ddc-hi` for DDC | Avoids hand-written `dxva2` code |
| `windows-sys` for hooks and `SendInput` | Thin, stable bindings |
| tokio + rustls (ring) | Async TLS that splits cleanly into read and write halves; ring builds without extra tools |
| Fingerprint pinning instead of a CA | Two machines, set up once by the same person |
| Controller on its own thread | Switching must not depend on the window repainting |
| Scroll Lock as the hotkey | Rarely used, and easy to handle as a fail-safe in the hook |
| Edge switching off by default | With shared monitors, screen edges are easy to hit by accident |
