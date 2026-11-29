<#
.SYNOPSIS
  Guided hands-on tests from docs\TEST-PLAN.md. Shows each test, records Pass/Fail/Skip
  with a note, and at the end saves a CSV and a diagnostics zip.
.PARAMETER Machine
  PC or Laptop: which tests to show (tests marked Both are shown on both).
.PARAMETER Only
  Only these areas, e.g. -Only SW,FI
.PARAMETER From
  Start at this test id, e.g. -From FI-03
.PARAMETER Priority
  Highest priority to include: P1 (must), P2 (default), P3 (all).
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\test\Run-Tests.ps1 -Machine PC
#>
param(
    [Parameter(Mandatory = $true)][ValidateSet('PC', 'Laptop')][string]$Machine,
    [string[]]$Only = @(),
    [string]$From = '',
    [ValidateSet('P1', 'P2', 'P3')][string]$Priority = 'P3',
    [string]$Plan = ''
)
. "$PSScriptRoot\Common.ps1"

$cases = Get-TestPlan -Path $Plan | Where-Object {
    ($_.Machine -eq $Machine -or $_.Machine -eq 'Both') -and
    ([int]$_.Priority.Substring(1) -le [int]$Priority.Substring(1)) -and
    ($Only.Count -eq 0 -or $Only -contains $_.Id.Substring(0, 2))
}
$cases = @($cases)
if ($From) {
    $start = -1
    for ($i = 0; $i -lt $cases.Count; $i++) { if ($cases[$i].Id -eq $From) { $start = $i; break } }
    if ($start -lt 0) { throw "No test $From for $Machine" }
    $cases = $cases[$start..($cases.Count - 1)]
}
if ($cases.Count -eq 0) { Write-Host 'No tests match.' -ForegroundColor Yellow; exit 0 }

$csv = Join-Path (Get-Location) ("DeskBridge-test-results-{0}-{1:yyyyMMdd-HHmm}.csv" -f $Machine, (Get-Date))
Write-Host ("{0} tests for the {1}. Answer P = pass, F = fail, S = skip, Q = quit (results so far are kept)." -f $cases.Count, $Machine) -ForegroundColor Cyan
Write-Host "Results: $csv"
$results = New-Object System.Collections.ArrayList
$n = 0
foreach ($c in $cases) {
    $n++
    Write-Host ''
    Write-Host ("[{0}/{1}] {2}  ({3}, {4})  {5}" -f $n, $cases.Count, $c.Id, $c.Priority, $c.Machine, $c.Area) -ForegroundColor Cyan
    Write-Host ("  Do:       {0}" -f ($c.Test -replace '\*\*', ''))
    Write-Host ("  Expected: {0}" -f ($c.Expected -replace '\*\*', '')) -ForegroundColor Gray
    $a = Read-Choice -Prompt '  Result [P/F/S/Q]' -Allowed @('P', 'F', 'S', 'Q')
    if ($a -eq 'Q') { break }
    $note = ''
    if ($a -eq 'F') { $note = Read-Host '  What happened?' }
    elseif ($a -eq 'S') { $note = Read-Host '  Why skipped? (Enter for none)' }
    $status = @{ P = 'PASS'; F = 'FAIL'; S = 'SKIP' }[$a]
    [void]$results.Add([pscustomobject]@{
            Id = $c.Id; Priority = $c.Priority; Area = $c.Area; Machine = $Machine
            Result = $status; Note = $note; Test = $c.Test; When = (Get-Date -Format s)
        })
    $results | Export-Csv -NoTypeInformation -Encoding UTF8 $csv
}

Write-Host ''
$pass = @($results | Where-Object Result -eq 'PASS').Count
$fail = @($results | Where-Object Result -eq 'FAIL')
$skip = @($results | Where-Object Result -eq 'SKIP').Count
$color = 'Green'; if ($fail.Count) { $color = 'Red' }
Write-Host ("Passed {0}, failed {1}, skipped {2}." -f $pass, $fail.Count, $skip) -ForegroundColor $color
$p1fail = @($fail | Where-Object Priority -eq 'P1')
if ($p1fail.Count) { Write-Host ("P1 failures (release blockers): {0}" -f (($p1fail | ForEach-Object Id) -join ', ')) -ForegroundColor Red }
foreach ($f in $fail) { Write-Host ("  {0}: {1}" -f $f.Id, $f.Note) -ForegroundColor Red }
if ($fail.Count) {
    Write-Host 'Collecting diagnostics for the failures...' -ForegroundColor Gray
    & "$PSScriptRoot\Collect-Diagnostics.ps1" | Out-Null
}
Write-Host "Saved: $csv"
