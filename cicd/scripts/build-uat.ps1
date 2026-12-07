#requires -version 5.1
<#
.SYNOPSIS
  Build a UAT (user acceptance testing) build of the M.A.X. client and stage it in qa-uat/.

.DESCRIPTION
  Builds `maxgame` with `panic = "abort"` and debug info, copies the exe and SDL3.dll into a
  timestamped directory, writes the per-build VERSION.txt and launcher, and updates
  qa-uat/README.md and qa-uat/MANIFEST.json.

  Default staging layout:

      qa-uat/<version>-<yyyymmdd-hhmmss>/
          maxgame.exe
          SDL3.dll
          maxgame.pdb
          VERSION.txt
          run-uat.cmd
          logs\
          debug\              (only with -DebugBuild)

  The release profile is built with `panic = "abort"` and `debug = 1` from the generated
  cargo config build\uat\cargo-profile.toml. Passing the profile through `--config` keeps
  the target rustflags of game-client\.cargo\config.toml (the 8 MiB main-thread stack).
  `run-uat.cmd` adds `--uat` (one save per completed turn plus the panic report in
  logs\maxgame.log) and exports RUST_BACKTRACE=1 at run time.

  Builds are not tracked by git: .gitignore keeps only README.md and MANIFEST.json.

.PARAMETER DebugBuild
  Also build the dev profile and stage it into <build>\debug\.

.PARAMETER Features
  max_app feature set. Default: sdl-vcpkg,sound,tls.

.PARAMETER Out
  Staging root. Default: <repo>\qa-uat.

.PARAMETER TargetDir
  CARGO_TARGET_DIR for the build. Default: <repo>\bin\target-uat.

.PARAMETER VcpkgRoot
  vcpkg directory. Default: $env:VCPKG_ROOT, then D:\dev\toolchain\vcpkg, then C:\vcpkg.

.PARAMETER SkipBuild
  Stage the binaries already present in <TargetDir>; do not run cargo.

.PARAMETER SkipSmoke
  Do not run the staged maxgame.exe --help check.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1 -DebugBuild -SkipSmoke
#>
param(
    [switch]$DebugBuild,
    [string]$Features = "sdl-vcpkg,sound,tls",
    [string]$Out = "",
    [string]$TargetDir = "",
    [string]$VcpkgRoot = "",
    [switch]$SkipBuild,
    [switch]$SkipSmoke
)

$ErrorActionPreference = "Stop"

function Fail([string]$message) {
    Write-Host "build-uat: $message" -ForegroundColor Red
    exit 1
}

# Native commands (cargo, cmd) write progress to stderr. With
# $ErrorActionPreference = "Stop" PowerShell 5.1 wraps stderr into
# NativeCommandError and kills the script even though the build is fine. While
# running native processes we switch to Continue and restore the exit code.
function Invoke-Native([scriptblock]$body) {
    $previous = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $code = 0
    try {
        & $body
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previous
    }
    return $code
}

