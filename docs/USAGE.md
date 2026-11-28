# Usage guide

## Prerequisites

- Windows 10 or 11 on both machines, on the same network
- **DDC/CI enabled** on every monitor you want to control (in its on-screen menu)
- To build from source: Rust (MSVC toolchain) and the Visual Studio C++ Build Tools

## Get the app

Either download `deskbridge.exe` from the latest successful CI run on GitHub
(Actions, artifact `deskbridge-windows`), or build it:

```
cargo build --release
```

The binary is `target/release/deskbridge.exe`. Put a copy on both machines.

Settings and the machine's identity live in `%APPDATA%\DeskBridge`.

### Install it as a Windows app

Run the downloaded exe and press **Install** in the bar at the top (or
**Updates > Installation > Install DeskBridge**). This, without admin rights:

- copies it to `%LOCALAPPDATA%\Programs\DeskBridge`,
- adds **DeskBridge** to the Start menu, so Windows Search finds it,
- optionally adds a desktop shortcut,
- adds it to **Settings > Apps** (with its version), where it can be uninstalled,
- moves "Start with Windows" to the installed copy, and restarts from there.

The downloaded exe can then be deleted. Uninstalling (from Settings > Apps or
**Updates > Installation**) removes the app, shortcuts and start-up entry but
keeps your settings and pairing.

## 1. Roles

In **Settings** on the PC with the keyboard and mouse plugged in, choose **the
PC with the keyboard and mouse**. On every laptop, choose **driven by another
PC**. Allow DeskBridge through Windows Firewall when asked (Private networks;
TCP 45454 for the link, UDP 45455 for discovery).

## 2. Pair the machines

Open the **Machines** tab everywhere. Machines on the same network list each
other under **Found on your network**. Check that the fingerprint shown
matches the one on the other machine's "This PC" card, then press **Add** on
both sides. The PC needs every laptop; each laptop needs the PC.

