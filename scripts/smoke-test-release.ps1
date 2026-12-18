# Smoke test: start the release executable, make sure it stays alive for several seconds, then stop it.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target\release\advanced-file-search.exe"
if (-not (Test-Path $exe)) {
    throw "Release executable not found: $exe. Run 'npm run build:installers' first."
}
$p = Start-Process -FilePath $exe -PassThru
Start-Sleep -Seconds 6
$p.Refresh()
if ($p.HasExited) {
    throw "Release executable exited unexpectedly with code $($p.ExitCode)"
}
Stop-Process -Id $p.Id -Force
Write-Output "OK: release executable started and stayed alive for 6s (PID $($p.Id))."
