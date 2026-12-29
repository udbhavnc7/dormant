$ErrorActionPreference = 'Stop'
$archive = Get-ChildItem -LiteralPath 'dist' -Filter '*-windows-x86_64.zip' | Select-Object -First 1
if (-not $archive) { throw 'Windows archive missing' }
$testRoot = Join-Path $env:RUNNER_TEMP 'dormant-install-smoke'
Expand-Archive -LiteralPath $archive.FullName -DestinationPath $testRoot -Force
$package = Get-ChildItem -LiteralPath $testRoot -Directory | Select-Object -First 1
foreach ($filename in @('dormant.exe', 'START-DORMANT.cmd', 'INSTALL-DORMANT.cmd', 'install-windows.ps1')) {
    if (-not (Test-Path -LiteralPath (Join-Path $package.FullName $filename))) {
        throw "Missing package file: $filename"
    }
}
& (Join-Path $package.FullName 'install-windows.ps1')
if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw 'Installer failed' }
$installDir = Join-Path $env:LOCALAPPDATA 'Programs\DORMANT'
$binary = Join-Path $installDir 'dormant.exe'
$expectedVersion = 'dormant ' + [regex]::Match((Get-Content -LiteralPath 'Cargo.toml' -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
$version = & $binary --version
if ($LASTEXITCODE -ne 0 -or $version -ne $expectedVersion) { throw "Unexpected installed version: $version" }
if (-not (([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') -contains $installDir)) { throw 'User PATH entry missing' }
if (-not (Test-Path -LiteralPath (Join-Path ([Environment]::GetFolderPath('Programs')) 'DORMANT.lnk'))) { throw 'Start menu shortcut missing' }
# A second install must not duplicate PATH entries or fail on an existing shortcut.
& (Join-Path $package.FullName 'install-windows.ps1')
if (@(([Environment]::GetEnvironmentVariable('Path', 'User') -split ';') | Where-Object { $_ -eq $installDir }).Count -ne 1) { throw 'Duplicate PATH entry' }
Write-Host 'Windows archive, installed binary, Start shortcut and repeated install verified.'