# Project documentation and manifests are UTF-8 without BOM (HR-1.2). Set-Content
# -Encoding UTF8 writes a BOM in Windows PowerShell 5.1, so write the bytes directly.
function Write-Utf8([string]$path, [string]$text) {
    $parent = Split-Path -Parent $path
    if ($parent -and -not (Test-Path $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    [System.IO.File]::WriteAllText($path, $text, (New-Object System.Text.UTF8Encoding($false)))
}

function Get-Sha256([string]$path) {
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLower()
}

# PE header parsing: MZ, the PE\0\0 signature and Subsystem. Subsystem sits in the
# Optional Header at offset 0x44 for both PE32 and PE32+ (PE32+ has no BaseOfData,
# but ImageBase is wider, so the offset does not change): e_lfanew + 4 + 20 + 0x44.
# The UAT client is the SDL3 game build, so the expected subsystem is 2 (Windows GUI).
function Get-PeSubsystem([string]$file) {
    $bytes = [System.IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $file).Path)
    if ($bytes.Length -lt 0x40) { Fail "${file}: shorter than the DOS header" }
    if ($bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { Fail "${file}: no MZ header" }
    $lfanew = [BitConverter]::ToInt32($bytes, 0x3C)
    $optional = $lfanew + 4 + 20
    if ($lfanew -lt 0x40 -or ($optional + 0x46) -gt $bytes.Length) {
        Fail "${file}: broken e_lfanew=$lfanew ($($bytes.Length) bytes)"
    }
    if ($bytes[$lfanew] -ne 0x50 -or $bytes[$lfanew + 1] -ne 0x45 -or
        $bytes[$lfanew + 2] -ne 0 -or $bytes[$lfanew + 3] -ne 0) {
        Fail "${file}: no PE\0\0 signature at e_lfanew=$lfanew"
    }
    return [int][BitConverter]::ToUInt16($bytes, $optional + 0x44)
}

# <repo>\cicd\scripts -> <repo>
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Out) { $Out = Join-Path $root "qa-uat" }
elseif (-not [System.IO.Path]::IsPathRooted($Out)) { $Out = Join-Path (Get-Location).Path $Out }
if (-not $TargetDir) { $TargetDir = Join-Path $root "bin\target-uat" }
elseif (-not [System.IO.Path]::IsPathRooted($TargetDir)) { $TargetDir = Join-Path (Get-Location).Path $TargetDir }

# --- workspace version ------------------------------------------------------
$manifestPath = Join-Path $root "game-client\Cargo.toml"
if (-not (Test-Path $manifestPath)) { Fail "missing $manifestPath" }
$version = (Select-String -Path $manifestPath -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)"').Matches.Groups[1].Value
if (-not $version) { Fail "cannot read the version from $manifestPath" }

# Displayed form (same rule as max_app::version): 0.1.28-alpha -> 0.1.28a.
$displayVersion = $version
if ($version -match '^(.+)-([A-Za-z])[0-9A-Za-z.-]*$') {
    $displayVersion = $Matches[1] + $Matches[2]
}

# --- source revision --------------------------------------------------------
$git = Get-Command git -ErrorAction SilentlyContinue
if (-not $git) { Fail "git not found in PATH" }
$commit = (& git -C $root rev-parse HEAD 2>$null)
if ($LASTEXITCODE -ne 0 -or -not $commit) { Fail "$root is not a git checkout" }
$commit = $commit.Trim()
$commitShort = (& git -C $root rev-parse --short=12 HEAD 2>$null).Trim()
$branch = (& git -C $root rev-parse --abbrev-ref HEAD 2>$null).Trim()
# qa-uat/ is generated: its README and manifest must not make the source dirty.
$statusLines = @(& git -C $root status --porcelain -- . ":(exclude)qa-uat" 2>$null)
$dirty = $statusLines.Count -gt 0

$now = Get-Date
$stamp = $now.ToString("yyyyMMdd-HHmmss")
$timestampUtc = $now.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$timestampLocal = $now.ToString("yyyy-MM-ddTHH:mm:sszzz")

$workDir = Join-Path $root "build\uat"
New-Item -ItemType Directory -Force -Path $workDir | Out-Null

$releaseExe = Join-Path $TargetDir "release\maxgame.exe"
$debugExe = Join-Path $TargetDir "debug\maxgame.exe"

# --- Visual Studio (MSVC x64 + Windows SDK) ---------------------------------
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) { Fail "vswhere.exe not found: Visual Studio is not installed" }
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) { Fail "no Visual Studio with the 'Desktop development with C++' workload (VC.Tools.x86.x64)" }
$vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) { Fail "missing $vcvars" }

