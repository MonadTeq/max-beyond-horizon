# Gate G3 tests for the Windows NSIS installer.
#
# Covers the owner decision 2026-12-12 (docs/development/distro-installers.md
# section D): the package carries the client and its project assets only - no
# original game data and no HD remaster - and the game is installed into a
# subfolder of the original M.A.X. folder, reading the original in place.
#
# The release gate runs WITHOUT the licensed original game data:
#   * the installer is installed into a synthetic folder that holds only a
#     placeholder MAX.RES, because the installer requires MAX.RES in the parent
#     of the install folder;
#   * the original-files manifest and checker tests use an empty or partial
#     catalog: missing files are a warning, never a blocking condition;
#   * the checks that need the real data set (a full match and running the game
#     on the original data) are not part of this gate.
#
# Checks: the manifest covers every original file of the inventory and marks
# every group required, the original-files checker (missing/invalid files,
# compact warning) and the setup's /CHECKORIGINAL mode, a silent install that
# still succeeds with missing original files (the warning is not blocking), the
# setup size (no data/remaster in the package), the setup and uninstaller icons,
# a silent install into <original>\<subfolder>, the installed payload and its
# hashes, the absence of data/ and remaster/ in the install folder, the
# companion maxint.json next to the placeholder original, the optional desktop
# shortcut, an upgrade that keeps settings and player data, an uninstall that
# removes only the client and keeps the player data, a silent install refused
# when the parent folder has no MAX.RES, no ARP entries and untouched oracles.
#
# The working root is outside the repository on purpose: the client searches
# the executable's ancestors for a data marker, and a repository checkout above
# the work root would shadow the fake original. The work root is kept after the
# run (the log, g3-result.json, the installed copies) for inspection.
param(
    [string]$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path,
    [string]$Setup = (Join-Path (Resolve-Path (Join-Path $PSScriptRoot '..')).Path 'dist\MAXGAME-0.1.28a-setup.exe'),
    [string]$WorkRoot = (Join-Path $env:TEMP 'maxgame-g3')
)

$ErrorActionPreference = 'Stop'

$RepoRoot = (Resolve-Path $RepoRoot).Path
$Setup = (Resolve-Path $Setup).Path
if (Test-Path $WorkRoot) { Remove-Item $WorkRoot -Recurse -Force }
New-Item -ItemType Directory -Force $WorkRoot | Out-Null
$logPath = Join-Path $WorkRoot 'g3-report.txt'
$script:Failures = New-Object System.Collections.Generic.List[string]
$script:Checks = New-Object System.Collections.Generic.List[string]

function Log([string]$Message) {
    $line = "[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $Message
    $line | Tee-Object -FilePath $logPath -Append | Out-Null
    Write-Host $line
}

function Check([string]$Name, [scriptblock]$Test) {
    try {
        $ok = & $Test
        if ($ok) {
            $script:Checks.Add($Name)
            Log "PASS  $Name"
        }
        else {
            $script:Failures.Add($Name)
            Log "FAIL  $Name"
        }
    }
    catch {
        $script:Failures.Add($Name)
        Log "FAIL  $Name ($($_.Exception.Message))"
    }
}

