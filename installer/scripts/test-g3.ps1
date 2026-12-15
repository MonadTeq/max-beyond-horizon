# Gate G3 tests for the Windows NSIS installer.
#
# Covers the owner decision 2026-12-12 (docs/development/distro-installers.md
# section D): the package carries the client and its project assets only - no
# original game data and no HD remaster - and the game is installed into a
# subfolder of the original M.A.X. folder, reading the original in place.
#
# Checks: the manifest covers every original file of the inventory and marks
# every group required, the original-files checker (exit codes 0/1, compact
# warning, hash check) and the setup's /CHECKORIGINAL mode, a silent install
# that still succeeds with missing original files (the warning is not blocking),
# the setup size (no data/remaster in the package), a silent install into
# <original>\<subfolder>,
# the installed payload and its hashes, the absence of data/ and remaster/ in
# the install folder, the game launched from the install folder against the
# original data, the player data (saves, missions, preferences.ini) written
# into the install folder and never next to the original MAX.RES, the optional
# desktop shortcut, an upgrade that keeps settings and player data, an
# uninstall that removes only the client and keeps the player data, a silent
# install refused when the parent folder has no MAX.RES, no ARP entries and
# untouched oracles.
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

# Runs a native command (the setup, the uninstaller or the game) with a working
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
$arpBefore = @(Get-ArpMatches)

# A faithful stand-in for the player's original installation: the licensed data
# exactly as it is shipped by the original game (no PATCHES.RES / maxint.json,
# those are project assets inside the package).
$original = Join-Path $WorkRoot 'original'
New-Item -ItemType Directory -Force $original | Out-Null
Log "copying the original data set to $original"
Copy-Item (Join-Path $RepoRoot 'origins\max-original\*') $original -Recurse -Force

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

# Small stand-ins for an original folder with missing files: the checker does
# not alter the licensed data, so these are built from copies.
$checkMinimal = Join-Path $WorkRoot 'check-minimal'
$checkNoPalette = Join-Path $WorkRoot 'check-no-palette'
$checkCorrupt = Join-Path $WorkRoot 'check-corrupt-palette'
foreach ($dir in @($checkMinimal, $checkNoPalette, $checkCorrupt)) {
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item (Join-Path $original 'MAX.RES') $dir -Force
}
Copy-Item (Join-Path $original 'COLOR.PAL') $checkMinimal -Force
Set-Content -Path (Join-Path $checkCorrupt 'COLOR.PAL') -Value 'not the palette' -Encoding ascii

$checkFull = Invoke-OriginalCheck $original
Check 'original-files check reports the complete original as OK (exit 0)' {
    ($checkFull.exit -eq 0) -and
    ($checkFull.stdout -match 'Result: OK') -and
    ($checkFull.stdout -match 'present\s+MAX\.RES') -and
    ($checkFull.stdout -match 'present\s+COLOR\.PAL')
}

$checkMinimalRun = Invoke-OriginalCheck $checkMinimal -Compact
Check 'original-files check returns 1 when any group is missing' {
    ($checkMinimalRun.exit -eq 1) -and
    ($checkMinimalRun.stdout -match 'Missing original files \(505\)')
}
Check 'the compact warning lists missing files and counts the rest' {
    ($checkMinimalRun.stdout -match 'CRATER_1\.WRL') -and
    ($checkMinimalRun.stdout -match '\+497 more')
}

$checkNoPaletteRun = Invoke-OriginalCheck $checkNoPalette
Check 'original-files check returns 1 and reports the missing required file' {
    ($checkNoPaletteRun.exit -eq 1) -and
    ($checkNoPaletteRun.stdout -match 'missing\s+COLOR\.PAL') -and
    ($checkNoPaletteRun.stdout -match 'ORIGINAL FILES ARE MISSING')
}

$checkCorruptRun = Invoke-OriginalCheck $checkCorrupt -Compact
Check 'original-files check rejects a corrupted key file (size or sha256 mismatch)' {
    ($checkCorruptRun.exit -eq 1) -and
    ($checkCorruptRun.stdout -match 'COLOR\.PAL \(invalid\)')
}

