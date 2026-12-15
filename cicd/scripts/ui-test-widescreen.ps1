#requires -version 5.1
# ui-test-widescreen.ps1 - live GUI regression for the widescreen chain:
# Setup -> 1600x900 + linear -> Full Screen (Alt+Enter) -> start game.
#
# The chain was observed to lose the wide 854x480 logical frame while the
# window ran a 16:9 target. The regression pins three presentation rules:
#  * the Setup resolution button reaches 1600x900 and keeps the W1 wide frame
#    (854x480) on the running presentation;
#  * a filter-only click in the Setup dialog does not rebuild the window while
#    it is fullscreen (the window handle and the fullscreen state stay);
#  * starting a local match in fullscreen keeps the wide map: the session frame
#    fills the 16:9 window instead of the centered native 640x480 frame.
#
# Frames are captured into qa/out/widescreen-repro by default:
#  00-launch.png, 01-setup-640x480.png, 02-setup-1600x900-linear.png,
#  03-fullscreen-main-menu.png, 04-fullscreen-filter-linear.png,
#  05-session-fullscreen.png.
#
# The wide check measures the bounding box of the non-black client area: the
# wide session frame is 16:9 (aspect > 1.6, width > 90% of the window), while a
# native 640x480 frame is 4:3 and centered.
#
# Run:
#   powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\ui-test-widescreen.ps1
# Requires a built SDL client (game-client\target\release\maxgame.exe, or a
# build/ release candidate) and an interactive Windows desktop.
param(
    [string]$Exe = "",
    [string]$Out = ""
)

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class MaxWidescreenUi {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);

    public static bool IsFocused(IntPtr h) { return GetForegroundWindow() == h; }

    public static int CountColor(string path, int x0, int y0, int w, int h, int r, int g, int b, int tolerance) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                int count = 0;
                int maxY = Math.Min(y0 + h, bmp.Height);
                int maxX = Math.Min(x0 + w, bmp.Width);
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int i = y * data.Stride + x * 4;
                        if (Math.Abs(bytes[i] - b) <= tolerance &&
                            Math.Abs(bytes[i + 1] - g) <= tolerance &&
                            Math.Abs(bytes[i + 2] - r) <= tolerance) {
                            count++;
                        }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }

    // Bounding box of the non-black pixels: {minX, maxX, minY, maxY, width, height}.
    public static int[] ContentBox(string path, int threshold) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                int minX = bmp.Width, maxX = -1, minY = bmp.Height, maxY = -1;
                for (int y = 0; y < bmp.Height; y++) {
                    for (int x = 0; x < bmp.Width; x++) {
                        int i = y * data.Stride + x * 4;
                        if (bytes[i] > threshold || bytes[i + 1] > threshold || bytes[i + 2] > threshold) {
                            if (x < minX) minX = x;
                            if (x > maxX) maxX = x;
                            if (y < minY) minY = y;
                            if (y > maxY) maxY = y;
                        }
                    }
                }
                if (maxX < 0) return new int[] { 0, 0, 0, 0, bmp.Width, bmp.Height };
                return new int[] { minX, maxX, minY, maxY, bmp.Width, bmp.Height };
            } finally { bmp.UnlockBits(data); }
        }
    }
}
'@

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if (-not $Out) { $Out = Join-Path $root 'qa\out\widescreen-repro' }
New-Item -ItemType Directory -Force $Out | Out-Null
Get-ChildItem $Out -Filter '*.png' -ErrorAction SilentlyContinue | Remove-Item -Force

if (-not $Exe) {
    $candidates = @(
        (Join-Path $root 'game-client\target\release\maxgame.exe'),
        (Join-Path $root 'build\win-msvc-target\release\maxgame.exe'),
        (Join-Path $root 'bin\target\release\maxgame.exe'),
        (Join-Path $root 'release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe'),
        (Join-Path $root 'bin\release\max_app-0.1.28-alpha-windows-x86_64-ui\maxgame.exe')
    )
    $Exe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $Exe -or -not (Test-Path $Exe)) {
    throw 'ui-test-widescreen: no built maxgame.exe (build the SDL client first)'
}

$script:stdout = Join-Path $Out 'stdout.log'
$script:stderr = Join-Path $Out 'stderr.log'
Get-Process maxgame -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 800