# --- vcpkg with SDL3 --------------------------------------------------------
$candidates = @()
if ($VcpkgRoot) { $candidates += $VcpkgRoot }
elseif ($env:VCPKG_ROOT) { $candidates += $env:VCPKG_ROOT }
$candidates += "D:\dev\toolchain\vcpkg", "C:\vcpkg"
$vcpkg = $null
foreach ($candidate in $candidates) {
    if ($candidate -and (Test-Path (Join-Path $candidate "installed\x64-windows\lib\SDL3.lib"))) {
        $vcpkg = $candidate
        break
    }
}
if (-not $vcpkg) {
    Fail ("no vcpkg with sdl3:x64-windows (looked in: " + ($candidates -join ", ") + "). " +
          "Install: git clone https://github.com/microsoft/vcpkg D:\dev\toolchain\vcpkg; " +
          "D:\dev\toolchain\vcpkg\bootstrap-vcpkg.bat; " +
          "D:\dev\toolchain\vcpkg\vcpkg.exe install sdl3:x64-windows")
}
$sdlLibDir = Join-Path $vcpkg "installed\x64-windows\lib"
$sdlDll = Join-Path $vcpkg "installed\x64-windows\bin\SDL3.dll"
if (-not (Test-Path $sdlDll)) { Fail "missing $sdlDll" }

# --- cargo ------------------------------------------------------------------
$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargo)) {
    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargoCmd) { Fail "cargo not found: install Rust 1.94.0 (https://win.rustup.rs)" }
    $cargo = $cargoCmd.Source
}
$cargoBin = Split-Path -Parent $cargo

# --- panic=abort profile ----------------------------------------------------
# A profile in a --config file applies to the target artifacts only (build scripts
# and proc macros keep their own panic strategy), unlike RUSTFLAGS, which would
# also replace the target rustflags of game-client\.cargo\config.toml.
$profileConfig = Join-Path $workDir "cargo-profile.toml"
$profileToml = @'
[profile.release]
panic = "abort"
debug = 1

[profile.dev]
panic = "abort"
debug = true
'@
Write-Utf8 $profileConfig ($profileToml + "`n")

# Relative to game-client/ (the cargo working directory), so the command recorded in
# VERSION.txt and MANIFEST.json can be replayed from the checkout.
$releaseCommand = "cargo build --release --locked --config ..\build\uat\cargo-profile.toml -p max_app --no-default-features --features $Features"
$debugCommand = "cargo build --locked --config ..\build\uat\cargo-profile.toml -p max_app --no-default-features --features $Features"

Write-Host "build-uat: M.A.X. Rust client $displayVersion (semver $version)"
Write-Host "  commit:     $commitShort on $branch$(if ($dirty) { ' (dirty)' } else { '' })"
Write-Host "  staging:    $Out"
Write-Host "  target dir: $TargetDir"
Write-Host "  features:   $Features"
Write-Host "  profiles:   release (panic=abort, debug info)$(if ($DebugBuild) { ' + debug (panic=abort, debug info)' } else { '' })"