# The compiled setup embeds the checker and the manifest. /CHECKORIGINAL runs
# the same check on the folder named with /D and installs nothing, so the gate
# can verify the packaged checker and the warning source deterministically.
$setupCheckFull = Invoke-Native $Setup @('/S', '/CHECKORIGINAL', "/D=$original") $WorkRoot 180
Check 'setup /CHECKORIGINAL reports the complete original with exit 0' {
    $setupCheckFull.exit -eq 0
}
$setupCheckMinimal = Invoke-Native $Setup @('/S', '/CHECKORIGINAL', "/D=$checkMinimal") $WorkRoot 180
Check 'setup /CHECKORIGINAL returns 1 when any group is missing' {
    $setupCheckMinimal.exit -eq 1
}
$setupCheckNoPalette = Invoke-Native $Setup @('/S', '/CHECKORIGINAL', "/D=$checkNoPalette") $WorkRoot 180
Check 'setup /CHECKORIGINAL returns 1 for a missing required file' {
    $setupCheckNoPalette.exit -eq 1
}
Check 'setup /CHECKORIGINAL installs nothing' {
    (-not (Test-Path (Join-Path $checkMinimal 'BRH'))) -and
    (-not (Test-Path (Join-Path $checkMinimal 'game.exe'))) -and
    (-not (Test-Path (Join-Path $checkNoPalette 'game.exe')))
}

# Missing files must not block the installation: a silent install into an
# original folder that only has MAX.RES and COLOR.PAL still succeeds.
$minimalInstall = Join-Path $checkMinimal 'BRH'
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

# --- 2. Silent install into a subfolder of the original --------------------------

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
Check 'the original data is untouched by the install' {
    (Hash (Join-Path $original 'MAX.RES')) -eq (InventoryEntry 'MAX.RES').sha256
}
Check 'no desktop shortcut without /SHORTCUT' { -not (Test-Path $shortcutLink) }
Check 'no ARP uninstall entry is written' { (@(Get-ArpMatches)).Count -eq 0 }

# --- 3. The installed client runs against the original in place -------------------

$framePath = Join-Path $WorkRoot 'frame.ppm'
$launchArgs = @('--patches', (Join-Path $install1 'PATCHES.RES'), '--user-dir', $install1)
$originalNames = @(Get-ChildItem $original -Name | Sort-Object)
$originalSaveHash = Hash (Join-Path $original 'save10.cam')
$newGame = Invoke-Native (Join-Path $install1 'game.exe') (@('--new-game', '--out', $framePath) + $launchArgs) $install1 300
Check 'installed game.exe --new-game exits with 0 from the install folder' { $newGame.exit -eq 0 }
Check '--new-game loaded PATCHES.RES from the package' { $newGame.stdout -match 'PATCHES\.RES=[1-9]\d*' }
Check '--new-game loaded MAX.RES and the planet map from the original' {
    ($newGame.stdout -match 'assets: MAX\.RES=[1-9]\d*') -and ($newGame.stdout -match 'world=SNOW_1')
}
Check '--new-game wrote the frame file' {
    (Test-Path $framePath) -and ((Get-Item $framePath).Length -gt 100000)
}

$savePath = Join-Path $original 'SAVE1.CAM'
$demo = Invoke-Native (Join-Path $install1 'game.exe') (@('--demo', $savePath, '--turns', '1') + $launchArgs) $install1 300
Check 'installed game.exe --demo exits with 0' { $demo.exit -eq 0 }
Check '--demo ran the tick loop' { $demo.stdout -match 'ticks=1 turn=1' }
Check 'the client resolved the original data without a fallback warning' {
    ($demo.stdout + $demo.stderr) -notmatch 'fallback'
}
Check 'the client writes its log into the install folder' {
    Test-Path (Join-Path $install1 'logs\maxgame.log')
}

