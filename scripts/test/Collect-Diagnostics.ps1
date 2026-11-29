<#
.SYNOPSIS
  Zips the DeskBridge log, a health report and the settings (fingerprints, addresses,
  MACs and the remote key removed) for a bug report.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\test\Collect-Diagnostics.ps1
#>
param([string]$OutDir = (Get-Location).Path)
. "$PSScriptRoot\Common.ps1"

$stage = Join-Path $env:TEMP ("deskbridge-diag-{0:yyyyMMdd-HHmmss}" -f (Get-Date))
New-Item -ItemType Directory -Force -Path $stage | Out-Null

if (Test-Path $Script:LogDir) { Copy-Item (Join-Path $Script:LogDir '*') $stage -ErrorAction SilentlyContinue }

$cfg = Get-DeskBridgeConfig
if ($cfg) {
    $i = 0
    foreach ($m in @($cfg.machines)) {
        $i++
        $m.fingerprint = "machine$i"
        if ($m.address) { $m.address = '(set)' }
        if ($m.mac) { $m.mac = '(set)' }
    }
    foreach ($name in 'peer_fingerprint', 'peer_addr', 'remote_key') {
        if ($cfg.PSObject.Properties[$name]) { $cfg.$name = '' }
    }
    foreach ($p in $cfg.profiles.PSObject.Properties) {
        if ($p.Value.inputs) {
            $n = 0
            $clean = [ordered]@{}
            foreach ($k in $p.Value.inputs.PSObject.Properties) { $n++; $clean["machine$n"] = $k.Value }
            $p.Value.inputs = $clean
        }
    }
    $cfg | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $stage 'settings-redacted.json') -Encoding UTF8
}

$exe = Find-DeskBridge
$report = Get-HealthReport -Exe $exe
if ($report) {
    foreach ($m in @($report.machines)) { if ($m.address) { $m.address = '(set)' } }
    $report | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $stage 'health-report.json') -Encoding UTF8
}
@(
    "Computer: $env:COMPUTERNAME"
    "Windows: $([Environment]::OSVersion.VersionString)"
    "DeskBridge: $exe"
    "Collected: $(Get-Date -Format o)"
) | Set-Content (Join-Path $stage 'about.txt') -Encoding UTF8

$zip = Join-Path $OutDir ("DeskBridge-diagnostics-{0}-{1:yyyyMMdd-HHmm}.zip" -f $env:COMPUTERNAME, (Get-Date))
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
Remove-Item $stage -Recurse -Force
Write-Host "Diagnostics saved: $zip" -ForegroundColor Green
$zip
