# Collects built installers into .\release and writes SHA256SUMS.txt
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root "release"
New-Item -ItemType Directory -Force $release | Out-Null

$msi = Join-Path $root "target\release\bundle\msi\*.msi"
$exe = Join-Path $root "target\release\bundle\nsis\*.exe"
$portable = Join-Path $root "target\release\advanced-file-search.exe"

if (-not (Test-Path $msi)) { throw "MSI bundle not found: $msi" }
if (-not (Test-Path $exe)) { throw "NSIS installer not found: $exe" }

Copy-Item -Path $msi -Destination $release -Force
Copy-Item -Path $exe -Destination $release -Force
if (Test-Path $portable) {
    Copy-Item -Path $portable -Destination (Join-Path $release "advanced-file-search-portable.exe") -Force
}

$lines = Get-ChildItem $release -File | Where-Object { $_.Extension -in ".msi", ".exe" } | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -Algorithm SHA256 -Path $_.FullName).Hash.ToLower()
    "$hash  $($_.Name)"
}
$lines | Set-Content -Path (Join-Path $release "SHA256SUMS.txt") -Encoding ASCII
Get-ChildItem $release | Select-Object Name, Length
Get-Content (Join-Path $release "SHA256SUMS.txt")