For machines on another subnet, use **Add a machine by hand** with the address
and the fingerprint (copy it from the other machine's This PC card).

A machine only accepts connections from fingerprints you added. To re-pair
(for example after reinstalling), delete `%APPDATA%\DeskBridge\identity-*.der`
and add the machines again.

## 3. Monitor inputs (on the PC)

1. Open the **Monitors** tab and press **Refresh**.
2. Press **Read capabilities** and open the **Capabilities** section. Find
   `60(` inside `vcp(...)`. The hex values listed there are the inputs the
   monitor accepts, for example `60(0F 11 12)`.
3. **This machine is on**: the input the PC uses (the one showing now).
4. **<laptop> is on**: the input each laptop is plugged into, or **Not
   connected** if it is not plugged into this monitor. Typical values: `0x0F`
   DP 1, `0x10` DP 2, `0x11` HDMI 1, `0x12` HDMI 2.
5. **Show** next to each tries it. Settings save on their own.

The PC sends these plans to the laptops, so the laptops' Monitors tab needs no
setup. Monitor keys are model names, the same on every machine.

### Choosing, naming and ordering monitors

- **Switch with keyboard & mouse**: untick monitors that should never move.
- **Name**: an optional label shown instead of the model.
- **Move up / Move down**: the order of the list, which is also the order the
  monitors switch in.
- **Show this PC on all** / **Show <laptop> on all** switch only the monitors.

## 4. Connect

With **Start the link when DeskBridge opens** on (the default), the link starts
by itself once a machine is added. Otherwise press **Start** in Settings. The
status dots turn green when connected. On the PC, **Connect whenever the link
runs** (Machines, Edit) decides which machines it connects to.

## 5. Switch

- Press **Scroll Lock** on the PC: keyboard and mouse go to the first connected
  machine. Press it again for the next, and after the last one they come back.
  Change the key in **Settings** (for example Ctrl+Alt+Space).
- **Per-machine shortcuts**: Machines, Edit, **Shortcut**. It goes straight to
  that machine; pressed again, it comes back.
- **Screen edges**: in the **Layout** box on the Machines tab, drag a machine
  to the side of the PC's screens where it sits. Pushing the cursor off that
  edge switches to it; on the laptop, the opposite edge comes back.
- With **Switch monitor inputs** on, the monitors follow automatically, and
  with **Put windows back where they were** on, windows return to their
  positions when the monitors come back.
- With **Copy the clipboard** on, copied text and copied files (up to the
  size limit) go along on every switch.

### Safety nets

- The hotkeys are handled inside the input hook, so they bring input back to
  the PC even if a link or the rest of the app is stuck.
- If a link drops, input returns to the PC, every held key on the laptop is
  released, and the laptop sends the monitors back to the PC.

## Files

- **Files** tab: pick the machine, then **Send files...** or **Send a
  folder...**. Dropping files on the DeskBridge window sends them too.
- Copy files in Explorer and switch machines: they are sent and put on the
  other machine's clipboard, ready to paste.
- Received files go to `Downloads\DeskBridge`.

## Administrator mode

Windows blocks injected input into windows running as administrator. On the
laptop, **Settings > Restart as administrator** fixes that for the session, and
**Start with Windows as administrator** creates a sign-in task that starts
DeskBridge elevated without a prompt. UAC prompts, Ctrl+Alt+Del and the lock
screen still need the laptop's own keyboard: they run on the secure desktop,
which only a SYSTEM service can reach.

## Machines tab

- **This PC**: name, role, address, version and fingerprint, plus the switch to
  announce this PC to other DeskBridge machines on the network.
- **Your machines**: every saved machine with a live dot: green = connected,
  blue = online (DeskBridge running), grey = offline. It also shows each one's
  DeskBridge version and warns when they differ.
  - **Use keyboard and mouse here** / **Take keyboard and mouse back**.
  - **Show its screens** switches only the monitors.
  - **Send files...** opens the Files tab with that machine picked.
  - **Lock its screen** locks it, like Win+L.
  - **Wake** sends a Wake-on-LAN packet (fill in the MAC under **Edit**; works
    for PCs with wake-on-LAN enabled, usually on Ethernet).
  - **Edit** changes name, address, port, MAC, fingerprint, side and shortcut;
    **Remove** deletes it.
- **Layout** (PC only): drag machines around This PC.
- **Found on your network**: DeskBridge machines not saved yet, with **Add**.
- **Add a machine by hand**: for machines on another subnet.

## Log file

Everything in the Log tab is also written to
`%APPDATA%\DeskBridge\logs\deskbridge.log` (rotated at 1 MB, three old files
kept). **Open log folder** in the Log or Settings tab opens it. Attach it to bug
reports.

## Updates

The **Updates** tab shows the installed version and checks GitHub Releases at
start and every 6 hours (you can turn this off).

- When a new version is out, the tab says so (and the tray menu gets an
  **Install update** item). Press **Install and restart**.
- With **Install updates automatically** on, DeskBridge installs new versions
  by itself, but never while the keyboard and mouse are on the other machine.
- The download is checked against the release's SHA-256 checksum before it
  replaces the exe. The previous exe is kept as `deskbridge.old.exe` until the
  next start.
- Install both machines' updates: a version mismatch stops the link.

## Tray and background mode

- DeskBridge puts an icon in the notification area. Its colour shows the state:
  grey (link off), yellow (waiting), green (connected), blue (keyboard and
  mouse on the other machine). Hover it for the details.
- Left-click it to open the window. Right-click for **Open DeskBridge**,
  **Switch machines** and **Quit**.
- Closing the window only hides it; the link keeps running. Use **Quit** in the
  tray menu to exit.
- **Start with Windows** (Settings tab) adds DeskBridge to your sign-in apps, hidden
  in the tray. It points at the exe's current location, so move the exe to its
  final folder first.
- **Start the link when DeskBridge opens** connects automatically once paired.
- `deskbridge.exe --background` starts hidden in the tray.

## Config file

`%APPDATA%\DeskBridge\deskbridge.json`:

```json
{
  "role": "Host",
  "port": 45454,
  "machine_name": "DESKTOP-PC",
  "hotkey": { "vk": 145, "ctrl": false, "alt": false, "shift": false, "win": false },
  "switch_monitors": true,
  "restore_windows": true,
  "sync_clipboard": true,
  "clipboard_files_max_mb": 512,
  "auto_start_link": true,
  "language": "System",
  "machines": [
    {
      "name": "LAPTOP",
      "address": "192.168.1.50",
      "port": 45454,
      "fingerprint": "AB:CD:...",
      "mac": "",
      "connect": true,
      "edge": "Right",
      "hotkey": { "vk": 49, "ctrl": true, "alt": true, "shift": false, "win": false }
    }
  ],
  "profiles": {
    "24G4ZR": { "local": 15, "inputs": { "AB:CD:...": 17 }, "enabled": true, "label": "Main" },
    "E24-29": { "local": 17, "inputs": {}, "enabled": true, "label": "" }
  },
  "monitor_order": ["24G4ZR", "E24-29"],
  "check_updates": true,
  "auto_install_updates": false
}
```

`edge` is one of `None`, `Left`, `Right`, `Top`, `Bottom`. `inputs` maps a
machine's fingerprint to its input on that monitor (missing or `0` = not
connected). `hotkey.vk` is a Windows virtual-key code (145 = Scroll Lock).
Settings from 0.4 and earlier are converted on first start.

