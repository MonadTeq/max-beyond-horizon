#requires -version 5.1
<#
.SYNOPSIS
  Native Windows build of the M.A.X. Rust client (max_app) with the SDL3 window and sound,
  packaged into bin/bin/release/max_app-<ver>-windows-x86_64-ui/.

.DESCRIPTION
  The native twin of build-windows-console.ps1 (that one builds headless with MSVC,
  without SDL3 and sound): this script builds the INTERACTIVE client on the Windows host —
  SDL3 comes from vcpkg and is linked by MSVC, sound is rodio/cpal (WASAPI, no separate
  DLLs needed).

  Required (everything installs without admin rights except Visual Studio itself):
    * Visual Studio (Build Tools or Community) with the "Desktop development
      with C++" workload: MSVC x64, Windows SDK, CMake — located via vswhere;
    * Rust 1.94.0 (rustup, %USERPROFILE%\.cargo) — target x86_64-pc-windows-msvc;
    * vcpkg with sdl3:x64-windows installed
      (git clone https://github.com/microsoft/vcpkg D:\dev\toolchain\vcpkg;
       D:\dev\toolchain\vcpkg\bootstrap-vcpkg.bat;
       D:\dev\toolchain\vcpkg\vcpkg.exe install sdl3:x64-windows).

  The build does not pollute game-client/target (where the Linux/Docker artifacts live):
  it uses CARGO_TARGET_DIR=<repo>\bin\target.

  Run this script with PowerShell 7 (`pwsh`). The file is UTF-8 without BOM
  (HR-1.2) and carries Cyrillic user-facing text; Windows PowerShell 5.1 reads
  BOM-less UTF-8 with the ANSI code page and fails to parse it.

.PARAMETER VcpkgRoot
  vcpkg directory. Defaults to $env:VCPKG_ROOT, then D:\dev\toolchain\vcpkg,
  then C:\vcpkg.

.PARAMETER Out
  Artifact directory. Defaults to <repo>\bin\release.

.PARAMETER Features
  max_app feature set. Defaults to "sdl-vcpkg,sound,tls": the release UI build speaks
  https:// (api.deepseek.com) out of the box. The script builds with
  --no-default-features: otherwise the default
  `sdl-from-source` (building SDL3 via CMake) would be added to the explicit features instead of vcpkg.

.PARAMETER NoPackage
  Only build (and check --help), do not package.

.EXAMPLE
  pwsh -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1

.EXAMPLE
  pwsh -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\build-windows-ui.ps1 -NoPackage
#>
param(
    [string]$VcpkgRoot = "",
    [string]$Out = "",
    [string]$Features = "sdl-vcpkg,sound,tls",
    [switch]$NoPackage
)

$ErrorActionPreference = "Stop"

function Fail([string]$message) {
    Write-Host "build-windows-ui: $message" -ForegroundColor Red
    exit 1
}

# <repo>\cicd\scripts -> <repo>
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Out) { $Out = Join-Path $root "bin\release" }

# --- workspace version ------------------------------------------------------
$manifest = Join-Path $root "game-client\Cargo.toml"
if (-not (Test-Path $manifest)) { Fail "нет $manifest" }
$version = (Select-String -Path $manifest -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)"').Matches.Groups[1].Value
if (-not $version) { Fail "не удалось прочитать версию из $manifest" }

# --- Visual Studio (MSVC x64 + Windows SDK + CMake) -------------------------
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
if (-not (Test-Path $vswhere)) { Fail "нет vswhere.exe — Visual Studio не установлена" }
$vsPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vsPath) { Fail "не найдена VS с workload 'Desktop development with C++' (VC.Tools.x86.x64)" }
$vcvars = Join-Path $vsPath "VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) { Fail "нет $vcvars" }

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
    Fail ("не найден vcpkg с sdl3:x64-windows (искал: " + ($candidates -join ", ") + "). " +
          "Установка: git clone https://github.com/microsoft/vcpkg D:\dev\toolchain\vcpkg; " +
          "D:\dev\toolchain\vcpkg\bootstrap-vcpkg.bat; " +
          "D:\dev\toolchain\vcpkg\vcpkg.exe install sdl3:x64-windows")
}
$sdlLib = Join-Path $vcpkg "installed\x64-windows\lib"
$sdlBin = Join-Path $vcpkg "installed\x64-windows\bin"
$sdlDll = Join-Path $sdlBin "SDL3.dll"
if (-not (Test-Path $sdlDll)) { Fail "нет $sdlDll" }