if (-not $SkipBuild) {
    # vcvars64 is needed by the linker (link.exe) and the Windows SDK; environment
    # variables are set via .bat because in cmd `set VAR=value && ...` captures a
    # trailing space into the value, so only `set "VAR=value"` is used.
    $batLines = @(
        '@echo off',
        "call `"$vcvars`" >nul",
        "if errorlevel 1 exit /b 1",
        "set `"PATH=$cargoBin;%PATH%`"",
        "set `"VCPKG_ROOT=$vcpkg`"",
        "set `"LIB=%LIB%;$sdlLibDir`"",
        "set `"CARGO_TARGET_DIR=$TargetDir`"",
        "cd /d `"$root\game-client`"",
        "`"$cargo`" build --release --locked --config ..\build\uat\cargo-profile.toml -p max_app --no-default-features --features $Features",
        "if errorlevel 1 exit /b 1"
    )
    if ($DebugBuild) {
        $batLines += "`"$cargo`" build --locked --config ..\build\uat\cargo-profile.toml -p max_app --no-default-features --features $Features"
        $batLines += "if errorlevel 1 exit /b 1"
    }
    $batLines += "exit /b 0"
    $bat = Join-Path $workDir "build-uat.bat"
    Set-Content -Path $bat -Value $batLines -Encoding ASCII

    $buildLog = Join-Path $workDir "build.log"
    if (Test-Path $buildLog) { Remove-Item $buildLog -Force }
    [System.IO.File]::WriteAllText($buildLog, "")

    Write-Host ""
    Write-Host "== $releaseCommand =="
    $buildRc = Invoke-Native {
        & cmd.exe /c "`"$bat`" 2>&1" | ForEach-Object {
            $line = "$_"
            Write-Host $line
            [System.IO.File]::AppendAllText($buildLog, $line + [Environment]::NewLine)
        }
    }
    if ($buildRc -ne 0) { Fail "cargo build failed with exit code $buildRc (log: $buildLog)" }
}

if (-not (Test-Path $releaseExe)) {
    Fail "no $releaseExe after the build$(if ($SkipBuild) { ' (wrong -TargetDir or run without -SkipBuild)' } else { '' })"
}
if ($DebugBuild -and -not (Test-Path $debugExe)) {
    Fail "no $debugExe after the build"
}

# The runtime DLL must lie next to the exe (both for the build tree and the staged copy).
foreach ($profileDir in @("release", "debug")) {
    $dir = Join-Path $TargetDir $profileDir
    if (Test-Path $dir) { Copy-Item $sdlDll $dir -Force }
}

# --- staging ----------------------------------------------------------------
$buildId = "$displayVersion-$stamp"
$buildDir = Join-Path $Out $buildId
$suffix = 2
while (Test-Path $buildDir) {
    $buildId = "$displayVersion-$stamp-$suffix"
    $buildDir = Join-Path $Out $buildId
    $suffix++
}
New-Item -ItemType Directory -Force -Path $buildDir | Out-Null

function New-VersionText([string]$profile, [string]$command) {
    return @"
M.A.X.: Beyond Rust Horizon UAT build
=====================================
build id:   $buildId
version:    $displayVersion (semver $version)
commit:     $commit ($commitShort)
branch:     $branch
dirty:      $(if ($dirty) { "yes" } else { "no" })
built:      $timestampLocal (UTC $timestampUtc)
profile:    $profile
features:   $Features
command:    $command
staged:     qa-uat/$buildId
"@
}

function New-Launcher([string]$profile) {
    return @"
@echo off
rem UAT launcher ($profile profile): --uat (per-turn saves + panic report), RUST_BACKTRACE=1, log in .\logs\maxgame.log.
setlocal
set "RUST_BACKTRACE=1"
cd /d "%~dp0"
if not exist "logs" mkdir "logs"
maxgame.exe --uat %*
endlocal
"@
}

function Stage-Build([string]$sourceExe, [string]$destination, [string]$profile, [string]$command) {
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    Copy-Item $sourceExe (Join-Path $destination "maxgame.exe") -Force
    Copy-Item $sdlDll (Join-Path $destination "SDL3.dll") -Force
    $pdb = [System.IO.Path]::ChangeExtension($sourceExe, ".pdb")
    if (Test-Path $pdb) { Copy-Item $pdb (Join-Path $destination "maxgame.pdb") -Force }
    Write-Utf8 (Join-Path $destination "VERSION.txt") ((New-VersionText $profile $command) + "`n")
    Write-Utf8 (Join-Path $destination "run-uat.cmd") ((New-Launcher $profile) + "`n")
    New-Item -ItemType Directory -Force -Path (Join-Path $destination "logs") | Out-Null
}

Stage-Build $releaseExe $buildDir "release" $releaseCommand

if ($DebugBuild) {
    $debugDir = Join-Path $buildDir "debug"
    Stage-Build $debugExe $debugDir "debug" $debugCommand
}

function Get-Artifacts([string]$dir) {
    $names = @("maxgame.exe", "SDL3.dll", "maxgame.pdb", "run-uat.cmd", "VERSION.txt")
    $list = @()
    foreach ($name in $names) {
        $path = Join-Path $dir $name
        if (Test-Path $path) {
            $list += [ordered]@{
                path = $name
                bytes = (Get-Item -LiteralPath $path).Length
                sha256 = (Get-Sha256 $path)
            }
        }
    }
    return ,$list
}

$releaseArtifacts = Get-Artifacts $buildDir
$debugArtifacts = if ($DebugBuild) { Get-Artifacts (Join-Path $buildDir "debug") } else { $null }

# --- checks -----------------------------------------------------------------
$subsystem = Get-PeSubsystem (Join-Path $buildDir "maxgame.exe")
if ($subsystem -ne 2) {
    Fail "staged maxgame.exe has Subsystem=$subsystem, expected 2 (Windows GUI): the UAT build must be the SDL3 game build"
}

if (-not $SkipSmoke) {
    $helpFile = Join-Path $workDir "maxgame-help.txt"
    if (Test-Path $helpFile) { Remove-Item $helpFile -Force }
    Push-Location $buildDir
    try {
        $helpRc = Invoke-Native { & cmd.exe /c "`"$(Join-Path $buildDir 'maxgame.exe')`" --help > `"$helpFile`" 2>&1" }
    } finally {
        Pop-Location
    }
    $help = if (Test-Path $helpFile) { Get-Content $helpFile -Raw -Encoding UTF8 } else { "" }
    if ($helpRc -ne 0 -or $help -notmatch '--data-dir') {
        Fail "staged maxgame.exe --help failed (rc=$helpRc):`n$help"
    }
    Write-Host "check: PE Subsystem=2 (GUI), maxgame.exe --help OK"
} else {
    Write-Host "check: PE Subsystem=2 (GUI); --help smoke skipped (-SkipSmoke)"
}

# --- qa-uat/README.md -------------------------------------------------------
$readmePath = Join-Path $Out "README.md"
$readme = @'
# M.A.X.: Beyond Rust Horizon UAT builds

Generated by `cicd/scripts/build-uat.ps1`; change the script, not this file.

This directory is the staging area for UAT (user acceptance testing) builds.
Each build gets its own timestamped directory:

    qa-uat/<version>-<yyyymmdd-hhmmss>/

Contents of a build directory:

| Item | Purpose |
|---|---|
| `maxgame.exe` | the client, release profile with `panic=abort` and debug info |
| `SDL3.dll` | the SDL3 runtime; it must stay next to the exe |
| `maxgame.pdb` | symbols for crash analysis (when present) |
| `VERSION.txt` | version, commit, build time and the exact build command |
| `run-uat.cmd` | launcher: adds `--uat` (per-turn saves + panic report), exports `RUST_BACKTRACE=1`, creates `logs\`, starts the game |
| `logs\` | `maxgame.log` of the runs started from this directory |
| `debug\` | optional dev-profile build (`build-uat.ps1 -DebugBuild`) |

`MANIFEST.json` is the index of the staged builds: version, commit, timestamp,
build command and the sha256 of every artifact.

Git tracks only this README and `MANIFEST.json`. Builds, saves and logs are
ignored by `.gitignore` and must never be committed.

## How to run a build

1. Open the build directory and double-click `run-uat.cmd`, or call it from a
   terminal:

   ```
   run-uat.cmd
   ```

2. The launcher adds `--uat`, exports `RUST_BACKTRACE=1`, switches to the build
   directory and starts `maxgame.exe`, so the log is written to
   `<build>\logs\maxgame.log`.
3. `--uat` writes one V70 save per completed turn (`save<turn>.dta`) to
   `<game catalog>\qa-uat\saves`; the startup banner prints the exact directory.
   Inside the repository checkout the catalog is the repository root, so the
   saves are in `<repo>\qa-uat\saves`, not in the build directory. Slot 10 keeps
   its ordinary autosave.
4. A build does not contain the game data. Inside the repository checkout the
   client finds `origins\max-original` by walking up from the executable. If the
   build is moved outside the checkout, pass the paths explicitly:

   ```
   run-uat.cmd --data-dir D:\dev\max-port-debug\origins\max-original --assets-dir D:\dev\max-port-debug\origins\max-cpp-port\assets
   ```

5. The release build uses `panic=abort`: a Rust panic terminates the process
   immediately (exit code `0xC0000409`) instead of unwinding. The client's own
   panic hook still appends the panic message and a backtrace to
   `logs\maxgame.log` (`--uat` captures the frames even under `panic=abort`), so
   the log, the per-turn saves and `maxgame.pdb` are the evidence for a defect.

## When the game crashes or misbehaves

The exact build, the save that reproduces the problem and the log are required.
For every crash, copy into the build directory next to `maxgame.exe`:

1. The per-turn saves of the run: copy the whole `<game catalog>\qa-uat\saves`
   history (the last `save<turn>.dta` is the turn to reproduce). The ordinary
   autosave `save10.dta` (slot 10) is useful too.
2. `logs\maxgame.log`: the full log of the run, including the panic report.
3. `REPRO.txt`: optional but useful: the steps, the turn number and whether the
   defect repeats after loading the last `save<turn>.dta`.

The minimum repro set is:

    <build>\
        save<turn>.dta (or the whole qa-uat\saves history)
        logs\maxgame.log
        REPRO.txt

Keep the whole build directory: `MANIFEST.json` identifies the build by commit
and artifact hashes, and the crashing exe must match the log and the save.

## How a build is made

    powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1
    powershell -ExecutionPolicy Bypass -File cicd\scripts\build-uat.ps1 -DebugBuild

The script builds `maxgame` with the `sdl-vcpkg,sound,tls` features, stages the
artifacts, writes the per-build `VERSION.txt`, refreshes this README and appends
the build to `MANIFEST.json` (the last 20 builds are kept).
'@
Write-Utf8 $readmePath ($readme + "`n")

# --- qa-uat/MANIFEST.json ---------------------------------------------------
$manifestFile = Join-Path $Out "MANIFEST.json"
$previousBuilds = @()
if (Test-Path $manifestFile) {
    try {
        $parsed = Get-Content -Raw -LiteralPath $manifestFile | ConvertFrom-Json
    } catch {
        Fail "existing $manifestFile is not valid JSON; fix or remove it before staging"
    }
    if ($null -ne $parsed.builds) { $previousBuilds = @($parsed.builds) }
}

$entry = [ordered]@{
    id = $buildId
    directory = "qa-uat/$buildId"
    version = $displayVersion
    semver = $version
    commit = $commit
    commit_short = $commitShort
    branch = $branch
    dirty = [bool]$dirty
    timestamp_utc = $timestampUtc
    timestamp_local = $timestampLocal
    profile = "release"
    features = @($Features.Split(',') | ForEach-Object { $_.Trim() })
    panic = "abort"
    debug_info = $true
    target = "x86_64-pc-windows-msvc"
    cwd = "game-client"
    command = $releaseCommand
    env = [ordered]@{ RUST_BACKTRACE = "1" }
    artifacts = @($releaseArtifacts)
    debug_build = if ($DebugBuild) {
        [ordered]@{
            profile = "debug"
            command = $debugCommand
            artifacts = @($debugArtifacts)
        }
    } else { $null }
}

$builds = @($entry) + $previousBuilds
if ($builds.Count -gt 20) { $builds = @($builds[0..19]) }

$manifest = [ordered]@{
    schema = 1
    generated_by = "cicd/scripts/build-uat.ps1"
    note = "Index of UAT builds staged under qa-uat/. Only this file and README.md are tracked."
    updated_utc = $timestampUtc
    latest = $buildId
    builds = @($builds)
}
$json = $manifest | ConvertTo-Json -Depth 12
Write-Utf8 $manifestFile ($json + "`n")

try {
    $verify = $json | ConvertFrom-Json
} catch {
    Fail "the generated $manifestFile is not valid JSON"
}
if (@($verify.builds).Count -ne $builds.Count) {
    Fail "the generated $manifestFile has an unexpected build count"
}

# --- summary ----------------------------------------------------------------
$exe = Join-Path $buildDir "maxgame.exe"
$exeSize = (Get-Item -LiteralPath $exe).Length
$exeHash = Get-Sha256 $exe
Write-Host ""
Write-Host "staged UAT build:"
Write-Host "  $buildDir\"
Write-Host ("    maxgame.exe  {0:N0} bytes, sha256 {1}" -f $exeSize, $exeHash)
Write-Host "    SDL3.dll, maxgame.pdb, VERSION.txt, run-uat.cmd, logs\"
if ($DebugBuild) { Write-Host "    debug\ (dev profile)" }
Write-Host "  run:    `"$(Join-Path $buildDir 'run-uat.cmd')`""
Write-Host "  index:  $manifestFile"
Write-Host "  runbook: $readmePath"