## Troubleshooting

**No monitors are listed**
- Enable DDC/CI in the monitor's on-screen menu, then press Refresh.
- Try another cable or port. Some docks, adapters and KVMs block DDC.

**A monitor shows as "Generic PnP Monitor"**
- Windows does not report model names, so DeskBridge reads them from the
  capabilities string. If that fails (DDC/CI off, or the monitor is busy
  switching), press Refresh once the monitor has settled.

**"Windows no longer sees this monitor"**
- When a monitor switches to the other machine, Windows (especially over
  DisplayPort) treats it as unplugged and drops it. DeskBridge re-detects the
  monitors and retries automatically, but a monitor Windows no longer lists can
  only be switched back by the other machine (DeskBridge running there) or with
  the monitor's own input button. Tested: the AOC 24G4ZR on DisplayPort behaves
  this way.

**Inputs marked "(not listed)"**
- The monitor did not list that input in its capabilities. Some monitors accept
  it anyway (the Lenovo E24-29 accepts DisplayPort `0x0F`).

**A monitor jumps straight back after switching**
- With nothing connected to the target input, many monitors find no signal and
  return to the last active input. Test with the other machine plugged in and
  awake.

**"Input source not readable"**
- DDC/CI is off, the monitor does not support reading `0x60`, or the monitor is
  showing the other machine.

**Setting an input does nothing**
- Use a value listed in the capabilities string.
- Some monitors ignore DDC commands unless the target input has a signal.

**Host stays on "Connecting"**
- Check the laptop's IP and that it says "Waiting for the host".
- Allow DeskBridge in Windows Firewall on the laptop, or add an inbound rule for
  TCP port 45454.
- The Log tab shows the exact error.

**"rejected connection" or "does not match the paired fingerprint"**
- The fingerprints were pasted on the wrong side or are out of date. Copy them
  again on both machines.

**Keys or clicks do nothing in some windows on the laptop**
- Windows blocks injected input into elevated (administrator) windows, UAC
  prompts and the lock screen. Use the laptop's own keyboard there.

**Windows rearranges windows after a switch**
- Windows can treat a monitor with no signal as disconnected. Note it in an
  issue; it is on the roadmap.

**Windows Defender or SmartScreen warns about the exe**
- Unsigned builds trigger this. Build it yourself, or choose "Run anyway".

**Work laptop**
- Ask IT before running it. Apps that capture and inject input can be flagged by
  endpoint security tools.