# --- cargo ------------------------------------------------------------------
$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargo)) {
    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargoCmd) { Fail "cargo не найден: поставь Rust 1.94.0 (https://win.rustup.rs)" }
    $cargo = $cargoCmd.Source
}
$cargoBin = Split-Path -Parent $cargo

$targetDir = Join-Path $root "bin\target"
$exePath = Join-Path $targetDir "release\maxgame.exe"
$bundleName = "max_app-$version-windows-x86_64-ui"
$bundle = Join-Path $Out $bundleName
$zip = Join-Path $Out "$bundleName.zip"

Write-Host "build-windows-ui: M.A.X. Rust client $version → Windows x86_64 (UI: SDL3 + звук)"
Write-Host "  Visual Studio: $vsPath"
Write-Host "  vcpkg:         $vcpkg"
Write-Host "  cargo:         $cargo"
Write-Host "  features:      $Features"
Write-Host "  target dir:    $targetDir"

# vcvars64 is needed by the linker (link.exe) and the Windows SDK; environment variables are set
# via .bat: in cmd `set VAR=value && ...` captures a trailing space into the value,
# so only `set "VAR=value"`.
$bat = Join-Path $root "build\win-msvc-build.bat"
# A clean checkout has no build/ directory (it is gitignored), so create it here.
New-Item -ItemType Directory -Force (Split-Path -Parent $bat) | Out-Null
$batLines = @(
    '@echo off',
    "call `"$vcvars`" >nul",
    "set `"PATH=$cargoBin;%PATH%`"",
    "set `"VCPKG_ROOT=$vcpkg`"",
    "set `"LIB=%LIB%;$sdlLib`"",
    "set `"CARGO_TARGET_DIR=$targetDir`"",
    "cd /d `"$root\game-client`"",
    "`"$cargo`" build --release --locked -p max_app --no-default-features --features $Features",
    "exit /b %ERRORLEVEL%"
)
Set-Content -Path $bat -Value $batLines -Encoding ASCII
Write-Host "  батник:        $bat"

Write-Host ""
Write-Host "== cargo build --release -p max_app --no-default-features --features $Features =="
& cmd.exe /c "`"$bat`""
$buildRc = $LASTEXITCODE
if ($buildRc -ne 0) { Fail "cargo build завершился с кодом $buildRc (лог выше)" }
if (-not (Test-Path $exePath)) { Fail "после сборки нет $exePath" }

# --- DLLs next to the exe, PE subsystem and the --help check ---------------
$exeDir = Split-Path -Parent $exePath
Copy-Item $sdlDll $exeDir -Force
$exeSize = (Get-Item $exePath).Length
Write-Host ("exe: {0} ({1:N0} байт), SDL3.dll рядом" -f $exePath, $exeSize)

# The game build must have the windows subsystem (Subsystem=2), otherwise a double-click
# opens a console. We check the PE header directly (no dumpbin/vcvars).
# The helper is UTF-8 without BOM as well: run it with the current PowerShell 7
# host instead of Windows PowerShell 5.1, which cannot parse its Cyrillic text.
$peScript = Join-Path $PSScriptRoot "pe-subsystem.ps1"
$hostExe = (Get-Process -Id $PID).Path
& $hostExe -NoProfile -ExecutionPolicy Bypass -File $peScript -Path $exePath -Expected 2
if ($LASTEXITCODE -ne 0) { Fail "PE-подсистема $exePath не GUI (ожидалось Subsystem=2)" }

# The windows subsystem does not attach to a console: `& $exe --help` in PowerShell does not
# wait for the process and collects no output. cmd waits for the child process, and
# a `>` redirect still hands over the GUI exe's stdout — so we read the help from a file.
$helpFile = Join-Path $targetDir "maxgame-help.txt"
if (Test-Path $helpFile) { Remove-Item $helpFile -Force }
& cmd.exe /c "`"$exePath`" --help > `"$helpFile`" 2>&1"
$helpRc = $LASTEXITCODE
$help = if (Test-Path $helpFile) { Get-Content $helpFile -Raw -Encoding UTF8 } else { "" }
if ($helpRc -ne 0 -or $help -notmatch "ИСПОЛЬЗОВАНИЕ") {
    Fail "maxgame.exe --help не отработал (rc=$helpRc, Subsystem=2):`n$help"
}
Write-Host "проверка: PE Subsystem=2 (GUI), maxgame.exe --help — OK (GUI по умолчанию, --ui — alias)"

if ($NoPackage) {
    Write-Host ""
    Write-Host "Готово (без упаковки): $exePath"
    Write-Host "Запуск: `"$exePath`" (без флагов — GUI)"
    exit 0
}

# --- packaging --------------------------------------------------------------
Write-Host ""
Write-Host "== упаковка $bundleName =="
New-Item -ItemType Directory -Force -Path $Out | Out-Null
if (Test-Path $bundle) { Remove-Item $bundle -Recurse -Force }
New-Item -ItemType Directory -Path $bundle | Out-Null
Copy-Item $exePath $bundle
Copy-Item $sdlDll $bundle
Copy-Item (Join-Path $root "LICENSE") $bundle
Copy-Item (Join-Path $root "CHANGELOG.md") $bundle

$readme = @"
M.A.X. Rust client $version — Windows x86_64 (UI: SDL3 + звук)
==============================================================

Собран на Windows-хосте (MSVC + SDL3 из vcpkg):
  cargo build --release -p max_app --no-default-features --features $Features
Рядом с maxgame.exe лежит SDL3.dll — она обязательна, ставить ничего не нужно.
Звук — rodio/cpal (WASAPI), отдельных DLL не требует.

Окно без консоли
----------------
Это Gигровая сборка: подсистема Windows (Subsystem=2 в PE-заголовке), поэтому
двойной клик по maxgame.exe открывает только окно SDL3 — окно cmd не
появляется. Плата за это: stdout этой сборки не виден в терминале.
Для справки и headless-режимов есть Console-сборка
max_app-$version-windows-x86_64.zip; при необходимости вывод перенаправляется:
  maxgame.exe --help > help.txt

Запуск
------
  maxgame.exe                          # GUI: меню, создать/выбрать игру, партия
  maxgame.exe --ui                     # то же (совместимый alias)
  maxgame.exe --host                # хост
  maxgame.exe --connect HOST:PORT   # гость
  maxgame.exe --help

Управление в игре: мышь (LMB — выбор/атака, RMB — движение/отмена),
стрелки/Enter — меню, End Turn — конец хода, Esc — выход.

Данные игры
-----------
Клиент не содержит данных игры: нужны MAX.RES, PATCHES.RES, COLOR.PAL,
*.WRL и *.SPW из оригинальной M.A.X. (собственность Interplay Productions).
Пути задаются флагами:
  --data-dir <каталог>     MAX.RES, COLOR.PAL, *.WRL, *.SPW, сейвы
  --assets-dir <каталог>   PATCHES.RES
  --save / --demo <файл>   конкретный сейв (*.CAM)
Если рядом с exe есть каталоги origins\max-original\ и assets\, клиент поднимется до
них сам (как в дереве репозитория).

Сеть
----
Сетевые партии — только нативный host-режим:
  maxgame.exe --host                 # хост
  maxgame.exe --connect HOST:PORT    # гость
Меню "Multiplayer Game" → Host/Join Network Game.

Headless-вариант (без SDL/звука) — отдельный артефакт
bin/release/max_app-$version-windows-x86_64.zip.

Лицензия
--------
Код клиента — GPL-3.0-or-later (см. LICENSE). M.A.X. (C) 1996 Interplay Productions;
данные игры лицензией клиента не покрываются.
"@
Set-Content -Path (Join-Path $bundle "README.txt") -Value $readme -Encoding UTF8

Push-Location $bundle
try {
    $files = @("maxgame.exe", "SDL3.dll", "README.txt", "LICENSE", "CHANGELOG.md")
    $sums = foreach ($file in $files) {
        $hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower()
        "$hash  $file"
    }
    Set-Content -Path "SHA256SUMS" -Value $sums -Encoding ASCII
} finally {
    Pop-Location
}

if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $bundle -DestinationPath $zip -CompressionLevel Optimal
$zipHash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
Set-Content -Path "$zip.sha256" -Value "$zipHash  $bundleName.zip" -Encoding ASCII

$exeHash = (Get-FileHash -Algorithm SHA256 (Join-Path $bundle "maxgame.exe")).Hash.ToLower()
Write-Host ""
Write-Host "Готово:"
Write-Host "  $bundle\"
Write-Host ("    maxgame.exe  {0:N0} байт, sha256 {1}" -f $exeSize, $exeHash)
Write-Host "    SDL3.dll, README.txt, LICENSE, CHANGELOG.md, SHA256SUMS"
Write-Host "  $zip"
Write-Host ("    sha256 {0}" -f $zipHash)
Write-Host ""
Write-Host "Запуск: `"$(Join-Path $bundle 'maxgame.exe')`" (без флагов — GUI)"
