# Architecture

DeskBridge runs the same binary on every computer. The **Host** has the
keyboard and mouse plugged in and keeps one link to each **Client** it drives.
It also keeps the table of monitor inputs for every machine.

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
| `src/app.rs` | egui UI: Machines, Monitors, Files, Settings, Updates, Log, Help |
| `src/app/{machines,layout,files,settings,help}.rs` | The tabs |
| `src/core.rs` | Controller: links per machine, who has the keyboard, switching |
| `src/files.rs` | File transfer: chunks, acks, receiving into Downloads\DeskBridge |
| `src/winlayout.rs` | Saves and restores window placements around a switch |
| `src/elevate.rs` | Administrator mode: elevation check, restart, sign-in task |
| `src/logfile.rs` | Rotating log file for bug reports |
| `src/i18n.rs` | English/Portuguese interface text |
| `src/link.rs` | TLS connection: listen/connect, handshake, heartbeat, reconnect |
| `src/tls.rs` | rustls configs and the pinned-fingerprint verifier |
| `src/identity.rs` | Self-signed certificate, fingerprints, data folder |
| `src/protocol.rs` | Messages between the two machines |
| `src/input/windows.rs` | Low-level hooks (capture) and `SendInput` (injection) |
| `src/input/geometry.rs` | Screen-edge maths, platform independent and unit tested |
| `src/input/unsupported.rs` | Stubs so the app builds on other platforms |
| `src/monitor.rs` | DDC/CI worker thread, retries with fresh handles |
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
- **Link (`deskbridge-link`):** one per machine on the host, one listener on
  a client. Each is a single-threaded tokio runtime with one TLS connection. Messages to send arrive on an unbounded channel; received
  messages are passed to the controller through a callback.
- **Hooks (`deskbridge-hooks`, host only):** installs `WH_KEYBOARD_LL` and
  `WH_MOUSE_LL` and runs the message loop they need. The hook procedures only
  read atomics and push events to a channel, so they return quickly (Windows
  removes hooks that are too slow).
- **Monitor worker:** owns every DDC `Display` handle, since DDC calls are slow
  and the handles may not be `Send`.
- **File senders (`deskbridge-send`):** one per batch, reading files and
  queueing chunks on the link with at most four 64 KB chunks unacknowledged,
  so keyboard and mouse events never wait behind a big file.

## Switching sequence

The rule: **whoever is on screen switches the monitors**, because a monitor
showing one computer often ignores DDC commands from the others. The host
works out the plan (monitor, input) for the destination from its table, and
leaves out monitors the destination is not plugged into.

This PC to a machine (hotkey, shortcut, edge or button):

1. The hook sees the hotkey (or the cursor reaching an edge with a machine on
   it) and tells the controller.
2. The controller saves window placements, then switches the monitors itself
   (its signal is on screen).
3. It turns on forwarding (hooks swallow local input; the cursor is parked in
   the middle), sends the clipboard (text, or copied files up to the limit),
   then `Enter { edge, pos, return_plan }`.
4. The machine places its cursor on the matching edge, restores its own saved
   window placements if it has any, and starts injecting.

Machine A straight to machine B: the host sends A `Leave { plan }` with B's
inputs (A is on screen, so A switches), then `Enter` to B.

Back to this PC:

- **Hotkey on the host:** forwarding stops inside the hook immediately (a
  fail-safe that works even if the controller is busy). The host sends
  `Leave { plan }` with its own inputs; the machine releases held keys, sends
  its clipboard, saves its windows and applies the plan. The host also applies
  the plan itself 1.5 s later, in case the machine could not.
- **Screen edge on the machine:** it stops injecting, sends its clipboard and
  `Leave { pos }`; the host answers with `Leave { plan }` as above and puts its
  cursor at the matching point.
- When the monitors are back, the host waits until Windows sees as many
  monitors as before, then restores window placements.

If a link drops, the machine applies `return_plan` (from `Enter`) and releases
every held key, and the host takes its input back.

## Wire protocol

Newline-delimited JSON over the TLS stream (`src/protocol.rs`).

- `Hello { version, name, app_version }` first, in both directions. A
  protocol version mismatch ends the session with a message in the Log tab.
- `KeyEvent`: **scan codes** plus the extended flag, so keyboard layouts can
  differ between machines.
- `MouseMove` (relative pixels), `MouseButton`, `MouseWheel` (120 per notch).
- `Enter { edge, pos, return_plan }`, `Leave { pos, plan }`: who owns the
  keyboard and mouse, and which monitor inputs to select. `ApplyPlan` switches
  monitors only.
- `Clipboard { text }` (up to 1 MB), `Heartbeat` (every second; 5 seconds of
  silence ends the session).
- `FileOffer`, `FileChunk` (base64), `FileDone`, `FileAck`, `FileCancel`:
  file transfer. Files of one copy share a batch; a pasted batch goes on the
  receiver's clipboard when complete.

## Input capture and injection (Windows)

- Capture: `SetWindowsHookExW` with `WH_KEYBOARD_LL` and `WH_MOUSE_LL`. Events
  flagged as injected are ignored, so the app never captures its own output.
- Injection: `SendInput` with `KEYEVENTF_SCANCODE`. Mouse moves use absolute
  virtual-desktop coordinates, so the client's pointer acceleration is not
  applied a second time.
- Held keys and buttons are tracked and released on switch or disconnect.
- Limits: injected input cannot reach elevated windows unless DeskBridge runs
  elevated (administrator mode). UAC prompts, the lock screen and
  `Ctrl+Alt+Del` are on the secure desktop, which only a SYSTEM service could
  reach; DeskBridge does not install one.

## Security model

- Each machine generates a self-signed certificate on first run
  (`%APPDATA%\DeskBridge\identity-*.der`).
- Pairing is done by copying each machine's SHA-256 fingerprint to the other.
- TLS 1.3 only, with mutual authentication. The host's verifier for each link
  accepts exactly that machine's pinned fingerprint; a client accepts the
  fingerprints of the machines saved on it. Chains, names and dates are
  not used, which is the same trust model as SSH host keys.
- There is no plaintext mode. The client only listens on the configured port.
- Discovery beacons (name, version, role, port, fingerprint) are plain UDP
  broadcasts on the LAN. They are never trusted: adding a machine still asks
  the user to compare fingerprints, and the link only accepts the pinned
  certificate. Turn discovery off on untrusted networks.
- Remote commands (lock screen) and files only travel over the authenticated
  link. Received file names are reduced to safe components and always land
  inside `Downloads\DeskBridge`.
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
| Scroll Lock as the default hotkey | Rarely used, and easy to handle as a fail-safe in the hook |
| On-screen machine applies the monitor plan | Monitors often ignore DDC from an input that is not shown |
| Restore window placements instead of a dummy signal | Works with no extra hardware |
| Edge switching off by default | With shared monitors, screen edges are easy to hit by accident |