# The player data belongs to the install folder (--user-dir): a UAT run plays one
# completed round, which writes the slot-10 autosave and the per-turn UAT save.
$uat = Invoke-Native (Join-Path $install1 'game.exe') (@('--uat', '--demo', $savePath, '--turns', '1') + $launchArgs) $install1 300
Check 'installed game.exe --uat --demo exits with 0' { $uat.exit -eq 0 }
Check 'the autosave is written into the install folder' {
    @(Get-ChildItem $install1 -Recurse -File -Filter 'save10.*' -ErrorAction SilentlyContinue).Count -ge 1
}
Check 'the per-turn UAT saves are written into the install folder' {
    @(Get-ChildItem (Join-Path $install1 'qa-uat\saves') -File -ErrorAction SilentlyContinue).Count -ge 1
}
Check 'the client creates no player data next to the original MAX.RES' {
    (-not (Test-Path (Join-Path $original 'saves'))) -and
    (-not (Test-Path (Join-Path $original 'missions'))) -and
    (-not (Test-Path (Join-Path $original 'qa-uat'))) -and
    ((Hash (Join-Path $original 'save10.cam')) -eq $originalSaveHash)
}
Check 'the original folder has no new entries after the client runs' {
    $after = @(Get-ChildItem $original -Name | Sort-Object)
    @(Compare-Object $originalNames $after).Count -eq 0
}

# --- 4. Silent install with /SHORTCUT ---------------------------------------------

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

# --- 5. Upgrade over the existing installation ------------------------------------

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
$maxResHash = Hash (Join-Path $original 'MAX.RES')

$upgradeResult = Invoke-Native $Setup @('/S', "/D=$install1") $WorkRoot
Check 'upgrade install exits with 0' { $upgradeResult.exit -eq 0 }
Check 'upgrade keeps settings.jsonc' { (Hash $settingsMarker) -eq $settingsHash }
Check 'upgrade keeps player data in the install folder' { (Hash $saveMarker) -eq $saveHash }
Check 'upgrade keeps preferences.ini in the install folder' { (Hash $preferencesMarker) -eq $preferencesHash }
Check 'upgrade keeps the original MAX.RES untouched' { (Hash (Join-Path $original 'MAX.RES')) -eq $maxResHash }

# --- 6. Uninstall removes only the client ----------------------------------------

Start-Uninstaller $install1
Check 'silent uninstall removes game.exe' { WaitUntil { -not (Test-Path (Join-Path $install1 'game.exe')) } 90 }
Check 'silent uninstall keeps the player saves in the install folder' {
    WaitUntil { (Hash $saveMarker) -eq $saveHash } 90
}
Check 'silent uninstall keeps preferences.ini in the install folder' {
    WaitUntil { (Hash $preferencesMarker) -eq $preferencesHash } 90
}
Check 'the install folder stays because it holds player data' { Test-Path $install1 }
Check 'uninstall keeps the original data untouched' { (Hash (Join-Path $original 'MAX.RES')) -eq $maxResHash }
Check 'uninstall keeps the companion maxint.json next to MAXINT.MVE' {
    (Hash (Join-Path $original 'maxint.json')) -eq $maxintEntry.sha256
}

Start-Uninstaller $install2
Check 'uninstall removes the desktop shortcut' { WaitUntil { -not (Test-Path $shortcutLink) } 90 }
Check 'uninstall removes the second install folder' { WaitUntil { -not (Test-Path $install2) } 90 }

# --- 7. A silent install without the original folder is refused ------------------

$badResult = Invoke-Native $Setup @('/S', "/D=$badTarget") $WorkRoot
Check 'silent install outside the original folder fails' { $badResult.exit -ne 0 }
Check 'silent install outside the original folder installs nothing' {
    -not (Test-Path (Join-Path $badTarget 'game.exe'))
}

# --- 8. Registry and oracles -----------------------------------------------------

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
$result | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $WorkRoot 'g3-result.json') -Encoding UTF8

Log "result: $($script:Checks.Count) passed, $($script:Failures.Count) failed"
Log "work root (kept for inspection): $WorkRoot"
if ($script:Failures.Count -gt 0) {
    throw "G3 FAILED: $($script:Failures -join '; ')"
}
Log 'G3 PASS'
