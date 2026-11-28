# Removes accumulated build artifacts (target/, temp dirs, dist outputs).
#
# Usage:
#   .\clean-artifacts.ps1              # cargo clean + temp dirs, keeps dist/
#   .\clean-artifacts.ps1 -IncludeDist # also removes max-brh-installer/dist/
#   .\clean-artifacts.ps1 -WhatIf      # report sizes only, delete nothing
#
# Run from the repository root (D:\dev\max-port-debug). The game must be
# stopped before cleaning the main workspace target (the running exe locks it).

param(
    [switch]$IncludeDist,
    [switch]$WhatIf
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $root
Set-Location $root

$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }

$workspaces = @(
    'max-brh\Cargo.toml',
    'max-brh-server\Cargo.toml',
    'max-brh-qa-tools\max-resources-exporter\Cargo.toml',
    'max-brh-qa-tools\max-resources-viewer\Cargo.toml',
    'max-brh-qa-tools\r0-measure\Cargo.toml',
    'max-brh-qa-tools\remaster-encode\Cargo.toml'
)

$tempDirs = @('.tmp', 'max-brh\qa-out')
if ($IncludeDist) { $tempDirs += 'max-brh-installer\dist' }

function Get-SizeMiB([string]$path) {
    if (-not (Test-Path $path)) { return 0 }
    return [math]::Round(
        (Get-ChildItem $path -Recurse -File -ErrorAction SilentlyContinue |
            Measure-Object Length -Sum).Sum / 1MB, 1)
}

if ($WhatIf) {
    foreach ($ws in $workspaces) {
        $target = Join-Path (Split-Path -Parent $ws) 'target'
        $size = Get-SizeMiB $target
        if ($size -gt 0) { Write-Host ("{0,10:N1} MiB  {1}" -f $size, $target) }
    }
    foreach ($dir in $tempDirs) {
        $size = Get-SizeMiB $dir
        if ($size -gt 0) { Write-Host ("{0,10:N1} MiB  {1}" -f $size, $dir) }
    }
    Write-Host 'WhatIf: nothing was deleted.'
    return
}

foreach ($ws in $workspaces) {
    if (Test-Path $ws) {
        & $cargo clean --manifest-path $ws | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Warning "cargo clean failed for $ws" }
    }
}

foreach ($dir in $tempDirs) {
    if (Test-Path $dir) {
        Remove-Item $dir -Recurse -Force
        Write-Host "removed $dir"
    }
}

# build/ keeps its tracked scripts (release-ui.bat); only its artifacts go.
if (Test-Path 'build') {
    Get-ChildItem 'build' -File | Where-Object { $_.Extension -ne '.bat' } |
        Remove-Item -Force -ErrorAction SilentlyContinue
    Get-ChildItem 'build' -Directory | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host 'removed build artifacts (scripts kept)'
}

Write-Host 'Done. Rebuild with build\release-ui.bat (Windows) or the Linux recipes.'
