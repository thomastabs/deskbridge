# DeskBridge test plan

How DeskBridge is tested: what the automated tests cover on every change,
and the hands-on tests for a real PC and laptop. The hands-on part is driven
by the scripts in [`scripts/test/`](../scripts/test/README.md), which ask
each step, record Pass/Fail/Skip with notes, and collect the logs.

## 1. Setup under test

| | PC | Laptop |
|---|---|---|
| Role | the PC with the keyboard and mouse | driven by another PC |
| Example | Desktop, AOC 24G4ZR on DisplayPort, Lenovo E24-29 on HDMI | HP ProBook 4 G1i: HDMI to the AOC, USB-C to DisplayPort to the Lenovo |
| Network | same home/office network, set to **Private** in Windows | same |

Both machines run the same DeskBridge version (check the Machines tab).

## 2. Automated tests (every change, Windows and Linux)

`cargo test` runs about 80 tests in CI. They cover:

| Area | What is checked |
|---|---|
| Switching (end-to-end) | Real controllers for a PC and two laptops talking over encrypted loopback connections: hotkey cycle, which machine switches the monitors, monitors not wired to a machine stay put, shortcut, Back, scenes, a dropped link, laptops cannot take the keyboard |
| Dimming, mute | Monitors left behind are dimmed and restored; sound is muted while away and only unmuted if DeskBridge muted it |
| Files | Folder round trip byte for byte, names cleaned (no escaping the folder), name clashes, files both ways through the app, Explorer "Send to" queue |
| Preview, clipboard history | Small pictures only while the preview is open; copied text reaches every machine's history without replacing their clipboards |
| Link | TLS handshake with pinned fingerprints, messages, heartbeats |
| Settings | Migrations from 0.2-0.7, plans per machine, scenes, hotkey labels |
| Monitors | Capabilities parsing, VCP codes, input names |
| Health check | Each rule on sample states; every logged error maps to a cause and a fix; the `--health-report` probe |
| Phone remote | Key required (wrong, missing, shorter key refused), every action parsed and checked, served over real HTTP |
| Statistics | Time per machine, midnight split, no double counting, 30 days kept |
| Interface text | Every string has a Portuguese translation and no stale ones remain; both guides have the same sections |

What the automated tests cannot reach: real keyboard hooks, real monitors,
the tray, Explorer, sound devices, the firewall, and timing on real
hardware. That is what the hands-on tests are for.

## 3. Before the hands-on tests

On **each** machine, in PowerShell from the repository folder (or the
folder with the scripts):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\test\Preflight.ps1
```

It checks the version, the install, the firewall rule, the network profile,
the link and discovery ports, the monitors (DDC), and whether the other
machine's link port answers. Fix anything it marks FAIL first; its
suggestions say how.

Then create the test files on the PC:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\test\New-TestFiles.ps1
```

## 4. Hands-on tests

Run the guided runner on each machine. It shows one test at a time, the
steps and the expected result, and records the answer:

```powershell
# On the PC
powershell -ExecutionPolicy Bypass -File .\scripts\test\Run-Tests.ps1 -Machine PC
# On the laptop
powershell -ExecutionPolicy Bypass -File .\scripts\test\Run-Tests.ps1 -Machine Laptop
```

`-Only SW` runs one area, `-From FI-03` resumes. Results go to
`DeskBridge-test-results-<machine>-<date>.csv` and a zip with the logs.

The full list, by area. **M** = machine to do it on. Priority: **P1** must
pass before a release, **P2** should pass, **P3** nice to check.

### SU: Setup and pairing

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| SU-01 | Both | P1 | Fresh start: rename `%APPDATA%\DeskBridge\deskbridge.json`, start DeskBridge | The setup wizard opens on step 1 |
| SU-02 | Both | P1 | Wizard: choose the role and name, Next; pair using the code (same code on both screens), Add on both | Each machine lists the other as connected (green) |
| SU-03 | PC | P1 | Wizard step 3: set each monitor's inputs, use Show | Each monitor shows the right computer when shown |
| SU-04 | PC | P1 | Wizard step 4: press the hotkey twice | "It works: there and back." |
| SU-05 | Both | P2 | Wizard step 5 | Health check lists no problems |
| SU-06 | Both | P2 | Put the old settings back, restart | No wizard; machines and monitors as before |