$env:MAX_DEBUG_INPUT = '1'
$script:process = Start-Process -FilePath $Exe `
    -ArgumentList '--ui', '--widescreen', 'auto', '--scale', '1', '--filter', 'nearest', `
        '--data-dir', (Join-Path $root 'origins/max-original') `
    -WorkingDirectory $root -RedirectStandardOutput $script:stdout -RedirectStandardError $script:stderr -PassThru
Remove-Item Env:\MAX_DEBUG_INPUT

function Fail([string]$message) {
    Write-Host "FAIL: $message" -ForegroundColor Red
    throw $message
}

function Read-Text([string]$path) {
    try {
        if (-not (Test-Path $path)) { return '' }
        $stream = [System.IO.File]::Open($path, [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        try {
            $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
            try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
    } catch { return '' }
}

function Wait-Pattern([string]$path, [string]$pattern, [int]$timeoutMs = 8000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        if ((Read-Text $path) -match $pattern) { return $true }
        Start-Sleep -Milliseconds 120
    }
    return $false
}

function Wait-Count([string]$path, [string]$word, [int]$count, [int]$timeoutMs = 8000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $matches = [regex]::Matches((Read-Text $path), [regex]::Escape($word)).Count
        if ($matches -ge $count) { return $true }
        Start-Sleep -Milliseconds 120
    }
    return $false
}

function Wait-Window([int]$timeoutMs = 20000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $script:process.Refresh()
        if ($script:process.HasExited) {
            throw "ui-test-widescreen: the client exited (exit=$($script:process.ExitCode)): $(Read-Text $script:stderr)"
        }
        if ($script:process.MainWindowHandle -ne [IntPtr]::Zero) { return $script:process.MainWindowHandle }
        Start-Sleep -Milliseconds 200
    }
    throw 'ui-test-widescreen: the window did not appear in 20 s'
}

function Get-Client([IntPtr]$h) {
    $rc = New-Object MaxWidescreenUi+RECT
    [void][MaxWidescreenUi]::GetClientRect($h, [ref]$rc)
    $origin = New-Object MaxWidescreenUi+POINT
    [void][MaxWidescreenUi]::ClientToScreen($h, [ref]$origin)
    [pscustomobject]@{ W = $rc.R - $rc.L; H = $rc.B - $rc.T; X = $origin.X; Y = $origin.Y }
}

function Ensure-Focus {
    for ($i = 0; $i -lt 12; $i++) {
        [void][MaxWidescreenUi]::ShowWindow($script:hwnd, 9)
        [void][MaxWidescreenUi]::SetForegroundWindow($script:hwnd)
        Start-Sleep -Milliseconds 120
        if ([MaxWidescreenUi]::IsFocused($script:hwnd)) { return $true }
    }
    return $false
}

function Set-Pointer([int]$screenX, [int]$screenY) {
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        [void][MaxWidescreenUi]::SetCursorPos($screenX, $screenY)
        Start-Sleep -Milliseconds 60
        $point = New-Object MaxWidescreenUi+POINT
        [void][MaxWidescreenUi]::GetCursorPos([ref]$point)
        if ([math]::Abs($point.X - $screenX) -le 1 -and [math]::Abs($point.Y - $screenY) -le 1) { return $true }
    }
    return $false
}

# Maps a point of a logical frame fitted into the current client area.
function Click-Logical([int]$x, [int]$y, [int]$frameW = 640, [int]$frameH = 480) {
    if (-not (Ensure-Focus)) { Fail 'the game window does not own the focus' }
    $client = Get-Client $script:hwnd
    $k = [math]::Min([double]($client.W / $frameW), [double]($client.H / $frameH))
    $ox = ($client.W - $frameW * $k) / 2
    $oy = ($client.H - $frameH * $k) / 2
    $cx = [int]($ox + $x * $k)
    $cy = [int]($oy + $y * $k)
    if (-not (Set-Pointer ($client.X + $cx) ($client.Y + $cy))) {
        Fail "the desktop keeps moving the pointer away from ($cx,$cy)"
    }
    [MaxWidescreenUi]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 50
    [MaxWidescreenUi]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
    Write-Host "click logical=($x,$y) frame=${frameW}x${frameH} client=$($client.W)x$($client.H) at=$cx,$cy"
}

function Send-Key([byte]$vk) {
    if (-not (Ensure-Focus)) { Fail 'the game window does not own the focus' }
    [MaxWidescreenUi]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 50
    [MaxWidescreenUi]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 250
}

function Save-Shot([string]$name) {
    Ensure-Focus | Out-Null
    $client = Get-Client $script:hwnd
    if ($client.W -le 0 -or $client.H -le 0) { Fail "no client area for screenshot $name" }
    $bmp = New-Object System.Drawing.Bitmap $client.W, $client.H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($client.X, $client.Y, 0, 0, $bmp.Size)
    $g.Dispose()
    $path = Join-Path $Out "$name.png"
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Host "shot $name ($($client.W)x$($client.H))"
    return $path
}

function Get-FrameView([int]$frameW = 640, [int]$frameH = 480) {
    $client = Get-Client $script:hwnd
    $k = [math]::Min([double]($client.W / $frameW), [double]($client.H / $frameH))
    return [pscustomobject]@{
        K = $k
        OX = ($client.W - $frameW * $k) / 2
        OY = ($client.H - $frameH * $k) / 2
        W = $client.W
        H = $client.H
    }
}

# The main menu draws its green caption at frame (236,145) 172x15.
function Get-MainMenuGreen([string]$shot) {
    $v = Get-FrameView
    $x = [int]($v.OX + 236 * $v.K)
    $y = [int]($v.OY + 145 * $v.K)
    return [MaxWidescreenUi]::CountColor($shot, $x, $y, [int](172 * $v.K), [int](15 * $v.K), 0, 255, 0, 60)
}

# The Setup title is green at frame (228,41) 184x17.
function Get-SetupTitleGreen([string]$shot) {
    $v = Get-FrameView
    $x = [int]($v.OX + 228 * $v.K)
    $y = [int]($v.OY + 41 * $v.K)
    return [MaxWidescreenUi]::CountColor($shot, $x, $y, [int](184 * $v.K), [int](17 * $v.K), 0, 255, 0, 60)
}

# Waits for a resolution rebuild: the HWND must change and the client must be
# the exact target size (the old window is destroyed after the new one exists).
function Wait-RebuiltWindow([IntPtr]$oldHandle, [int]$width, [int]$height, [int]$timeoutMs = 8000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $script:process.Refresh()
        $handle = $script:process.MainWindowHandle
        if ($handle -ne [IntPtr]::Zero) {
            $client = Get-Client $handle
            if ($handle -ne $oldHandle -and $client.W -eq $width -and $client.H -eq $height) {
                return $handle
            }
        }
        Start-Sleep -Milliseconds 120
    }
    return [IntPtr]::Zero
}

function Save-Logs {
    Copy-Item $script:stdout (Join-Path $Out 'stdout-run.log') -Force -ErrorAction SilentlyContinue
    Copy-Item $script:stderr (Join-Path $Out 'stderr-run.log') -Force -ErrorAction SilentlyContinue
}

# Asserts that a captured session frame is the wide 16:9 frame: the non-black
# content spans more than 90% of the window width and has an aspect above 1.6.
function Assert-WideSession([string]$shot, [string]$label) {
    $box = [MaxWidescreenUi]::ContentBox($shot, 16)
    $contentW = $box[1] - $box[0] + 1
    $contentH = $box[3] - $box[2] + 1
    $aspect = [double]$contentW / [double]$contentH
    $widthFraction = [double]$contentW / [double]$box[4]
    Write-Host ("{0}: content {1}x{2} of {3}x{4}, aspect {5:F3}, width {6:P0}" -f `
        $label, $contentW, $contentH, $box[4], $box[5], $aspect, $widthFraction)
    if ($widthFraction -lt 0.90) { Fail "$label does not span the window width (wide frame is missing)" }
    if ($aspect -lt 1.60) { Fail "$label is not the wide frame (aspect $aspect)" }
}