function Hash([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return '' }
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# The image hash of the 32x32 frame of an icon, used to compare an executable's
# icon resource with the project icon.
function Get-IconHash($Icon) {
    $bitmap = $Icon.ToBitmap()
    try {
        $stream = New-Object System.IO.MemoryStream
        try {
            $bitmap.Save($stream, [System.Drawing.Imaging.ImageFormat]::Png)
            $stream.Position = 0
            return (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
        }
        finally { $stream.Dispose() }
    }
    finally { $bitmap.Dispose() }
}

# Compares the icon of a Windows executable with the project icon file.
function Test-IconMatch([string]$Executable, [string]$IconPath) {
    Add-Type -AssemblyName System.Drawing
    $actual = [System.Drawing.Icon]::ExtractAssociatedIcon((Resolve-Path -LiteralPath $Executable).Path)
    $expected = [System.Drawing.Icon]::new($IconPath, 32, 32)
    try {
        return (Get-IconHash $actual) -eq (Get-IconHash $expected)
    }
    finally {
        $actual.Dispose()
        $expected.Dispose()
    }
}

# Runs a native command (the setup or the uninstaller) with a working
# directory and an output capture; returns the exit code and both streams.
function Invoke-Native([string]$File, [string[]]$Arguments, [string]$WorkingDirectory, [int]$TimeoutSeconds = 300) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $File
    # NSIS takes everything after an unquoted /D= as the install folder, so the
    # /D switch must stay unquoted and keep its place at the end of the list.
    $psi.Arguments = ($Arguments | ForEach-Object {
            if ($_ -like '/D=*') { $_ }
            elseif ($_ -match '\s') { '"' + $_ + '"' }
            else { $_ }
        }) -join ' '
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true

    $process = [System.Diagnostics.Process]::Start($psi)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()

    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        $process.Kill()
        throw "timeout: $File $($psi.Arguments)"
    }

    return [pscustomobject]@{
        exit = $process.ExitCode
        stdout = $stdout.Result
        stderr = $stderr.Result
    }
}

# Runs the original-files checker the installer embeds, with the repository
# manifest. Returns the same shape as Invoke-Native.
function Invoke-OriginalCheck([string]$Directory, [switch]$Compact) {
    $arguments = @(
        '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
        '-File', (Join-Path $RepoRoot 'installer\scripts\check-original-files.ps1'),
        '-OriginalDir', $Directory,
        '-Manifest', (Join-Path $RepoRoot 'installer\original-files-manifest.json')
    )
    if ($Compact) { $arguments += '-Compact' }
    return Invoke-Native 'powershell.exe' $arguments $RepoRoot 120
}

function WaitUntil([scriptblock]$Condition, [int]$TimeoutSeconds = 60) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}

function Start-Uninstaller([string]$InstallDir) {
    $uninstaller = Join-Path $InstallDir 'uninstall.exe'
    if (Test-Path $uninstaller) {
        Start-Process -FilePath $uninstaller -ArgumentList @('/S') -WorkingDirectory $InstallDir | Out-Null
    }
}

function Get-ArpMatches {
    $roots = @(
        'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
        'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
    )
    $found = @()
    foreach ($root in $roots) {
        if (-not (Test-Path $root)) { continue }
        foreach ($key in (Get-ChildItem $root -ErrorAction SilentlyContinue)) {
            $name = (Get-ItemProperty $key.PSPath -ErrorAction SilentlyContinue).DisplayName
            if ($name -and ($name -match 'Beyond Rust Horizon|MAXGAME')) {
                $found += "$($key.PSPath) = $name"
            }
        }
    }
    return $found
}

$inventory = Get-Content (Join-Path $RepoRoot 'installer\data-inventory.json') -Raw | ConvertFrom-Json
function InventoryEntry([string]$Path) {
    return $inventory.files | Where-Object { $_.path -eq $Path } | Select-Object -First 1
}
$patchesEntry = InventoryEntry 'PATCHES.RES'
$maxintEntry = InventoryEntry 'maxint.json'

$oracleBefore = (& git -C $RepoRoot status --porcelain -- origins/max-original origins/max-cpp-port origins/max-original-dasm) -join "`n"

# A synthetic stand-in for the player's original installation. The release gate
# has no licensed original data: the installer requires only MAX.RES in the
# parent of the install folder, so a placeholder file is enough. Everything
# else is missing, which is exactly the warning case the gate checks.
$original = Join-Path $WorkRoot 'original'
New-Item -ItemType Directory -Force $original | Out-Null
Set-Content -Path (Join-Path $original 'MAX.RES') -Value 'placeholder (gate G3; no licensed data)' -Encoding ascii
$maxResHash = Hash (Join-Path $original 'MAX.RES')
Log "synthetic original: $original (placeholder MAX.RES only; no licensed data)"