### SW: Switching

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| SW-01 | PC | P1 | Press the hotkey | Keyboard, mouse and monitors go to the laptop; "LAPTOP" flashes on screen |
| SW-02 | PC | P1 | Press it again | Everything back on the PC; the PC's name flashes; the AOC returns to the PC |
| SW-03 | PC | P1 | Type and click on the laptop: letters, Shift, Ctrl+C/V, Alt+Tab, Windows key | All reach the laptop, nothing reaches the PC |
| SW-04 | PC | P1 | Hold Shift, switch with the hotkey, release | No key stays stuck on either machine |
| SW-05 | PC | P2 | Machine shortcut (e.g. Ctrl+Alt+1) | Goes straight to the laptop; again comes back |
| SW-06 | PC | P2 | Layout: laptop on the right; push the mouse off the right edge; come back through the laptop's left edge | Switches both ways; the cursor appears at the matching height |
| SW-07 | PC | P2 | Back hotkey after going PC to laptop to PC | Returns to the laptop |
| SW-08 | PC | P2 | Tray: Keyboard and mouse to > LAPTOP, then This PC | Both work |
| SW-09 | PC | P2 | Mini window: switch with its buttons, drag it, Full window | Works; stays on top; position remembered |
| SW-10 | PC | P3 | Mouse speed 150 % for the laptop | The cursor on the laptop moves faster; slow moves still work |
| SW-11 | PC | P2 | Full-screen game or video on the PC, push the mouse to the edge | Does not switch; the hotkey still does |
| SW-12 | Both | P1 | While on the laptop, turn off the laptop's Wi-Fi | Within a few seconds the PC has its keyboard back and the monitors return |
| SW-13 | Laptop | P1 | While on the laptop, hold a key, then pull the network | The key is released on the laptop (nothing repeats) |

### MO: Monitors

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| MO-01 | PC | P1 | Monitors tab, Refresh | Both monitors listed with model and current input |
| MO-02 | PC | P1 | After each switch, look at the Log tab | Each monitor "switched to ..."; no errors; "tried again" only if one missed |
| MO-03 | PC | P2 | Scene "AOC only" (untick the Lenovo, Save as scene), switch | Only the AOC moves; the Lenovo stays on the PC |
| MO-04 | PC | P2 | Brightness/contrast sliders; Save as Day/Night; Night, Day buttons | The monitor changes; presets apply to all monitors |
| MO-05 | PC | P2 | Dim monitors left behind on (20 %), scene AOC only, switch away and back | The Lenovo dims while away and returns to its brightness |
| MO-06 | PC | P3 | Test inputs on the Lenovo (last; it may leave it on the laptop) | Each input reported as picture / no signal; returns afterwards |
| MO-07 | PC | P2 | Windows spread over both monitors, switch away and back | Windows end where they were |

### CL: Clipboard

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| CL-01 | Both | P1 | Copy text on the PC, switch, paste on the laptop (and back) | Pasted correctly both ways |
| CL-02 | Both | P2 | Copy a few texts on each machine; Files tab > Clipboard history | All listed, newest first, with the machine; Copy works; search works |
| CL-03 | PC | P2 | Copy a password from a password manager | Not in the history |
| CL-04 | Both | P3 | Copy files in Explorer, switch, paste | Files are not pasted (files go through the Files tab) |

