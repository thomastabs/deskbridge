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

## 1. Monitor input codes (on each machine)

1. Open the **Monitors** tab and press **Refresh**.
2. Press **Read capabilities** and open the **Capabilities** section. Find
   `60(` inside `vcp(...)`. The hex values listed there are the inputs the
   monitor accepts, for example `60(0F 11 12)`.
3. With the monitor showing **this** computer, note "Current input". That is
   this machine's input value.
4. Set "This machine input" to it and "Other machine input" to the input the
   other computer is plugged into. Typical values: `0x0F` DP 1, `0x10` DP 2,
   `0x11` HDMI 1, `0x12` HDMI 2.
5. Try **→ other machine** and **→ this machine** to confirm, then press
   **Save config**.

### Choosing, naming and ordering monitors

- **Switch with keyboard & mouse**: tick only the monitors the other machine is
  plugged into. With the laptop on the AOC alone, untick the Lenovo and it stays
  on the PC.
- **Name**: an optional label shown instead of the model.
- **Move up / Move down**: the order of the list, which is also the order the
  monitors switch in.
- **Switch ticked monitors to other machine / this machine** tries the whole
  set at once, exactly as a keyboard-and-mouse switch would.

Each machine stores values from its own point of view, so the laptop's "this
machine" value is the PC's "other machine" value.

## 2. Pair the machines

The easy way: open the **Machines** tab on both PCs. With both running on the
same network, each lists the other under **Found on your network**. Check that
the fingerprint shown matches the one on the other PC's "This PC" card, then
press **Add** on both. (Allow DeskBridge through Windows Firewall when asked;
discovery uses UDP port 45455.)

By hand, from the **Link** tab:

1. Each machine shows **This machine's fingerprint**. Press **Copy** and get it
   to the other machine (a chat message to yourself works).
2. Paste it into **Other machine's fingerprint** on the other side.
3. Press **Save config**.

A machine only accepts a connection from the certificate whose fingerprint you
pasted. To re-pair (for example after reinstalling), delete
`%APPDATA%\DeskBridge\identity-*.der` and exchange fingerprints again.

## 3. Connect

- **Laptop (receives input):** role **Client**, then **Start**. It waits on
  port 45454. Allow it through Windows Firewall when asked (Private networks).
- **PC (keyboard and mouse plugged in):** role **Host**, enter the laptop's IP
  address (`ipconfig` on the laptop shows it), then **Start**.

The status dot turns green on both when they are connected.

## 4. Switch

- Press **Scroll Lock** on the PC to send keyboard and mouse to the laptop.
  Press it again to take them back. The **Switch to other machine** button on
  the Link tab does the same.
- With **Switch monitor inputs** on, the monitors follow automatically.
- With **Sync clipboard** on, copied text goes along on every switch.
- **Screen-edge switching** (Host only): set the edge where the laptop "sits".
  Pushing the cursor off that edge switches to the laptop, and pushing it off
  the opposite edge on the laptop switches back. It is off by default, because
  with shared monitors it is easy to trigger by accident.

### Safety nets

- Scroll Lock is handled inside the input hook, so it brings input back to the
  PC even if the link or the rest of the app is stuck.
- If the link drops, input returns to the PC, every held key on the laptop is
  released, and the monitors are switched back to the PC.

## Machines tab

- **This PC**: name, role, address, version and fingerprint, plus the switch to
  announce this PC to other DeskBridge machines on the network.
- **Your machines**: every saved PC with a live dot: green = connected, blue =
  online (DeskBridge running), grey = offline. It also shows each one's
  DeskBridge version and warns when they differ.
  - **Use this machine** points the link at it (and reconnects).
  - **Lock its screen** locks the connected PC, like Win+L.
  - **Wake** sends a Wake-on-LAN packet (fill in the MAC under **Edit**; works
    for PCs with wake-on-LAN enabled, usually on Ethernet).
  - **Edit** changes name, address, port, MAC or fingerprint; **Remove** deletes it.
- **Found on your network**: DeskBridge machines not saved yet, with **Add**.
- **Add a machine by hand**: for PCs on another subnet, where broadcasts do not
  reach.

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
- **Start with Windows** (Link tab) adds DeskBridge to your sign-in apps, hidden
  in the tray. It points at the exe's current location, so move the exe to its
  final folder first.
- **Start the link when DeskBridge opens** connects automatically once paired.
- `deskbridge.exe --background` starts hidden in the tray.

## Config file

`%APPDATA%\DeskBridge\deskbridge.json`:

```json
{
  "role": "Host",
  "peer_addr": "192.168.1.50",
  "port": 45454,
  "peer_fingerprint": "AB:CD:...",
  "machine_name": "DESKTOP-PC",
  "edge": "None",
  "switch_monitors": true,
  "sync_clipboard": true,
  "auto_start_link": true,
  "profiles": {
    "24G4ZR": { "local": 15, "remote": 17, "enabled": true, "label": "Main" },
    "E24-29": { "local": 17, "remote": 15, "enabled": false, "label": "" }
  },
  "monitor_order": ["24G4ZR", "E24-29"],
  "check_updates": true,
  "auto_install_updates": false
}
```

`edge` is one of `None`, `Left`, `Right`, `Top`, `Bottom`.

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
