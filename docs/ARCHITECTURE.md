# Architecture

DeskBridge runs the same binary on both computers. One is the **Host** (the
keyboard and mouse are plugged into it) and the other is the **Client**.

```mermaid
flowchart LR
    subgraph Host["Host (PC)"]
        HG[GUI] --> HM[Monitor worker]
        HC[Input capture] --> HN[Link]
    end
    subgraph Client["Client (laptop)"]
        CN[Link] --> CI[Input injection]
        CG[GUI] --> CM[Monitor worker]
    end
    HN <-->|TCP + mutual TLS| CN
    HM -->|DDC/CI over the video cable| MON1[(Monitors)]
    CM -->|DDC/CI over the video cable| MON1
```

## Modules

| File | Responsibility | State |
|---|---|---|
| `src/main.rs` | Window setup, starts the eframe app | Done |
| `src/app.rs` | egui UI: Monitors, Link and Log tabs | Done |
| `src/monitor.rs` | DDC/CI worker thread | Done |
| `src/config.rs` | Settings in `deskbridge.json` | Done |
| `src/protocol.rs` | Messages between the two agents | Defined, unused |
| `src/input.rs` | Capture/inject traits | Stubs only |

## Threads and data flow

- **GUI thread:** egui draws the UI and never blocks. It sends `Cmd` values to
  the monitor worker and polls `Event` values every frame.
- **Monitor worker:** owns every `Display` handle. DDC/CI calls can take
  hundreds of milliseconds and the handles may not be `Send`, so they are created
  and used on this one thread. The worker calls `request_repaint` after each
  event so the UI updates promptly.
- **Planned: input capture thread** (host) running a Windows message loop for the
  low-level hooks, and a **link thread** per connection.

## Monitor switching model

A monitor can be asked to change input over the cable it is currently showing.
So the machine that is currently on screen sends the "switch away" command:

1. Host is on screen. The user switches to the client. The host tells each
   monitor to select the client's input (`Cmd::SetInput` with the `remote` value).
2. Going back, the client sends the same command with the host's input value.

Whether a monitor accepts DDC commands arriving on an input that is not
currently displayed varies by model. If it does, the host alone can drive both
directions and the client needs no software. This is something to test on the
actual monitors (see [USAGE.md](USAGE.md)).

Input values are VCP feature `0x60`. Typical MCCS values are 15 (DisplayPort 1),
16 (DisplayPort 2), 17 (HDMI 1) and 18 (HDMI 2), but monitors deviate, so the
values are stored per monitor in `InputProfile { local, remote }`.

## Wire protocol (planned)

Newline-delimited JSON over one persistent TCP connection (`src/protocol.rs`).

- `Hello`: version and machine name
- `KeyEvent`: **scan codes**, so different keyboard layouts do not mangle keys
- `MouseMove` (relative deltas), `MouseButton`, `MouseWheel`
- `Enter` / `Leave`: who owns the keyboard and mouse
- `Clipboard`, `SwitchMonitors`, `Heartbeat`

JSON is easy to debug. If latency becomes a problem, switch to a binary format.

## Input capture and injection (planned, Windows)

- Capture with `SetWindowsHookExW` (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`). While input
  is forwarded, the hook returns 1 so the event is swallowed locally.
- Inject with `SendInput` using `KEYEVENTF_SCANCODE`.
- Release every held key and button when the connection drops, and provide a
  local panic hotkey that always returns input to the host.
- Limits: injected input cannot reach elevated windows, UAC prompts or the lock
  screen unless the agent runs elevated. `Ctrl+Alt+Del` cannot be sent.

## Security model

- The link carries every keystroke. It must use mutual TLS with pinned
  certificates, paired once by confirming a fingerprint on both machines.
- No plaintext mode will be shipped as a default.
- The app only listens on the configured port, and only accepts the paired peer.

## Key decisions

| Decision | Reason |
|---|---|
| Rust + egui | Single small binary, no runtime to install on the laptop |
| `ddc-hi` crate for DDC | Avoids hand-written `dxva2` unsafe code for the first milestone |
| Dedicated monitor worker thread | DDC is slow, and handles may not be `Send` |
| Scan codes over virtual keys | Works across layouts and with remapped keys |
| Config as JSON next to the exe | Simple, easy to inspect and back up |
