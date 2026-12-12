# Stages the Windows installer payload for the NSIS installer.
#
# Since the owner decision 2026-12-12 (docs/development/distro-installers.md
# section D) the package no longer carries the original game data or the HD
# remaster: the game is installed into a subfolder of the player's original
# M.A.X. folder and reads the original in place. The payload is the client plus
# the small project assets the client cannot run without:
#
#   <OutDir>/game.exe                 renamed release binary
#   <OutDir>/SDL3.dll
#   <OutDir>/PATCHES.RES              mission descriptors/tables (project asset,
#                                     sha256 verified against data-inventory.json)
#   <OutDir>/maxint.json              intro subtitles (project asset, verified)
#   <OutDir>/play.cmd                 launcher: the working folder, --patches and
#                                     --user-dir (the install folder owns the
#                                     player data)
#   <OutDir>/settings.jsonc           template (the installer keeps an existing file)
#   <OutDir>/LICENSE, THIRD_PARTY_LICENSES.txt, README.txt, CHANGELOG.md
#
# The script only reads the oracles (origins/max-original/,
# origins/max-cpp-port/assets/). Staging lives outside git by default (.tmp/).
param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path,
    [string]$OutDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path '.tmp\installer\stage\game'),
    [string]$Inventory = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'data-inventory.json'),
    [string]$ReleaseDir = '',
    [switch]$SkipHash,
    [switch]$KeepTimestamps
)

$ErrorActionPreference = 'Stop'

function Resolve-Required([string]$Path, [string]$What) {
    if (-not (Test-Path $Path)) {
        throw "$What not found: $Path"
    }
    return (Resolve-Path $Path).Path
}

$RepoRoot = Resolve-Required $RepoRoot 'repository root'
$Inventory = Resolve-Required $Inventory 'data inventory'
if (-not $ReleaseDir) { $ReleaseDir = Join-Path $RepoRoot 'game-client\target\release' }
$ReleaseDir = Resolve-Required $ReleaseDir 'release binary directory'

$gameBinary = Resolve-Required (Join-Path $ReleaseDir 'maxgame.exe') 'release binary (maxgame.exe)'
$sdlDll = Resolve-Required (Join-Path $ReleaseDir 'SDL3.dll') 'SDL3 runtime (SDL3.dll)'

$inventoryJson = Get-Content $Inventory -Raw | ConvertFrom-Json
$inventoryFiles = @{}
foreach ($entry in @($inventoryJson.files)) {
    $inventoryFiles[[string]$entry.path] = $entry
}

# Source roots of the shipped project assets, in priority order. PATCHES.RES
# and maxint.json are the C++ port's shared assets; the original game data
# directory is the last resort (a full data set may carry an older copy).
$sourceRoots = @(
    (Join-Path $RepoRoot 'origins\max-cpp-port\assets'),
    (Join-Path $RepoRoot 'assets'),
    (Join-Path $RepoRoot 'origins/max-original'),
    (Join-Path $RepoRoot 'bin\linux-server-template')
) | Where-Object { Test-Path $_ }

