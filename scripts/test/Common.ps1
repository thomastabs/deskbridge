# Shared helpers for the DeskBridge test scripts. Dot-source it:  . "$PSScriptRoot\Common.ps1"
# Works in Windows PowerShell 5.1 and PowerShell 7.

$ErrorActionPreference = 'Stop'

$Script:DataDir = Join-Path $env:APPDATA 'DeskBridge'
$Script:LogDir = Join-Path $Script:DataDir 'logs'
$Script:Inbox = Join-Path ([Environment]::GetFolderPath('UserProfile')) 'Downloads\DeskBridge'

function Find-DeskBridge {
    <# The DeskBridge exe: the installed one, else a running one, else one next to the repo. #>
    $installed = Join-Path $env:LOCALAPPDATA 'Programs\DeskBridge\deskbridge.exe'
    if (Test-Path $installed) { return $installed }
    $running = Get-Process deskbridge -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($running -and $running.Path) { return $running.Path }
    foreach ($p in @("$PSScriptRoot\..\..\target\release\deskbridge.exe", "$env:USERPROFILE\Downloads\deskbridge.exe", "$env:USERPROFILE\Desktop\deskbridge.exe")) {
        if (Test-Path $p) { return (Resolve-Path $p).Path }
    }
    return $null
}

function Get-HealthReport {
    <# Runs `deskbridge.exe --health-report` and returns the parsed JSON (or $null). #>
    param([string]$Exe)
    if (-not $Exe) { return $null }
    $out = Join-Path $env:TEMP ("deskbridge-health-{0}.json" -f [guid]::NewGuid())
    $p = Start-Process -FilePath $Exe -ArgumentList @('--health-report', "`"$out`"") -PassThru -WindowStyle Hidden
    if (-not $p.WaitForExit(60000)) { try { $p.Kill() } catch {} ; return $null }
    if (-not (Test-Path $out)) { return $null }
    $json = Get-Content $out -Raw -Encoding UTF8
    Remove-Item $out -ErrorAction SilentlyContinue
    return ($json | ConvertFrom-Json)
}

function Get-DeskBridgeConfig {
    $path = Join-Path $Script:DataDir 'deskbridge.json'
    if (Test-Path $path) { return (Get-Content $path -Raw -Encoding UTF8 | ConvertFrom-Json) }
    return $null
}

$Script:Results = New-Object System.Collections.ArrayList

function Write-Check {
    <# Prints and records one check: PASS, WARN or FAIL, with an optional hint. #>
    param([ValidateSet('PASS', 'WARN', 'FAIL', 'INFO')][string]$Status, [string]$What, [string]$Hint = '')
    $color = @{ PASS = 'Green'; WARN = 'Yellow'; FAIL = 'Red'; INFO = 'Gray' }[$Status]
    Write-Host ("[{0}] {1}" -f $Status, $What) -ForegroundColor $color
    if ($Hint) { Write-Host ("       -> {0}" -f $Hint) -ForegroundColor DarkGray }
    [void]$Script:Results.Add([pscustomobject]@{ Status = $Status; Check = $What; Hint = $Hint })
}

function Read-Choice {
    <# Asks until one of the allowed single-letter answers is given. #>
    param([string]$Prompt, [string[]]$Allowed)
    while ($true) {
        $a = (Read-Host $Prompt).Trim().ToUpper()
        if ($a.Length -gt 0 -and $Allowed -contains $a.Substring(0, 1)) { return $a.Substring(0, 1) }
        Write-Host ("Please answer one of: {0}" -f ($Allowed -join ', ')) -ForegroundColor Yellow
    }
}

function Get-TestPlan {
    <# Reads the test cases from docs\TEST-PLAN.md: rows like | SW-01 | PC | P1 | Test | Expected | #>
    param([string]$Path)
    if (-not $Path) { $Path = Join-Path $PSScriptRoot '..\..\docs\TEST-PLAN.md' }
    if (-not (Test-Path $Path)) { throw "Test plan not found at $Path (use -Plan <path to TEST-PLAN.md>)" }
    $area = ''
    $cases = New-Object System.Collections.ArrayList
    foreach ($line in Get-Content $Path -Encoding UTF8) {
        if ($line -match '^### (\w\w): (.+)$') { $area = $Matches[2]; continue }
        if ($line -match '^\|\s*([A-Z]{2}-\d{2})\s*\|\s*([^|]+?)\s*\|\s*(P\d)\s*\|\s*(.+?)\s*\|\s*(.+?)\s*\|\s*$') {
            [void]$cases.Add([pscustomobject]@{
                    Id = $Matches[1]; Machine = $Matches[2]; Priority = $Matches[3]
                    Test = $Matches[4]; Expected = $Matches[5]; Area = $area
                })
        }
    }
    return $cases
}
