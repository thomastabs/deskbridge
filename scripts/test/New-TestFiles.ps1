<#
.SYNOPSIS
  Creates the files used by the FI (files) tests, plus hashes.json to check them on arrival.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\test\New-TestFiles.ps1
#>
param([string]$Path = (Join-Path ([Environment]::GetFolderPath('Desktop')) 'DeskBridge test files'))
. "$PSScriptRoot\Common.ps1"

New-Item -ItemType Directory -Force -Path $Path | Out-Null
$nested = Join-Path $Path 'nested\inner\deeper'
New-Item -ItemType Directory -Force -Path $nested | Out-Null

Set-Content -Path (Join-Path $Path 'small.txt') -Value "DeskBridge test $(Get-Date -Format o)" -Encoding UTF8
Set-Content -Path (Join-Path $Path 'nested\a.txt') -Value 'nested file a' -Encoding UTF8
Set-Content -Path (Join-Path $nested 'b.txt') -Value 'nested file b' -Encoding UTF8
# Built from character codes: Windows PowerShell 5.1 reads scripts as ANSI.
$unicode = "{0}n{1}c{2}d{3} name.txt" -f [char]0x00FC, [char]0x00EF, [char]0x00F6, [char]0x00E9
Set-Content -Path (Join-Path $Path $unicode) -Value 'unicode name' -Encoding UTF8

# A small PNG (1x1), for the drop test.
$png = [Convert]::FromBase64String('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==')
[IO.File]::WriteAllBytes((Join-Path $Path 'photo.png'), $png)

# 200 MB of random data, written in 4 MB blocks.
$big = Join-Path $Path 'big-200MB.bin'
if (-not (Test-Path $big)) {
    Write-Host 'Writing big-200MB.bin...' -ForegroundColor Gray
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    $buf = New-Object byte[] (4MB)
    $fs = [IO.File]::Create($big)
    try { for ($i = 0; $i -lt 50; $i++) { $rng.GetBytes($buf); $fs.Write($buf, 0, $buf.Length) } } finally { $fs.Close() }
}

# Hashes, relative to the folder, so the receiver can check every file.
$hashes = @{}
Get-ChildItem -Path $Path -Recurse -File | Where-Object Name -ne 'hashes.json' | ForEach-Object {
    $rel = $_.FullName.Substring($Path.Length).TrimStart('\')
    $hashes[$rel] = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash
}
$hashes | ConvertTo-Json | Set-Content -Path (Join-Path $Path 'hashes.json') -Encoding UTF8
Write-Host "Test files ready in: $Path" -ForegroundColor Green
Get-ChildItem -Path $Path -Recurse -File | Select-Object @{n = 'File'; e = { $_.FullName.Substring($Path.Length + 1) } }, @{n = 'Size'; e = { '{0:N0}' -f $_.Length } } | Format-Table -AutoSize
