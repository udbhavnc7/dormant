$ErrorActionPreference = 'Stop'
try {
    $sourceBinary = Join-Path $PSScriptRoot 'dormant.exe'
    if (-not (Test-Path -LiteralPath $sourceBinary -PathType Leaf)) {
        throw 'Extract the whole release ZIP before installing.'
    }
    $installDir = Join-Path $env:LOCALAPPDATA 'Programs\DORMANT'
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    $installedBinary = Join-Path $installDir 'dormant.exe'
    if ([IO.Path]::GetFullPath($sourceBinary) -ne [IO.Path]::GetFullPath($installedBinary)) {
        Copy-Item -LiteralPath $sourceBinary -Destination $installedBinary -Force
    }
    foreach ($filename in @('README.md', 'LICENSE', 'NOTICE', 'START-DORMANT.cmd')) {
        $sourceFile = Join-Path $PSScriptRoot $filename
        if ((Test-Path -LiteralPath $sourceFile) -and ($PSScriptRoot -ne $installDir)) {
            Copy-Item -LiteralPath $sourceFile -Destination $installDir -Force
        }
    }
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $pathParts = @($userPath -split ';' | Where-Object { $_.Trim() })
    if (-not ($pathParts | Where-Object { $_.TrimEnd('\') -ieq $installDir.TrimEnd('\') })) {
        [Environment]::SetEnvironmentVariable('Path', (($pathParts + $installDir) -join ';'), 'User')
    }
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'DORMANT.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $installedBinary
    $shortcut.WorkingDirectory = $installDir
    $shortcut.Description = 'DORMANT - manage npm project dependencies'
    $shortcut.Save()
    Write-Host "Installed DORMANT in $installDir"
    Write-Host 'Open DORMANT from the Start menu, or open a new terminal and run dormant.'
    Write-Host 'No administrator access is needed. To remove: delete this program folder and Start shortcut, then remove its user PATH entry. Project data is kept separately.'
} catch {
    Write-Error $_
    exit 1
}
