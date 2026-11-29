<#
.SYNOPSIS
  On the receiving machine: checks the received test files against hashes.json.
  Send the whole "DeskBridge test files" folder first (it includes hashes.json).
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\test\Compare-Received.ps1
#>
param([string]$Path = '')
. "$PSScriptRoot\Common.ps1"
if (-not $Path) {
    $Path = Get-ChildItem $Script:Inbox -Directory -Filter 'DeskBridge test files*' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $Path -or -not (Test-Path (Join-Path $Path 'hashes.json'))) {
    Write-Check FAIL "No received test folder with hashes.json in $Script:Inbox" 'Send the "DeskBridge test files" folder from the other machine first.'
    exit 1
}
$expected = Get-Content (Join-Path $Path 'hashes.json') -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($p in $expected.PSObject.Properties) {
    $file = Join-Path $Path $p.Name
    if (-not (Test-Path $file)) { Write-Check FAIL "Missing: $($p.Name)"; continue }
    $h = (Get-FileHash -Algorithm SHA256 $file).Hash
    if ($h -eq $p.Value) { Write-Check PASS "Identical: $($p.Name)" } else { Write-Check FAIL "Different: $($p.Name)" 'The transfer was corrupted or is still running.' }
}
$parts = Get-ChildItem $Script:Inbox -Recurse -Filter '*.part' -ErrorAction SilentlyContinue
if ($parts) { Write-Check WARN ("{0} unfinished .part file(s) in the inbox" -f @($parts).Count) 'Expected only while a transfer is running or after a cancel (they should be removed).' }
$fails = @($Script:Results | Where-Object Status -eq 'FAIL').Count
if ($fails) { exit 1 }