$install1 = Join-Path $original 'BRH'
$install2 = Join-Path $original 'Gate Shortcut'
$badTarget = Join-Path $WorkRoot 'not-the-original\BRH'

# --- 0. The original-files manifest and checker ---------------------------------

$manifestPath = Join-Path $RepoRoot 'installer\original-files-manifest.json'
$manifestData = Get-Content $manifestPath -Raw | ConvertFrom-Json
$manifestFiles = New-Object System.Collections.Generic.List[string]
foreach ($group in @($manifestData.groups)) {
    foreach ($file in @($group.files)) {
        if ($file -is [string]) { $manifestFiles.Add($file) }
        else { $manifestFiles.Add([string]$file.name) }
    }
}
$manifestNames = @($manifestFiles | Sort-Object)
$inventoryOriginal = @($inventory.files |
    Where-Object { ($_.path -ne 'PATCHES.RES') -and ($_.path -ne 'maxint.json') } |
    ForEach-Object { $_.path } |
    Sort-Object)
$manifestCore = @($manifestData.groups | Where-Object { $_.id -eq 'core' })[0]
$inventoryMaxRes = InventoryEntry 'MAX.RES'
$inventoryColorPal = InventoryEntry 'COLOR.PAL'

Check 'the manifest lists every original inventory file except PATCHES.RES and maxint.json' {
    ($manifestNames.Count -eq 507) -and
    ($inventoryOriginal.Count -eq 507) -and
    (@(Compare-Object $inventoryOriginal $manifestNames).Count -eq 0)
}
Check 'the manifest marks every group required (no recommended category)' {
    $groups = @($manifestData.groups)
    $ids = @('core', 'worlds', 'missions', 'video', 'music', 'portraits', 'sound')
    ($groups.Count -eq $ids.Count) -and
    (@($groups | Where-Object { $_.severity -ne 'required' }).Count -eq 0) -and
    (@($groups | Where-Object { $ids -notcontains $_.id }).Count -eq 0) -and
    (-not ((Get-Content $manifestPath -Raw) -match 'recommended'))
}
Check 'the manifest marks MAX.RES and COLOR.PAL required with the inventory size and sha256' {
    ($manifestCore.severity -eq 'required') -and
    (@($manifestCore.files | Where-Object {
                ($_.name -eq 'MAX.RES') -and ($_.size -eq $inventoryMaxRes.size) -and
                ($_.sha256 -eq $inventoryMaxRes.sha256)
            }).Count -eq 1) -and
    (@($manifestCore.files | Where-Object {
                ($_.name -eq 'COLOR.PAL') -and ($_.size -eq $inventoryColorPal.size) -and
                ($_.sha256 -eq $inventoryColorPal.sha256)
            }).Count -eq 1)
}

# No licensed data: an empty catalog and a partial catalog with dummy key files.
# The checker reports every file as missing or invalid (exit 1); that is a
# warning for the installer, not a refusal to install.
$checkEmpty = Join-Path $WorkRoot 'check-empty'
$checkPartial = Join-Path $WorkRoot 'check-partial'
$checkCorrupt = Join-Path $WorkRoot 'check-corrupt-palette'
foreach ($dir in @($checkEmpty, $checkPartial, $checkCorrupt)) {
    New-Item -ItemType Directory -Force $dir | Out-Null
}
Copy-Item (Join-Path $original 'MAX.RES') $checkPartial -Force
Copy-Item (Join-Path $original 'MAX.RES') $checkCorrupt -Force
Set-Content -Path (Join-Path $checkCorrupt 'COLOR.PAL') -Value 'not the palette' -Encoding ascii

