# DeskBridge help

DeskBridge lets one keyboard, mouse and set of monitors work with several
computers. Press a key, or push the mouse off a screen edge, and the keyboard,
the mouse and the monitors' inputs all move to another machine. This guide is
also in the app (Help tab).

## Quick start

The first time DeskBridge opens, a setup wizard walks through these steps.

1. Run DeskBridge on every computer. Press **Install** in the bar at the top so
   it appears in the Start menu and Windows Search.
2. In every monitor's own on-screen menu, turn on **DDC/CI**.
3. **Settings** tab: on the computer with the keyboard and mouse plugged in,
   choose **the PC with the keyboard and mouse**. On the others choose
   **driven by another PC**.
4. **Machines** tab, on every computer: the others appear under **Found on
   your network**. Check the fingerprint matches, press **Add**. Allow
   DeskBridge through Windows Firewall when asked.
5. **Monitors** tab, on the PC with the keyboard: for every monitor, pick the
   input this PC is on and the input each machine is on (**Not connected** for
   machines that are not plugged into it).
6. Press **Scroll Lock** to switch. Press it again to go to the next machine,
   and back to this PC after the last one.

## Switching between computers

- **The hotkey** (Scroll Lock unless you change it in Settings) cycles: this PC,
  then each connected machine, then back. It always works, even if a machine
  stops responding.
- **A shortcut per machine**: Machines tab, **Edit**, **Shortcut**, for example
  Ctrl+Alt+1. Pressing it goes straight to that machine, and again comes back.
- **Screen edges**: drag a machine to a side in the **Layout** box. Pushing the
  mouse off that edge switches to it; on the machine, the opposite edge comes
  back. Machines under **Hotkey only** have no edge.
- **Buttons**: **Use keyboard and mouse here** on a machine, or **Switch
  machines** in the tray menu.
- **Clipboard**: copied text goes with you on every switch. Files are sent
  from the Files tab (below).
- If a connection drops, keyboard and mouse come back to this PC, keys held on
  the other machine are released, and the monitors are sent back.

## Handy extras

- **Name on screen**: when the keyboard arrives on a machine, its name shows
  in the middle of the screen for a second (Settings, When switching).
- **Back**: Settings can give a hotkey (for example Ctrl+Alt+Backspace) that
  returns to the machine you used before. The tray menu has it too.
- **Tray menu**: **Keyboard and mouse to** and **Lock the screen of** list
  every machine; **Monitors that follow** switches scenes; **Send a
  screenshot** sends a picture of all screens.
- **Wake on shortcut**: a machine's own shortcut sends Wake-on-LAN when it is
  off, if its MAC is filled in.
- **Games**: while a full-screen app is in front, screen edges do nothing, so
  the mouse is not pulled to another machine mid-game. Hotkeys still work.
- **Recent switches** (Machines tab) lists where the keyboard went and when;
  **Time on each machine** shows today's and the last 7 days' totals.
- **Mini window**: the **Mini** button (top right) turns the window into a
  small bar that stays on top, with a button per machine and Back.
- **Preview** (Machines tab) shows a connected machine's screen in a small
  window, about once a second, without switching.
- **Mouse speed** per machine (Machines, Edit), when one machine's cursor
  feels slower.
- **Sound**: Settings can mute each computer while the keyboard is on
  another one, and unmute it when you come back.
- **Dim**: Settings can dim the monitors that stay on this PC while you work
  on another machine.
- **Phone remote**: Settings, Phone remote: scan the QR code to switch
  machines, change scenes, lock, wake and set Day/Night from a phone.

## Monitors tab

- Each detected monitor has a card. **Showing** is the input it displays now.
- **This machine is on** and **<machine> is on**: the inputs each computer is
  plugged into. **Show** tests one. Inputs marked "(not listed)" are not in the
  monitor's own list, but some monitors accept them anyway.
- **Switch with keyboard & mouse**: untick monitors that should stay put.
- **Name** and **Move up / Move down**: label monitors and set their order.
- **Show this PC on all** / **Show <machine> on all**: switch only the monitors,
  not the keyboard.
- **Monitors that follow**: save scenes such as "Both screens" or "AOC only"
  (tick the monitors, type a name, **Save as scene**) and pick one here or in
  the tray menu.
- **Brightness** and **Contrast** sliders, when the monitor reports them.
  **Save as Day** / **Save as Night** store the current values; the **Day** and
  **Night** buttons at the top apply them to every monitor.
- **Test inputs** tries each input for a few seconds and reports which show a
  picture, then comes back. If one shows another computer, this PC can lose
  the monitor until it is switched back from there.
- After a switch DeskBridge checks every monitor and tries again on any that
  did not change (Settings, **Check the monitors after switching**).
- **Saved monitors not detected right now**: a monitor showing another computer
  disappears from Windows. **Forget** removes ones you no longer use.
- The PC with the keyboard keeps this table and tells whichever machine is on
  screen which inputs to select (a monitor usually only obeys the computer it
  is showing).

## Windows staying in place

When a monitor switches away, Windows thinks it was unplugged and moves its
windows to the other screens. With **Put windows back where they were** on
(Settings), DeskBridge remembers every window's position before the monitors
leave and restores them when they come back. Windows that run as administrator
are only restored when DeskBridge runs as administrator too.

## Files

- **Files** tab: **Send files...** or **Send a folder...**, or drop files on the
  DeskBridge window. Pick the machine under **Send to**.
