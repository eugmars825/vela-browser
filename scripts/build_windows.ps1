# Build portable Windows 10/11 release bundle for Vela Browser
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

Write-Host "Running Rust test suite..."
cargo test --workspace --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Building release binary (opt-level=z, thin LTO, stripped)..."
cargo build --release -p vela-app
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$Dist = Join-Path $Root "dist\VelaBrowser"
New-Item -ItemType Directory -Force -Path $Dist | Out-Null
Copy-Item -Force (Join-Path $Root "target\release\vela-browser.exe") (Join-Path $Dist "vela-browser.exe")

@"
@echo off
start "" "%~dp0vela-browser.exe" %*
"@ | Set-Content -Encoding ASCII (Join-Path $Dist "Launch_Vela.cmd")

@"
Vela Browser (Portable Windows 10/11)
Run Launch_Vela.cmd (or vela-browser.exe) to start.
Requires Microsoft Edge WebView2 Runtime (preinstalled on Win 11).
Vela sets up Gecko automatically in the background (0 MB when idle; uses the Mozilla Firefox browser).
"@ | Set-Content -Encoding UTF8 (Join-Path $Dist "README.txt")

Write-Host "Packaged Windows bundle at: $Dist"
Get-Item (Join-Path $Dist "vela-browser.exe") | Select-Object Name, Length
