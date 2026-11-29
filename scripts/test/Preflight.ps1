<#
.SYNOPSIS
  Checks this machine is ready for DeskBridge testing. Run it on the PC and on the laptop.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\test\Preflight.ps1
#>
param([string]$Peer = '')
. "$PSScriptRoot\Common.ps1"

Write-Host "DeskBridge preflight on $env:COMPUTERNAME" -ForegroundColor Cyan
Write-Host ''

# 1. The app
$exe = Find-DeskBridge
if ($exe) { Write-Check PASS "DeskBridge found: $exe" }
else { Write-Check FAIL 'DeskBridge not found' 'Download deskbridge.exe from the GitHub releases and press Install in the app.'; }
$installed = Test-Path (Join-Path $env:LOCALAPPDATA 'Programs\DeskBridge\deskbridge.exe')
if ($installed) { Write-Check PASS 'Installed (Start menu, Windows Search)' }
else { Write-Check WARN 'Not installed' 'Open DeskBridge and press Install in the bar at the top.' }
$proc = Get-Process deskbridge -ErrorAction SilentlyContinue
if ($proc) { Write-Check PASS ("Running (PID {0})" -f ($proc | Select-Object -First 1).Id) }
else { Write-Check WARN 'DeskBridge is not running' 'Start it before the hands-on tests.' }

# 2. Settings and health report
$cfg = Get-DeskBridgeConfig
if ($cfg) {
    $role = if ($cfg.role -eq 'Host') { 'PC with the keyboard and mouse' } else { 'driven by another PC' }
    Write-Check INFO ("Role: {0}; name: {1}; port: {2}" -f $role, $cfg.machine_name, $cfg.port)
    if (@($cfg.machines).Count -gt 0) { Write-Check PASS ("Machines added: {0}" -f ((@($cfg.machines) | ForEach-Object { $_.name }) -join ', ')) }
    else { Write-Check FAIL 'No machines added' 'Machines tab: add the other computer (on both computers).' }
} else {
    Write-Check WARN 'No settings yet' 'Start DeskBridge once; the setup wizard opens.'
}

$report = $null
if ($exe) {
    Write-Host 'Running the health report (reads the monitors, can take ~10 s)...' -ForegroundColor Gray
    $report = Get-HealthReport -Exe $exe
    if (-not $report) {
        Write-Check WARN 'Health report not available' 'Needs DeskBridge 0.8 or later.'
    } else {
        Write-Check INFO ("Version {0}, administrator: {1}" -f $report.app_version, $report.elevated)
        $mons = @($report.monitors)
        if ($mons.Count -eq 0) { Write-Check FAIL 'No monitors answer DDC/CI' "Turn on DDC/CI in each monitor's menu; some docks and adapters block it." }
        foreach ($m in $mons) {
            if ($null -ne $m.current_input) { Write-Check PASS ("Monitor {0}: on input 0x{1:X2}" -f $m.id, [int]$m.current_input) }
            else { Write-Check WARN ("Monitor {0}: input not readable" -f $m.id) 'DDC/CI may be off, or the monitor is busy.' }
        }
        foreach ($mc in @($report.machines)) {
            if ($mc.reachable -eq $true) { Write-Check PASS ("{0} ({1}:{2}) answers" -f $mc.name, $mc.address, $mc.port) }
            elseif ($mc.reachable -eq $false) { Write-Check FAIL ("{0} ({1}:{2}) does not answer: {3}" -f $mc.name, $mc.address, $mc.port, $mc.error) 'Is it on, with DeskBridge running and allowed through its firewall?' }
        }
        if ($null -ne $report.port_free) {
            if ($report.port_free) { Write-Check WARN 'Nothing is listening on the link port' 'Start DeskBridge and its link (Settings > Start).' }
            else { Write-Check PASS 'The link port is open (DeskBridge is listening)' }
        }
        foreach ($f in @($report.findings)) {
            switch ($f.level) {
                'Problem' { Write-Check FAIL $f.text }
                'Warning' { Write-Check WARN $f.text }
            }
        }
    }
}

# 3. Network
$profiles = Get-NetConnectionProfile -ErrorAction SilentlyContinue
foreach ($p in $profiles) {
    if ($p.NetworkCategory -eq 'Public') { Write-Check WARN ("Network '{0}' is Public" -f $p.Name) 'Settings > Network > Properties > Private, so the firewall rule applies.' }
    else { Write-Check PASS ("Network '{0}' is {1}" -f $p.Name, $p.NetworkCategory) }
}
$port = 45454; if ($cfg -and $cfg.port) { $port = [int]$cfg.port }
$listen = Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue
if ($cfg -and $cfg.role -ne 'Host') {
    if ($listen) { Write-Check PASS "Listening on TCP $port" } else { Write-Check WARN "Not listening on TCP $port" 'Start the link in Settings.' }
}
$udp = Get-NetUDPEndpoint -LocalPort 45455 -ErrorAction SilentlyContinue
if ($udp) { Write-Check PASS 'Discovery (UDP 45455) is running' } else { Write-Check WARN 'Discovery (UDP 45455) not running' 'Machines tab: Show this PC to other DeskBridge machines.' }

# 4. Firewall
$rules = Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue | Where-Object { $_.Program -like '*deskbridge.exe' }
if ($rules) {
    $blocked = $rules | Get-NetFirewallRule | Where-Object { $_.Enabled -eq 'True' -and $_.Action -eq 'Block' -and $_.Direction -eq 'Inbound' }
    if ($blocked) { Write-Check FAIL 'A firewall rule BLOCKS DeskBridge' 'Windows Security > Firewall > Allow an app: tick DeskBridge (Private), or Settings > Health check > Allow through the firewall.' }
    else { Write-Check PASS 'Firewall has an allow rule for DeskBridge' }
} else {
    Write-Check WARN 'No firewall rule for DeskBridge yet' 'Allow it when Windows asks, or Settings > Health check > Allow through the firewall.'
}

# 5. Optional: reach a peer by name or address
if ($Peer) {
    $t = Test-NetConnection -ComputerName $Peer -Port $port -WarningAction SilentlyContinue
    if ($t.TcpTestSucceeded) { Write-Check PASS "$Peer answers on TCP $port" }
    else { Write-Check FAIL "$Peer does not answer on TCP $port" 'DeskBridge running there? Firewall? Same network?' }
}

Write-Host ''
$fails = @($Script:Results | Where-Object Status -eq 'FAIL').Count
$warns = @($Script:Results | Where-Object Status -eq 'WARN').Count
$color = 'Green'; if ($warns) { $color = 'Yellow' }; if ($fails) { $color = 'Red' }
Write-Host ("Done: {0} problem(s), {1} warning(s)." -f $fails, $warns) -ForegroundColor $color
$file = Join-Path (Get-Location) ("DeskBridge-preflight-{0}-{1:yyyyMMdd-HHmm}.csv" -f $env:COMPUTERNAME, (Get-Date))
$Script:Results | Export-Csv -NoTypeInformation -Encoding UTF8 $file
Write-Host "Saved: $file"
if ($fails) { exit 1 }
