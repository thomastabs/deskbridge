# Usage guide

## Prerequisites

- Windows 10 or 11 on both machines
- Rust (MSVC toolchain) and the Visual Studio C++ Build Tools, to build from source
- **DDC/CI enabled** on every monitor you want to control (in its on-screen menu)

## Build and run

```
cargo run --release
```

The release binary is `target/release/deskbridge.exe`. Copy it to the other
machine, or build there.

## First run: find your monitors' input codes

1. Open the **Monitors** tab and press **Refresh**.
2. Each detected monitor shows its name, id and current input (VCP `0x60`).
3. Press **Read capabilities** and open the **Capabilities** section. Look for
   the `vcp(...)` entry for feature `60`. Its list of values shows which inputs
   the monitor accepts.
4. With the monitor showing **this** computer, note the "Current input" value.
   That is this machine's input code.
5. Do the same from the other computer to get its code, or try the typical
   values (15 = DP 1, 16 = DP 2, 17 = HDMI 1, 18 = HDMI 2).
6. Enter both numbers in "This machine input" and "Other machine input" and press
   **Save config**.

## Switching

- **→ other machine** sets the monitor to the other machine's input.
- **→ this machine** sets it back.
- **All → other machine** and **All → this machine** do every monitor at once.

Run the app on both computers so each can send the "switch back" command.

## Config file

`deskbridge.json`, in the folder you run the app from:

```json
{
  "role": "Host",
  "peer_addr": "192.168.1.50",
  "port": 45454,
  "profiles": {
    "<monitor id>": { "local": 15, "remote": 17 }
  }
}
```

`role` is `Host` or `Client`. `peer_addr` and `port` are saved but unused until
the keyboard and mouse link exists.

## Troubleshooting

**No monitors are listed**
- Enable DDC/CI in the monitor's on-screen menu, then press Refresh.
- Try another cable or port. Some docks, adapters and KVMs block DDC.

**"Input source not readable"**
- DDC/CI is off, the monitor does not support reading `0x60`, or the monitor is
  currently showing the other machine.

**Setting an input does nothing**
- The monitor may not accept that value. Read the capabilities string and use a
  value it lists.
- Some monitors ignore DDC commands unless the target input is active or has a
  signal.

**Windows rearranges windows after a switch**
- Windows can treat a monitor with no signal as disconnected. Try keeping the
  monitors awake, or test whether the monitor keeps its signal on the other input.

**Windows Defender or SmartScreen warns about the exe**
- Unsigned self-built binaries trigger this. Build it yourself and run it from
  the build folder.

**Work laptop**
- Ask IT before running it. Apps that capture and inject input can be flagged by
  endpoint security tools.