$checkEmptyRun = Invoke-OriginalCheck $checkEmpty
Check 'original-files check with an empty catalog reports missing files (exit 1)' {
    ($checkEmptyRun.exit -eq 1) -and
    ($checkEmptyRun.stdout -match 'ORIGINAL FILES ARE MISSING')
}
$checkEmptyCompact = Invoke-OriginalCheck $checkEmpty -Compact
Check 'the compact warning lists missing files and counts the rest' {
    ($checkEmptyCompact.exit -eq 1) -and
    ($checkEmptyCompact.stdout -match 'Missing original files \(507\)') -and
    ($checkEmptyCompact.stdout -match 'MAX\.RES') -and
    ($checkEmptyCompact.stdout -match '\+499 more')
}

$checkPartialRun = Invoke-OriginalCheck $checkPartial -Compact
Check 'original-files check returns 1 when any group is missing' {
    ($checkPartialRun.exit -eq 1) -and
    ($checkPartialRun.stdout -match 'Missing original files \(507\)')
}

$checkCorruptRun = Invoke-OriginalCheck $checkCorrupt -Compact
Check 'original-files check rejects an invalid key file (size or sha256 mismatch)' {
    ($checkCorruptRun.exit -eq 1) -and
    ($checkCorruptRun.stdout -match 'COLOR\.PAL \(invalid\)')
}

# The compiled setup embeds the checker and the manifest. /CHECKORIGINAL runs
# the same check on the folder named with /D and installs nothing, so the gate
# can verify the packaged checker and the warning source deterministically.
$setupCheckEmpty = Invoke-Native $Setup @('/S', '/CHECKORIGINAL', "/D=$checkEmpty") $WorkRoot 180
Check 'setup /CHECKORIGINAL with an empty catalog exits with 1' {
    $setupCheckEmpty.exit -eq 1
}
$setupCheckPartial = Invoke-Native $Setup @('/S', '/CHECKORIGINAL', "/D=$checkPartial") $WorkRoot 180
Check 'setup /CHECKORIGINAL returns 1 when the original files are missing' {
    $setupCheckPartial.exit -eq 1
}
Check 'setup /CHECKORIGINAL installs nothing' {
    (-not (Test-Path (Join-Path $checkEmpty 'BRH'))) -and
    (-not (Test-Path (Join-Path $checkEmpty 'game.exe'))) -and
    (-not (Test-Path (Join-Path $checkPartial 'game.exe')))
}

# Missing files must not block the installation: a silent install into a
# folder whose parent has only the placeholder MAX.RES still succeeds.
$minimalInstall = Join-Path $checkPartial 'BRH'
$minimalInstallResult = Invoke-Native $Setup @('/S', "/D=$minimalInstall") $WorkRoot
Check 'silent install succeeds when original files are missing (warning is not blocking)' {
    $minimalInstallResult.exit -eq 0
}
Check 'the payload is installed despite the missing original files' {
    Test-Path (Join-Path $minimalInstall 'game.exe')
}
Start-Uninstaller $minimalInstall
Check 'the install with missing original files can be uninstalled' {
    WaitUntil { -not (Test-Path (Join-Path $minimalInstall 'game.exe')) } 90
}

$desktop = [Environment]::GetFolderPath('Desktop')
$shortcutLink = Join-Path $desktop 'MAX - Beyond Rust Horizon.lnk'
$startMenuFolder = Join-Path ([Environment]::GetFolderPath('Programs')) 'MAX - Beyond Rust Horizon'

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

Log "setup: $Setup"
Log "work: $WorkRoot"

# --- 1. The package itself -------------------------------------------------------

Check 'setup binary exists' { Test-Path $Setup }
Check 'setup carries the project icon' {
    Test-IconMatch $Setup (Join-Path $RepoRoot 'installer\game-icon.ico')
}
Check 'setup is small (no original data, no remaster in the package)' {
    (Get-Item $Setup).Length -lt 60MB
}

# --- 2. Silent install into a subfolder of the synthetic original ----------------

