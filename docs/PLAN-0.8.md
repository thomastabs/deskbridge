# DeskBridge 0.8 implementation plan

Twelve features in one release. Every item lists what it does, how it is
built, where the code goes, and how it is tested. Automated tests run in CI on
Windows and Linux; the hardware checks are in [TEST-PLAN.md](TEST-PLAN.md) and
the scripts in `scripts/test/`.

Compatibility: no protocol version change. New messages (`PreviewRequest`,
`Preview`, `ClipCopied`) are ignored by 0.7 peers, so a 0.7 laptop still
works with a 0.8 PC; the new features need both on 0.8.

| # | Feature | Where | Automated tests |
|---|---|---|---|
| 1 | Setup wizard | `app/wizard.rs` | step logic, every string translated |
| 2 | Health check + "Fix it" | `health.rs`, `app/health_ui.rs` | each check on sample states |
| 3 | Better errors | `health.rs` (`explain`) | known errors map to causes and fixes |
| 4 | Dim the screens you left | `core.rs`, `monitor.rs` | e2e: dim on leave, restore on return |
| 5 | Mini window | `app.rs` (compact mode) | UI smoke (screenshot mode) |
| 6 | Out of the way | `main.rs`, `app.rs` | window state round trip |
| 7 | Statistics | `stats.rs` | day split, midnight, persistence |
| 8 | Mouse speed per machine | `input/*`, `core.rs` | scaling maths |
| 9 | Audio follows | `audio.rs` | e2e: mute on leave, unmute on return (stub) |
| 10 | Phone remote | `remote.rs` | HTTP: token, commands, wrong token refused |
| 11 | Live preview | `core.rs`, `desktop.rs` | e2e: request -> images -> stop |
| 12 | Clipboard history | `cliphistory.rs`, `core.rs` | dedupe, limit, shared between machines |

## 1. Setup wizard

- Opens on first run (no machines and no monitor settings) and from Settings
  "Run setup again". Five steps, Back/Next, Skip at any time:
  1. Role and name.
  2. Pair: machines found on the network with their pairing code, Add.
  3. Monitors: for each monitor, the input this PC is on and the input the
     machine is on, with Show and Test inputs.
  4. Hotkey: pick it, then "Try it now" waits for one switch there and back.
  5. Done: summary and a health check.
- `Config.setup_done` marks it finished. Existing users are marked done by
  the migration so it does not appear for them.

## 2. Health check

- `health::check(&Snapshot) -> Vec<Finding>`; a finding is OK, Warning or
  Problem, with a sentence and an optional fix. Pure function over a
  snapshot (config, statuses, monitors, discovery, capture state, versions,
  recent log), so every rule is unit-tested.
- Checks: identity; role and machines; each machine reachable, connected,
  same version; firewall (seen on the network but not connecting); monitors
  found, DDC readable, inputs set for each machine, duplicate inputs;
  keyboard capture running; hotkey not a plain letter; update available;
  administrator mode on driven machines; recent errors in the log.
- Shown in Settings ("Check everything") and at the end of the wizard. Also
  `deskbridge.exe --health-report <file>` writes the report as JSON for the
  test scripts (config, monitors and reachability; no GUI).

## 3. Better errors

- `health::explain(error) -> Option<Explanation>` maps known failures to a
  likely cause and a fix: connection refused or timed out (firewall, wrong
  address, app not running), fingerprint mismatch (re-pair), protocol
  mismatch (update), monitor vanished (showing another computer), DDC
  failure (DDC/CI off), access denied (administrator).
- The Log tab shows the explanation under such lines with a Fix button where
  one exists.
- Fixes: add a Windows Firewall rule for DeskBridge (one administrator
  prompt, `netsh advfirewall`), restart the link, open the Machines tab,
  install the update.

## 4. Dim the screens you left

- Setting "Dim monitors that stay on this PC while I'm on another machine"
  (off by default) and a level (default 20 %).
- When the keyboard leaves this PC, monitors not in the switch plan are
  dimmed through DDC brightness; when it returns, their brightness comes
  back. The monitor worker remembers the original values (`Cmd::Dim` /
  `Cmd::Undim`), so a crash never loses more than one value.

## 5. Mini window

- "Mini" button in the tab bar: the window becomes a small always-on-top
  bar showing where the keyboard is, with a button per machine, Back and
  "Full window". Size and position remembered separately.

## 6. Out of the way

- Window size and position remembered between runs (eframe persistence).
- After an update the app restarts hidden in the tray if it was hidden.
- Setting "Start minimised to the tray".

## 7. Statistics

- `stats.rs`: seconds on each machine per day, from the switch events,
  split at midnight, saved in `%APPDATA%\DeskBridge\stats.json` once a
  minute and on exit. Last 30 days kept.
- Machines tab: "Today" and "Last 7 days" bars per machine.

## 8. Mouse speed per machine

- Per-machine "Mouse speed" (50 %-200 %) on the PC. Forwarded mouse
  movement is scaled before sending; the remainder is carried so slow
  movements are not lost.

## 9. Audio follows

- On each machine: "Mute this machine while the keyboard is elsewhere".
  The machine mutes its default output when it hands over and unmutes when
  it gets the keyboard back, only if DeskBridge muted it.
- Windows Core Audio (`IAudioEndpointVolume`) through the `windows` crate;
  a stub elsewhere so the logic is tested everywhere.

## 10. Phone remote

- Off by default. When on, the PC serves a small page on port 45456 with
  buttons: each machine, This PC, Back, scenes, Lock, Wake, Day/Night.
- A random 128-bit key in the address (`/?k=...`), shown as a QR code in
  Settings. Wrong or missing key: 403. A new key can be made at any time.
- Plain HTTP on the local network only; the page says so.

## 11. Live preview

- Machines tab "Preview" on a connected machine opens a window with its
  screen, updated about once a second. The machine sends a small PNG (at
  most 640 px wide) only while the preview is open (`PreviewRequest`), and
  never more than one frame in flight.

## 12. Clipboard history

- Each machine keeps the last 25 texts copied on it or received from the
  other machines (memory only, never written to disk). Text marked by
  password managers as private is skipped.
- When "Copy clipboard text" is on, a text copied on one machine is added to
  the others' history (`ClipCopied`) without replacing their clipboard.
- Files tab "Clipboard history": search, Copy, Clear.

## Order of work

1. Statistics, mouse speed, clipboard history, explain(): pure logic and
   tests first.
2. Controller: dimming, audio, preview, clipboard sharing; end-to-end tests.
3. Health check, phone remote, `--health-report`.
4. UI: wizard, health panel, mini window, statistics, preview window,
   history, settings, translations.
5. Docs, test plan, scripts, screenshots, CI, release.
