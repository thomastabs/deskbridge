# DeskBridge test scripts

PowerShell scripts for testing DeskBridge on a real PC and laptop. They work
in Windows PowerShell 5.1 (built into Windows) and PowerShell 7. Run them
from the repository folder; if PowerShell refuses to run scripts, put
`powershell -ExecutionPolicy Bypass -File` in front, as below.

The test cases live in [docs/TEST-PLAN.md](../../docs/TEST-PLAN.md); the
runner reads them from there.

| Script | Where | What it does |
|---|---|---|
| `Preflight.ps1` | PC and laptop | Checks the install, version, settings, monitors (DDC), firewall, network profile, ports, and whether the other machine answers. Writes a CSV. `-Peer <name or IP>` also tests a specific machine. |
| `New-TestFiles.ps1` | PC | Creates "DeskBridge test files" on the Desktop: a small file, a nested folder, a unicode name, a PNG, a 200 MB file and `hashes.json`. |
| `Compare-Received.ps1` | Laptop | After the folder was sent: checks every received file against `hashes.json` and looks for leftover `.part` files. |
| `Run-Tests.ps1` | PC and laptop | Guided hands-on tests: shows each step and the expected result, records Pass/Fail/Skip and a note, saves a CSV, and collects diagnostics if anything failed. |
| `Collect-Diagnostics.ps1` | either | Zips the log, a health report and the settings with fingerprints, addresses, MACs and the remote key removed. |

## A full test session

```powershell
# 1. Both machines
powershell -ExecutionPolicy Bypass -File .\scripts\test\Preflight.ps1

# 2. PC: test files
powershell -ExecutionPolicy Bypass -File .\scripts\test\New-TestFiles.ps1

# 3. Guided tests (PC first, then the laptop)
powershell -ExecutionPolicy Bypass -File .\scripts\test\Run-Tests.ps1 -Machine PC
powershell -ExecutionPolicy Bypass -File .\scripts\test\Run-Tests.ps1 -Machine Laptop

# 4. Laptop, after sending the test folder (test FI-02 / FI-05)
powershell -ExecutionPolicy Bypass -File .\scripts\test\Compare-Received.ps1
```

Shorter runs: `-Priority P1` (release blockers only), `-Only SW,MO` (some
areas), `-From FI-03` (resume).