### FI: Files

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| FI-01 | PC | P1 | Files tab, Send files..., `small.txt` | Arrives in the laptop's Downloads\DeskBridge; corner notice; clicking it opens the file |
| FI-02 | PC | P1 | Send a folder: `nested` | Same folder structure on the laptop |
| FI-03 | PC | P2 | Drop `photo.png` on the window | Sent to the laptop |
| FI-04 | PC | P2 | Explorer right-click > Send to > DeskBridge - LAPTOP | Sent without opening DeskBridge |
| FI-05 | PC | P2 | Send `big-200MB.bin`, keep switching and typing during the transfer | Progress shown; keyboard and mouse stay responsive; file complete (`Compare-Received.ps1`) |
| FI-06 | PC | P2 | Cancel a big transfer halfway | Both sides show cancelled; no partial file left |
| FI-07 | Laptop | P1 | Send a file from the laptop to the PC | Arrives on the PC |
| FI-08 | PC | P2 | Send a screenshot | A PNG of all screens arrives on the laptop |
| FI-09 | Both | P3 | Send `ünïcödé name.txt` and a file with the same name twice | Name kept; second becomes "(2)" |

### PR: Preview, sound, statistics, remote

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| PR-01 | PC | P2 | Machines > Preview on the laptop | A window with the laptop's screen, updated about every second; closing it stops it |
| PR-02 | Both | P2 | Mute while away on; play music on both; switch back and forth | Only the machine with the keyboard plays |
| PR-03 | Both | P3 | Mute the laptop yourself, switch to it and away | DeskBridge does not unmute what you muted |
| PR-04 | PC | P3 | Machines > Time on each machine after a few switches | Today's time per machine adds up |
| PR-05 | PC | P2 | Settings > Phone remote on; scan the QR code with a phone | The page opens; switching, Back, scenes, Lock, Day/Night work |
| PR-06 | PC | P2 | Open the address without the key, or with a wrong one | "forbidden" |
| PR-07 | PC | P3 | New address | The old address is refused; the new QR works |

### AD: Administrator, health, errors

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| AD-01 | Laptop | P2 | Without admin mode, open Task Manager on the laptop and type in its search from the PC | Typing does not reach it (expected Windows limit) |
| AD-02 | Laptop | P2 | Settings > Restart as administrator, repeat AD-01 | Typing reaches Task Manager |
| AD-03 | Laptop | P3 | Start with Windows as administrator, sign out and in | DeskBridge runs as administrator without a prompt |
| AD-04 | Both | P2 | Settings > Check everything | Lists the state; nothing red on a working setup |
| AD-05 | PC | P2 | Block DeskBridge in Windows Firewall on the laptop, restart its link | The PC's health check says "on the network but not connecting"; the Log explains the error; "Allow through the firewall" on the laptop fixes it |
| AD-06 | Both | P3 | Copy diagnostics, paste in Notepad | Versions, settings and log; no fingerprints or addresses |
| AD-07 | Both | P3 | Export settings, change something, Import | The exported settings come back |

### LI: Lifecycle

| ID | M | P | Test | Expected |
|---|---|---|---|---|
| LI-01 | Both | P1 | Close the window | Keeps running in the tray; the tray menu works |
| LI-02 | Both | P2 | Move and resize the window, quit, start | Same place and size |
| LI-03 | Both | P2 | Open hidden in the tray on; sign out and in | Starts hidden; the tray icon opens it |
| LI-04 | Laptop | P2 | Sleep the laptop for a minute, wake it | Reconnects by itself within about 10 seconds |
| LI-05 | Both | P2 | Updates > Check now (when a newer version exists) | Installs and restarts; settings kept |
| LI-06 | Both | P3 | Language: Português | All text in Portuguese, Help in Portuguese |

## 5. Pass criteria for a release

- All P1 pass on both machines.
- No more than two P2 failures, each with an issue filed.
- `Collect-Diagnostics.ps1` output attached to every failure.

## 6. Reporting

Each run writes a CSV and a zip with `deskbridge.log`, the health report
and the settings (fingerprints and addresses removed). Attach the zip to a
GitHub issue, or paste "Copy diagnostics" from Settings.