$install1Result = Invoke-Native $Setup @('/S', "/D=$install1") $WorkRoot
Check 'silent install exits with 0' { $install1Result.exit -eq 0 }
Check 'the client payload is installed' {
    @($payload | Where-Object { -not (Test-Path (Join-Path $install1 $_)) }).Count -eq 0
}
Check 'uninstall.exe is inside the install folder' { Test-Path (Join-Path $install1 'uninstall.exe') }
Check 'uninstall.exe carries the project icon' {
    Test-IconMatch (Join-Path $install1 'uninstall.exe') (Join-Path $RepoRoot 'installer\game-icon.ico')
}
Check 'no data/ folder in the install folder' { -not (Test-Path (Join-Path $install1 'data')) }
Check 'no remaster/ folder in the install folder' { -not (Test-Path (Join-Path $install1 'remaster')) }
Check 'no original data files in the install folder' {
    (-not (Test-Path (Join-Path $install1 'MAX.RES'))) -and (-not (Test-Path (Join-Path $install1 'COLOR.PAL')))
}
Check 'the installed payload is small (under 40 MB)' {
    ((Get-ChildItem $install1 -File -Recurse | Measure-Object -Property Length -Sum).Sum) -lt 40MB
}
Check 'PATCHES.RES matches the data inventory' {
    (Hash (Join-Path $install1 'PATCHES.RES')) -eq $patchesEntry.sha256
}
Check 'maxint.json matches the data inventory' {
    (Hash (Join-Path $install1 'maxint.json')) -eq $maxintEntry.sha256
}
Check 'maxint.json is placed next to the original MAXINT.MVE' {
    (Hash (Join-Path $original 'maxint.json')) -eq $maxintEntry.sha256
}
Check 'the placeholder original file is untouched by the install' {
    (Hash (Join-Path $original 'MAX.RES')) -eq $maxResHash
}
Check 'no desktop shortcut without /SHORTCUT' { -not (Test-Path $shortcutLink) }
Check 'no ARP uninstall entry is written' { (@(Get-ArpMatches)).Count -eq 0 }

# --- 3. Silent install with /SHORTCUT ---------------------------------------------

$install2Result = Invoke-Native $Setup @('/S', '/SHORTCUT', "/D=$install2") $WorkRoot
Check 'silent install with /SHORTCUT exits with 0' { $install2Result.exit -eq 0 }
Check 'desktop shortcut exists with /SHORTCUT' { Test-Path $shortcutLink }
if (Test-Path $shortcutLink) {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutLink)
    Check 'shortcut target is the installed game.exe' {
        [IO.Path]::GetFullPath($shortcut.TargetPath) -ieq [IO.Path]::GetFullPath((Join-Path $install2 'game.exe'))
    }
    Check 'shortcut working folder is the install folder' {
        [IO.Path]::GetFullPath($shortcut.WorkingDirectory) -ieq [IO.Path]::GetFullPath($install2)
    }
    Check 'shortcut passes --patches with the packaged PATCHES.RES' {
        ($shortcut.Arguments -match '--patches') -and
        ($shortcut.Arguments -match 'PATCHES\.RES') -and
        ($shortcut.Arguments -match [regex]::Escape($install2))
    }
    Check 'shortcut passes --user-dir with the install folder' {
        ($shortcut.Arguments -match '--user-dir') -and
        ($shortcut.Arguments -match [regex]::Escape($install2))
    }
}

# --- 4. Upgrade over the existing installation ------------------------------------

$settingsMarker = Join-Path $install1 'settings.jsonc'
Add-Content -Path $settingsMarker -Value '// g3 marker' -Encoding utf8
$settingsHash = Hash $settingsMarker
$savesDir = Join-Path $install1 'saves'
New-Item -ItemType Directory -Force $savesDir | Out-Null
$saveMarker = Join-Path $savesDir 'g3-marker.sav'
Set-Content -Path $saveMarker -Value 'g3 player data' -Encoding ascii
$saveHash = Hash $saveMarker
$preferencesMarker = Join-Path $install1 'preferences.ini'
Set-Content -Path $preferencesMarker -Value "; g3 player preferences`nmusic=50" -Encoding ascii
$preferencesHash = Hash $preferencesMarker