function Find-Source([string]$Relative) {
    foreach ($root in $sourceRoots) {
        $candidate = Join-Path $root $Relative
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw "source file not found for '$Relative' (tried: $($sourceRoots -join ', '))"
}

# Copies one payload file and verifies it against the data inventory entry of
# the same relative path (size + sha256), so a package can never carry a
# drifted project asset.
function Copy-Verified([string]$Relative, [string]$Destination) {
    $source = Find-Source $Relative
    $entry = $inventoryFiles[$Relative]
    if (-not $entry) {
        throw "data inventory has no entry for '$Relative'"
    }
    $item = Get-Item -LiteralPath $source
    if ([long]$item.Length -ne [long]$entry.size) {
        throw "size mismatch for '$Relative': $($item.Length) != $($entry.size)"
    }
    if (-not $SkipHash) {
        $hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($hash -ne [string]$entry.sha256) {
            throw "sha256 mismatch for '$Relative': $hash != $($entry.sha256)"
        }
    }
    Copy-Item -LiteralPath $source -Destination $Destination -Force
    return [pscustomobject]@{ path = $Relative; size = [long]$entry.size; sha256 = [string]$entry.sha256; source = $source }
}

if (Test-Path $OutDir) {
    Remove-Item $OutDir -Recurse -Force
}
New-Item -ItemType Directory -Force $OutDir | Out-Null

# Binaries: the package ships game.exe, not maxgame.exe.
$gameDestination = Join-Path $OutDir 'game.exe'
Copy-Item -LiteralPath $gameBinary -Destination $gameDestination -Force
Copy-Item -LiteralPath $sdlDll -Destination (Join-Path $OutDir 'SDL3.dll') -Force

$assets = @(
    (Copy-Verified 'PATCHES.RES' (Join-Path $OutDir 'PATCHES.RES')),
    (Copy-Verified 'maxint.json' (Join-Path $OutDir 'maxint.json'))
)

# Documentation and license notices.
Copy-Item -LiteralPath (Resolve-Required (Join-Path $RepoRoot 'LICENSE') 'LICENSE') -Destination (Join-Path $OutDir 'LICENSE') -Force
Copy-Item -LiteralPath (Resolve-Required (Join-Path $RepoRoot 'CHANGELOG.md') 'CHANGELOG.md') -Destination (Join-Path $OutDir 'CHANGELOG.md') -Force
Copy-Item -LiteralPath (Resolve-Required (Join-Path $RepoRoot 'README.md') 'README.md') -Destination (Join-Path $OutDir 'README.txt') -Force

$sdlLicense = Resolve-Required (Join-Path $RepoRoot 'vendor\SDL\LICENSE.txt') 'SDL3 license'
$enetLicense = Resolve-Required (Join-Path $RepoRoot 'game-client\crates\max_net\vendor\enet\LICENSE') 'ENet license'
$thirdParty = @"
M.A.X.: Beyond Rust Horizon 0.1.28a - third-party licenses
===============================================================================

This package contains the following third-party software. The full license
texts are reproduced below or in the distribution's source archive.

1. SDL3 (Simple DirectMedia Layer 3) - zlib license
   Copyright (C) 1997-2025 Sam Lantinga and SDL contributors.
   Project: https://www.libsdl.org/

2. ENet 1.3.18 - MIT license
   Copyright (C) 2002-2024 Lee Salzman and ENet contributors.
   Project: https://github.com/lsalzman/enet

3. Rust crates used by the client (MIT and/or Apache-2.0), including
   anyhow, serde, serde_json, tokio, tracing, prost, pentagram, egui (if
   enabled by the build), rodio/cpal (sound) and windows-sys. The complete
   license texts are part of the distribution's source archive and the
   crates' published packages.

4. Game data
   M.A.X.: Mechanized Assault & Exploration is a trademark of Interplay
   Entertainment Corp. The original game assets (c) Interplay 1996. This
   project is a free, non-commercial fan remake, is not affiliated with or
   endorsed by the rights holder.

   THIS PACKAGE DOES NOT CONTAIN THE ORIGINAL GAME DATA. The client reads
   MAX.RES, COLOR.PAL, the maps, the media and the missions from the player's
   own M.A.X. installation in the parent folder. Only the project's own assets
   (PATCHES.RES, maxint.json) and the client binaries are distributed here.

--------------------------------------------------------------------------------
SDL3 LICENSE
--------------------------------------------------------------------------------
$((Get-Content $sdlLicense -Raw).Trim())

--------------------------------------------------------------------------------
ENet LICENSE
--------------------------------------------------------------------------------
$((Get-Content $enetLicense -Raw).Trim())
"@
Set-Content -LiteralPath (Join-Path $OutDir 'THIRD_PARTY_LICENSES.txt') -Value $thirdParty -Encoding UTF8

# Launcher. The client resolves its catalog from the working folder, so the
# launcher enters the install folder before starting the game; PATCHES.RES is
# named explicitly, which keeps the launch free of the fallback warning, and
# --user-dir keeps the player data (saves, missions, preferences.ini) in the
# install folder instead of the original game folder.
$launcher = @'
@echo off
rem M.A.X.: Beyond Rust Horizon - portable launcher.
rem The working folder must be this folder: the client finds the original game
rem data (MAX.RES, COLOR.PAL, maps, media, missions) in the parent folder and
rem writes saves/missions/preferences.ini into this install folder (--user-dir).
cd /d "%~dp0"
start "" "%~dp0game.exe" --patches "%~dp0PATCHES.RES" --user-dir "%~dp0."
'@ -replace "`r?`n", "`r`n"
Set-Content -LiteralPath (Join-Path $OutDir 'play.cmd') -Value $launcher -Encoding ASCII

$settingsTemplate = Join-Path $RepoRoot 'settings.jsonc'
if (Test-Path $settingsTemplate) {
    Copy-Item -LiteralPath $settingsTemplate -Destination (Join-Path $OutDir 'settings.jsonc') -Force
}
else {
    throw "settings template not found: $settingsTemplate"
}

# The payload must never contain the original data or the HD remaster again.
foreach ($forbidden in @('data', 'remaster')) {
    if (Test-Path (Join-Path $OutDir $forbidden)) {
        throw "the staged payload must not contain '$forbidden' (distro-installers.md section D)"
    }
}

if (-not $KeepTimestamps) {
    Get-ChildItem $OutDir -Recurse -File | ForEach-Object {
        [System.IO.File]::SetLastWriteTimeUtc($_.FullName, [datetime]'2026-11-28T00:00:00Z')
    }
}

$payload = @(Get-ChildItem $OutDir -File | Sort-Object Name | ForEach-Object {
    [pscustomobject]@{
        path = $_.Name
        bytes = $_.Length
        sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
})
$payloadBytes = [long](($payload | Measure-Object -Property bytes -Sum).Sum)

$stagingReport = [pscustomobject]@{
    schema = 2
    version = '0.1.28a'
    generated_at_utc = (Get-Date).ToUniversalTime().ToString('o')
    package = 'windows-nsis-setup'
    contains_original_data = $false
    contains_remaster = $false
    inventory = [pscustomobject]@{
        files = [int]$inventoryJson.totals.files
        bytes = [long]$inventoryJson.totals.bytes
        assets_verified = @($assets.path)
        hash_verified = (-not $SkipHash)
    }
    payload_files = $payload.Count
    payload_bytes = $payloadBytes
    files = $payload
    game_exe = [pscustomobject]@{
        path = 'game.exe'
        bytes = (Get-Item $gameDestination).Length
        sha256 = (Get-FileHash -LiteralPath $gameDestination -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    sdl3_dll_bytes = (Get-Item (Join-Path $OutDir 'SDL3.dll')).Length
    source_binary = $gameBinary
    git_head = (& git -C $RepoRoot rev-parse HEAD 2>$null)
}
$reportPath = Join-Path (Split-Path -Parent $OutDir) 'staging-report.json'
$stagingReport | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $reportPath -Encoding UTF8

"staging: $OutDir"
"payload: $($payload.Count) files, $('{0:N1}' -f ($payloadBytes / 1MB)) MiB (no original data, no remaster)"
"assets: $((@($assets | ForEach-Object { $_.path })) -join ', ') verified against data-inventory.json (hash_verified=$(-not $SkipHash))"
"game.exe: $([math]::Round($stagingReport.game_exe.bytes / 1MB, 2)) MiB sha256=$($stagingReport.game_exe.sha256.Substring(0, 16))..."
"report: $reportPath"
