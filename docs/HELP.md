# DeskBridge help

DeskBridge lets one keyboard, mouse and set of monitors work with two
computers. Press a key and the keyboard, the mouse and the monitors' inputs all
move to the other machine. This guide is also in the app (Help tab).

## Quick start

1. Run DeskBridge on both computers. Press **Install** in the bar at the top so
   it appears in the Start menu and Windows Search.
2. On each computer, in every monitor's own on-screen menu, turn on **DDC/CI**.
3. **Monitors** tab, on each computer: for every monitor, pick which input this
   computer is plugged into and which input the other computer uses. Tick
   **Switch with keyboard & mouse** on the monitors both computers share.
4. **Link** tab: choose **Host** on the computer with the keyboard and mouse
   plugged in, and **Client** on the other.
5. **Machines** tab, on both: the other computer appears under **Found on your
   network**. Check its fingerprint matches, press **Add**. Allow DeskBridge
   through Windows Firewall when asked.
6. Press **Scroll Lock** on the host to switch. Press it again to come back.

## Switching between computers

- **Scroll Lock** on the host sends keyboard and mouse to the other computer,
  and switches the ticked monitors to it. Press it again to come back.
- The tray menu's **Switch machines** and the Link tab's button do the same.
- **Screen edge** (optional, Link tab): push the cursor off the chosen edge to
  switch, and off the opposite edge on the other computer to come back. It is
  off by default, because with shared monitors edges are easy to hit by mistake.
- **Clipboard**: copied text goes with you on every switch (can be turned off).
- Scroll Lock always brings input back to the host, even if the other computer
  or the connection stops responding.
- If the connection drops, keyboard and mouse return to the host, and any key
  held on the other computer is released.

## Monitors tab

- Each detected monitor has a card. **Showing** is the input it displays now.
- **This machine is on / Other machine is on**: the inputs each computer is
  plugged into. Inputs marked "(not listed)" are not in the monitor's own list,
  but some monitors accept them anyway.
- **Switch with keyboard & mouse**: untick monitors that only one computer uses.
  They stay put when you switch.
- **Name** and **Move up / Move down**: label monitors and set their order. They
  switch in this order.
- **Switch to other machine / this machine** on a card tests one monitor. The
  buttons at the top test all ticked monitors at once.
- **Saved monitors not detected right now**: a monitor showing the other
  computer disappears from Windows. **Forget** removes ones you no longer use.

## Machines tab

- **This PC**: name, role, address, version and fingerprint.
- **Your machines**: green dot = connected, blue = online (DeskBridge running),
  grey = offline. A warning appears if its DeskBridge version differs.
- **Use this machine** connects the link to it.
- **Lock its screen** locks the connected computer, like Win+L.
- **Wake** sends a Wake-on-LAN packet. Fill in the computer's MAC address under
  **Edit**. It usually works only over Ethernet, with wake-on-LAN enabled.
- **Found on your network**: other DeskBridge computers not saved yet.
- **Add a machine by hand**: for computers discovery cannot see (another subnet).

## Link tab

- **Role**: Host (keyboard and mouse plugged in) or Client.
- **Start / Stop**: the connection. With **Start the link when DeskBridge
  opens**, it connects by itself once paired.
- **Pairing**: this computer's fingerprint, and the other computer's. The
  Machines tab fills this in for you.
- **Start with Windows**: starts hidden in the tray when you sign in.

## Tray icon

- The dot on the icon shows the state: grey = link off, yellow = waiting,
  green = connected, blue = keyboard and mouse on the other computer.
- Left-click opens the window. Right-click for **Open**, **Switch machines**,
  **Install update** and **Quit**.
- Closing the window only hides it. Use **Quit** in the tray menu to exit.

## Updates and installing

- The **Updates** tab checks GitHub for new versions at start and every six
  hours. **Install and restart** updates in place. Downloads are checked
  against the release's SHA-256 checksum.
- **Install updates automatically** never restarts while keyboard and mouse are
  on the other computer.
- Update both computers: computers on different versions may refuse to connect.
- **Installation** puts DeskBridge in the Start menu, Windows Search and
  Settings > Apps. Uninstalling keeps your settings.

## Troubleshooting

- **No monitors listed**: turn on DDC/CI in the monitor's menu and press
  Refresh. Some docks and adapters block DDC.
- **"Windows no longer sees this monitor"**: it is showing the other computer.
  Switch it back from there (DeskBridge running) or with its own input button.
- **A monitor jumps straight back**: nothing with a signal is plugged into that
  input. Test with the other computer connected and awake.
- **Host stuck on "Connecting"**: check the other computer is on, its address
  is right and Windows Firewall allows DeskBridge (TCP 45454, UDP 45455).
- **"does not match the paired fingerprint"**: re-add the machine on both sides.
- **Keys do nothing in some windows**: Windows blocks injected input into
  administrator windows, UAC prompts and the lock screen. Use that computer's
  own keyboard there.
- **SmartScreen warning**: the app is not code-signed yet. Choose "More info",
  then "Run anyway", if you trust the build.
- **Work computers**: ask IT before installing. Tools that capture and inject
  input can be flagged by security software.

## Security

- The link is encrypted (TLS 1.3) and each computer only accepts the one
  computer you paired with, identified by its fingerprint.
- Network discovery only shares name, version, role and fingerprint, and is
  never trusted on its own. Turn it off on networks you do not trust.
- Settings and the computer's identity are in `%APPDATA%\DeskBridge`.