$upgradeResult = Invoke-Native $Setup @('/S', "/D=$install1") $WorkRoot
Check 'upgrade install exits with 0' { $upgradeResult.exit -eq 0 }
Check 'upgrade keeps settings.jsonc' { (Hash $settingsMarker) -eq $settingsHash }
Check 'upgrade keeps player data in the install folder' { (Hash $saveMarker) -eq $saveHash }
Check 'upgrade keeps preferences.ini in the install folder' { (Hash $preferencesMarker) -eq $preferencesHash }
Check 'upgrade keeps the placeholder original MAX.RES untouched' { (Hash (Join-Path $original 'MAX.RES')) -eq $maxResHash }

# --- 5. Uninstall removes only the client ----------------------------------------

Start-Uninstaller $install1
Check 'silent uninstall removes game.exe' { WaitUntil { -not (Test-Path (Join-Path $install1 'game.exe')) } 90 }
Check 'silent uninstall keeps the player saves in the install folder' {
    WaitUntil { (Hash $saveMarker) -eq $saveHash } 90
}
Check 'silent uninstall keeps preferences.ini in the install folder' {
    WaitUntil { (Hash $preferencesMarker) -eq $preferencesHash } 90
}
Check 'the install folder stays because it holds player data' { Test-Path $install1 }
Check 'uninstall keeps the placeholder original file untouched' { (Hash (Join-Path $original 'MAX.RES')) -eq $maxResHash }
Check 'uninstall keeps the companion maxint.json next to MAXINT.MVE' {
    (Hash (Join-Path $original 'maxint.json')) -eq $maxintEntry.sha256
}

Start-Uninstaller $install2
Check 'uninstall removes the desktop shortcut' { WaitUntil { -not (Test-Path $shortcutLink) } 90 }
Check 'uninstall removes the second install folder' { WaitUntil { -not (Test-Path $install2) } 90 }

# --- 6. A silent install without the original folder is refused ------------------

$badResult = Invoke-Native $Setup @('/S', "/D=$badTarget") $WorkRoot
Check 'silent install outside the original folder fails' { $badResult.exit -ne 0 }
Check 'silent install outside the original folder installs nothing' {
    -not (Test-Path (Join-Path $badTarget 'game.exe'))
}

# --- 7. Registry and oracles -----------------------------------------------------

$oracleAfter = (& git -C $RepoRoot status --porcelain -- origins/max-original origins/max-cpp-port origins/max-original-dasm) -join "`n"
Check 'oracles unchanged by the installer tests' { $oracleBefore -eq $oracleAfter }
Check 'no Start Menu folder is created' { -not (Test-Path $startMenuFolder) }
Check 'no ARP uninstall entry after all tests' { (@(Get-ArpMatches)).Count -eq 0 }

# --- Report ----------------------------------------------------------------------

$result = [pscustomobject]@{
    setup = $Setup
    work_root = $WorkRoot
    checks_passed = $script:Checks.Count
    checks_failed = $script:Failures.Count
    failures = @($script:Failures)
}
$resultText = $result | ConvertTo-Json -Depth 4
# UTF-8 without BOM: the release gate parses g3-result.json with jq.
[System.IO.File]::WriteAllText((Join-Path $WorkRoot 'g3-result.json'), $resultText, (New-Object System.Text.UTF8Encoding($false)))

Log "result: $($script:Checks.Count) passed, $($script:Failures.Count) failed"
Log "work root (kept for inspection): $WorkRoot"
if ($script:Failures.Count -gt 0) {
    throw "G3 FAILED: $($script:Failures -join '; ')"
}
Log 'G3 PASS'
