# Builds MAXGAME-0.1.28a-setup.exe: staging -> makensis.
#
# The package carries the client and the project assets only - no original game
# data and no HD remaster (owner decision 2026-12-12,
# docs/development/distro-installers.md section D). The wizard is the stock
# MUI2 interface; its only resource is the project icon, used for the setup.exe
# and the uninstaller executable icon.
#
# Staging lives under .tmp/ (outside git). The installer artifact is written to
# installer/dist/.
param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path,
    [string]$StageDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path '.tmp\installer\stage\game'),
    [string]$OutputDir = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'dist'),
    [string]$Makensis = '',
    [switch]$SkipStage,
    [switch]$SkipHash
)

$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path $RepoRoot).Path
$Version = '0.1.28a'
$SetupName = "MAXGAME-$Version-setup.exe"
$Nsi = Join-Path $RepoRoot 'installer\installer.nsi'

if (-not $Makensis) {
    $candidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
        (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    ) | Where-Object { $_ -and (Test-Path $_) }
    if (-not $candidates) {
        throw 'makensis.exe not found; pass -Makensis <path>'
    }
    $Makensis = @($candidates)[0]
}

if (-not (Test-Path $Nsi)) { throw "NSIS script not found: $Nsi" }
$icon = Join-Path $RepoRoot 'installer\game-icon.ico'
if (-not (Test-Path -LiteralPath $icon)) { throw "installer icon not found: $icon" }

if (-not $SkipStage) {
    & (Join-Path $PSScriptRoot 'stage.ps1') -RepoRoot $RepoRoot -OutDir $StageDir -SkipHash:$SkipHash
}

# Staged payload the NSIS script embeds. The original game data and the
# remaster are deliberately absent.
$payload = @(
    'game.exe',
    'SDL3.dll',
    'PATCHES.RES',
    'maxint.json',
    'play.cmd',
    'settings.jsonc',
    'README.txt',
    'CHANGELOG.md',
    'LICENSE',
    'THIRD_PARTY_LICENSES.txt'
)
foreach ($name in $payload) {
    $path = Join-Path $StageDir $name
    if (-not (Test-Path -LiteralPath $path)) {
        throw "missing staged payload file: $path"
    }
}
foreach ($forbidden in @('data', 'remaster')) {
    if (Test-Path (Join-Path $StageDir $forbidden)) {
        throw "staged payload contains '$forbidden'; the Windows package must not ship the original data or the remaster"
    }
}

New-Item -ItemType Directory -Force $OutputDir | Out-Null
$output = Join-Path $OutputDir $SetupName
if (Test-Path $output) { Remove-Item $output -Force }

$arguments = @(
    '/V3',
    '/INPUTCHARSET',
    'UTF8',
    "/DSTAGE=$StageDir",
    "/DOUTFILE=$output",
    $Nsi
)

$timer = [System.Diagnostics.Stopwatch]::StartNew()
& $Makensis @arguments
$exit = $LASTEXITCODE
$timer.Stop()

if ($exit -ne 0 -or -not (Test-Path $output)) {
    throw "makensis failed (exit $exit)"
}

$file = Get-Item $output
$hash = (Get-FileHash $output -Algorithm SHA256).Hash.ToLowerInvariant()
$sizeMb = [math]::Round($file.Length / 1MB, 2)
$elapsed = [math]::Round($timer.Elapsed.TotalSeconds, 1)

"installer: $($file.FullName)"
"size: $sizeMb MiB"
"sha256: $hash"
"build time: $elapsed s"

$stagingReport = Join-Path (Split-Path -Parent $StageDir) 'staging-report.json'
if (-not (Test-Path $stagingReport)) {
    $stagingReport = $null
}
$buildInfo = [pscustomobject]@{
    version = $Version
    installer = $file.Name
    bytes = $file.Length
    sha256 = $hash
    built_at_utc = (Get-Date).ToUniversalTime().ToString('o')
    build_seconds = $elapsed
    stage = $StageDir
    payload = $payload
    contains_original_data = $false
    contains_remaster = $false
    staging_report = $stagingReport
}
$buildInfoText = $buildInfo | ConvertTo-Json -Depth 4
# UTF-8 without BOM: the release gate parses build-info.json with jq.
[System.IO.File]::WriteAllText((Join-Path $OutputDir 'build-info.json'), $buildInfoText, (New-Object System.Text.UTF8Encoding($false)))