- The **Files** tab shows **(1)**, **(2)**... when files arrive, and a notice
  pops up in the corner: click it to open the file.
- **Send a screenshot** captures every screen of this machine and sends it.
- **Explorer**: right-click files, **Send to**, **DeskBridge - <machine>**
  (Settings, Files, turns these entries on or off).
- Received files are saved in **Downloads\DeskBridge**. **Open received files**
  opens that folder. Files with the same name get "(2)", "(3)"...
- Transfers show progress and can be cancelled. They travel over the same
  encrypted link.

## Machines tab

- **This PC**: name, role, address, version and fingerprint.
- **Pairing code**: next to each machine, a six-digit code. Both PCs show the
  same code for each other; check it matches before adding.
- **Your machines**: green dot = connected, blue = online (DeskBridge running),
  grey = offline. A warning appears if its DeskBridge version differs.
- **Edit**: address, port, MAC, fingerprint, **Connect whenever the link runs**,
  the **Side** and the **Shortcut**.
- **Lock its screen** locks it, like Win+L. **Wake** sends a Wake-on-LAN packet
  (fill in the MAC; usually only over Ethernet).
- **Layout**: drag machines around **This PC** to set which edge leads where.
- **Add a machine by hand**: for computers discovery cannot see (another subnet).

## Settings tab

- **Link**: the state of each connection, **Start**, **Stop** and **Restart**.
- **This machine**: role, name and port, and the switch hotkey.
- **When switching**: monitors, window positions and clipboard text.
- **Startup**: start the link when DeskBridge opens; start with Windows.
- **Administrator mode**: see below.
- **Language**: English or Portuguese, or the same as Windows.
- **Health check**: **Check everything** looks at the connections, monitors,
  hotkey and versions, and offers a fix next to each problem (for example
  **Allow through the firewall**). **Run setup again** reopens the setup
  wizard.
- **Bug reports**: **Open log folder** shows `deskbridge.log`; **Copy
  diagnostics** copies versions, settings (without fingerprints or
  addresses) and the last 200 log lines.
- **Backup**: **Export settings...** and **Import settings...** move machines,
  monitors and options to a new PC. The PC's identity is not included.

## Administrator windows, UAC and the lock screen

- Windows does not let normal programs type into windows that run as
  administrator (Task Manager, installers, admin terminals). **Restart as
  administrator** (Settings) on the machine being driven fixes that.
  **Start with Windows as administrator** does it at every sign-in without a
  prompt.
- UAC prompts, Ctrl+Alt+Del and the sign-in and lock screens are a separate,
  secure desktop. No program running in your session can type there, even as
  administrator. Reaching it needs a service running as SYSTEM, which
  DeskBridge does not install: on a work laptop that is something IT would have
  to approve. Use that computer's own keyboard there, or **Lock its screen**
  and unlock with its keyboard or Windows Hello.

## Tray icon

- The dot shows the state: grey = link off, yellow = waiting, green =
  connected, blue = keyboard and mouse on another machine.
- Left-click opens the window. Right-click for **Open**, **Switch machines**,
  **Install update** and **Quit**.
- Closing the window only hides it. Use **Quit** in the tray menu to exit.

## Updates and installing

- The **Updates** tab checks GitHub for new versions at start and every six
  hours. **Install and restart** updates in place. Downloads are checked
  against the release's SHA-256 checksum.
- **Install updates automatically** never restarts while keyboard and mouse are
  on another machine.
- Update every computer: different versions may refuse to connect.
- **Installation** puts DeskBridge in the Start menu, Windows Search and
  Settings > Apps. Uninstalling keeps your settings.

## Troubleshooting

- **Start with Settings, Check everything**: it names the likely cause and
  offers a fix. In the Log tab, known errors have an explanation under them.

- **No monitors listed**: turn on DDC/CI in the monitor's menu and press
  Refresh. Some docks and adapters block DDC.
- **"Windows no longer sees this monitor"**: it is showing another computer.
  Switch from there (DeskBridge running) or with the monitor's own button.
- **A monitor jumps straight back**: nothing with a signal is plugged into that
  input. Test with the other computer connected and awake.
- **Stuck on "Connecting"**: check the other computer is on, its address is
  right and Windows Firewall allows DeskBridge (TCP 45454, UDP 45455).
- **"does not match the paired fingerprint"**: re-add the machine on both sides.
- **Hotkey does nothing**: another app may use the same keys. Pick another
  combination in Settings.
- **SmartScreen warning**: the app is not code-signed. Choose "More info",
  then "Run anyway", if you trust the build.
- **Work computers**: ask IT before installing. Tools that capture and inject
  input can be flagged by security software.
- **Reporting a bug**: Settings, **Copy diagnostics**, and paste it in the
  issue (or attach `deskbridge.log`).
- **Clipboard history** (Files tab): the last texts copied on any machine,
  kept in memory only. Passwords from password managers are left out.

## Security

- Links are encrypted (TLS 1.3) and each computer only accepts the computers
  you added, identified by their fingerprints.
- Network discovery only shares name, version, role and fingerprint, and is
  never trusted on its own. Turn it off on networks you do not trust.
- Received files only ever go into Downloads\DeskBridge; names that try to
  reach other folders are cleaned.
- Settings, the identity and the log are in `%APPDATA%\DeskBridge`.