try {
    $script:hwnd = Wait-Window
    Start-Sleep -Milliseconds 800
    $launchShot = Save-Shot '00-launch'

    # The client starts on the intro movie when maxint.mve is present. Esc returns
    # to the main menu only when the intro is on screen.
    if ((Get-MainMenuGreen $launchShot) -lt 40) {
        Send-Key 0x1B
        Start-Sleep -Milliseconds 1500
    }

    $mainMenu = Save-Shot '00b-main-menu'
    if ((Get-MainMenuGreen $mainMenu) -lt 40) { Fail 'the main menu is not on screen' }

    # ---- Setup -> Resolution 1600x900 + Filter linear ----------------------
    Click-Logical 485 294
    Start-Sleep -Milliseconds 500
    $setupShot = Save-Shot '01-setup-640x480'
    if ((Get-SetupTitleGreen $setupShot) -lt 20) { Fail 'Setup did not open the dialog' }

    $targets = @(
        @(800, 600), @(1024, 768), @(1280, 960),
        @(1280, 720), @(1366, 768), @(1600, 900)
    )
    foreach ($target in $targets) {
        $oldHandle = $script:hwnd
        # Resolution button center is frame (350,293).
        Click-Logical 350 293
        $newHandle = Wait-RebuiltWindow $oldHandle $target[0] $target[1]
        if ($newHandle -eq [IntPtr]::Zero) {
            $client = Get-Client $script:hwnd
            Fail "resolution $($target[0])x$($target[1]) did not rebuild the window (client $($client.W)x$($client.H))"
        }
        $script:hwnd = $newHandle
    }
    if (-not (Wait-Pattern $script:stdout '1600x900' 4000)) { Fail 'the log has no 1600x900 resolution switch' }
    if (-not (Wait-Pattern $script:stdout '854x480' 4000)) { Fail 'the log has no wide 854x480 frame' }

    # Filter button center is frame (350,325); nearest -> linear.
    $beforeFilter = $script:hwnd
    Click-Logical 350 325
    if (-not (Wait-Count $script:stdout 'linear' 1 4000)) { Fail 'the log has no linear filter switch' }
    if ($script:hwnd -ne $beforeFilter) { Fail 'a filter-only change rebuilt the window' }
    $setup1600 = Save-Shot '02-setup-1600x900-linear'
    if ((Get-SetupTitleGreen $setup1600) -lt 20) { Fail 'the Setup dialog is not drawn at 1600x900' }
    $client1600 = Get-Client $script:hwnd
    if ($client1600.W -ne 1600 -or $client1600.H -ne 900) {
        Fail "the Setup window must be exactly 1600x900, got $($client1600.W)x$($client1600.H)"
    }

    # ---- Done -> fullscreen -----------------------------------------------
    Click-Logical 366 423
    Start-Sleep -Milliseconds 500

    if (-not (Ensure-Focus)) { Fail 'the game window does not own the focus' }
    [MaxWidescreenUi]::keybd_event(0x12, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [MaxWidescreenUi]::keybd_event(0x0D, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [MaxWidescreenUi]::keybd_event(0x0D, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [MaxWidescreenUi]::keybd_event(0x12, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
    if (-not (Wait-Pattern $script:stderr 'fullscreen=true' 5000)) { Fail 'Alt+Enter did not enter fullscreen' }
    Save-Shot '03-fullscreen-main-menu' | Out-Null

    # ---- filter-only change while fullscreen must not rebuild the window ---
    Click-Logical 485 294
    Start-Sleep -Milliseconds 500
    $beforeFullscreenFilter = $script:hwnd
    Click-Logical 350 325     # linear -> nearest
    Start-Sleep -Milliseconds 400
    $script:process.Refresh()
    if ($script:process.MainWindowHandle -ne $beforeFullscreenFilter) {
        Fail 'a filter-only change while fullscreen rebuilt the window'
    }
    Click-Logical 350 325     # nearest -> linear
    if (-not (Wait-Count $script:stdout 'linear' 2 4000)) { Fail 'the fullscreen filter did not return to linear' }
    if ($script:hwnd -ne $beforeFullscreenFilter) {
        Fail 'a filter-only change while fullscreen rebuilt the window'
    }
    Save-Shot '04-fullscreen-filter-linear' | Out-Null
    Click-Logical 366 423     # Done
    Start-Sleep -Milliseconds 500

    # ---- start a local custom match (the recorded click path) --------------
    Click-Logical 485 189     # New Game
    Start-Sleep -Milliseconds 400
    Click-Logical 568 458
    Click-Logical 568 458
    Click-Logical 312 194
    Click-Logical 568 458
    Click-Logical 474 463
    Send-Key 0x0D
    Click-Logical 484 261     # Custom Game
    Start-Sleep -Milliseconds 500
    Click-Logical 568 458
    Click-Logical 568 458
    Click-Logical 312 194
    Click-Logical 568 458
    Click-Logical 474 463
    Send-Key 0x0D
    Start-Sleep -Milliseconds 1500
    Save-Shot '05-mobilize' | Out-Null
    Start-Sleep -Milliseconds 3500
    $sessionShot = Save-Shot '05-session-fullscreen'
    Assert-WideSession $sessionShot 'session fullscreen'

    Save-Logs
    Write-Host 'PASS: Setup(1600x900+linear) -> Full Screen -> game start keeps the wide 854x480 map'
}
finally {
    Save-Logs
    if ($script:process -and -not $script:process.HasExited) {
        Stop-Process -Id $script:process.Id -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 300
    Write-Host "EXITED: $($script:process.HasExited)"
}
