# net-ai.ps1 - play a network-vs-AI match in the REAL UI: one host window,
# three computer jars on The Cooler (world 3, SNOW_4), turn based.
#
# Owner task: test the network game with AI - one player plus three computers.
# The host screen fills the free jars with Computer seats (the port extension of
# the CH_CMP_D jars), sets the planet with the `Map` button, presses `Start` and
# plays the human turn; the builtin AI of the three computer teams plays its own
# turns afterwards.
#
# A Turn Based network round is sequential (`GameManager_TeamTurnTurnBased`):
# RED (the human) plays, presses End Turn, then GREEN, BLUE and GRAY play and
# close their own turns one after another (`network turn: team N` /
# `network AI: team N closed its turn`), and the round closes. The AI must not
# begin or move during the human's turn.
#
# Method:
#   * one windowed client (game-client\target\release\maxgame.exe, --scale 1,
#     --no-fow): fog of war is presentation only here, so the captured AI bases
#     show the units the AI landed and built;
#   * every click goes through SendInput (the window is focused first);
#   * the menu flow is the real one: host -> Multiplayer Game -> Host Network
#     Game -> Map x3 (The Cooler) -> three free jars (computers) -> Start;
#   * the start phases are confirmed with Enter (CargoMenu Done, landing site);
#   * per turn: wait for the human's turn, check that no computer turn started,
#     capture the player base and one AI base, press End Turn, wait for the three
#     computer teams in RED's order (GREEN, BLUE, GRAY) and for the round close;
#   * the run log records the turn order, the AI turn closes, the turn counter,
#     the End Turn caption colours and the per-frame hashes (the freeze check).
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File cicd\scripts\net-ai.ps1 -Turns 15
param(
    [string]$OutDir = '',
    [int]$Turns = 12,
    # Seconds to wait for one computer team to start and close its turn.
    [int]$AiWait = 120,
    # Party `Turn Time` to select in the lobby `Options` (0, 60, 120, 180, 240,
    # 300 or 360 s). 0 keeps the lobby default. The run asserts that the match
    # reports this value as the human turn clock.
    [int]$TurnTime = 0,
    # Do not press End Turn on the first human turn: wait for the party Turn Time
    # to expire and close it. Proves that the human clock is the party setting.
    # Requires -TurnTime > 0 and stops the run after the first round.
    [switch]$HumanTimer,
    [switch]$KeepProcess
)

$ErrorActionPreference = 'Stop'
if ($HumanTimer) {
    if ($TurnTime -le 0) { throw 'net-ai: -HumanTimer requires -TurnTime <seconds>' }
    # One round is enough to prove the human clock; the AI turns still follow it.
    $Turns = 1
}
$root = 'D:\dev\max-port-debug'
$exe = Join-Path $root 'game-client\target\release\maxgame.exe'
$dataDir = Join-Path $root 'origins\max-original'
$logicalWidth = 640
$logicalHeight = 480

if (-not (Test-Path -LiteralPath $exe)) { throw "net-ai: no built client at $exe" }
if (-not (Test-Path -LiteralPath (Join-Path $dataDir 'MAX.RES'))) {
    throw "net-ai: game data missing at $dataDir\MAX.RES"
}
if (-not $OutDir) { $OutDir = Join-Path $root 'qa\out\net-ai' }
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
if (Test-Path -LiteralPath $OutDir) { Remove-Item -LiteralPath $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$script:logFile = Join-Path $OutDir 'run.log'
$PID | Out-File -LiteralPath (Join-Path $OutDir 'run.pid') -Encoding ASCII
$script:step = 0
$script:inst = @{}

function Write-Log([string]$text) {
    $line = "{0} {1}" -f (Get-Date -Format 'HH:mm:ss.fff'), $text
    Write-Host $line
    Add-Content -LiteralPath $script:logFile -Value $line -Encoding ASCII
}

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;

// Win32 helper of the single-window host+AI playtest: focus, SendInput clicks,
// client-area capture and the panel pixel probes.
public static class Cap {
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x; public int y; }
    [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT {
        public int dx; public int dy; public uint mouseData; public uint dwFlags;
        public uint time; public IntPtr dwExtraInfo;
    }
    [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT {
        public ushort wVk; public ushort wScan; public uint dwFlags;
        public uint time; public IntPtr dwExtraInfo;
    }
    [StructLayout(LayoutKind.Explicit)] public struct INPUT {
        [FieldOffset(0)] public uint type;
        [FieldOffset(8)] public MOUSEINPUT mi;
        [FieldOffset(8)] public KEYBDINPUT ki;
    }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after,
        int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, IntPtr pid);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, INPUT[] p, int s);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();

    const uint LEFT_DOWN = 0x0002, LEFT_UP = 0x0004, KEYUP = 0x0002;
    const uint SWP_NOSIZE = 0x0001, SWP_NOMOVE = 0x0002, SWP_NOZORDER = 0x0004, SWP_NOACTIVATE = 0x0010;

    public static void DpiAware() { try { SetProcessDPIAware(); } catch { } }

    public static void MoveTo(IntPtr hwnd, int x, int y) {
        SetWindowPos(hwnd, IntPtr.Zero, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }

    public static void Topmost(IntPtr hwnd, bool on) {
        IntPtr after = on ? (IntPtr)(-1) : (IntPtr)(-2);
        SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    }

    public static bool Focused(IntPtr hwnd) { return GetForegroundWindow() == hwnd; }

    public static bool TakeForeground(IntPtr hwnd) {
        ShowWindow(hwnd, 9);
        SetForegroundWindow(hwnd);
        if (GetForegroundWindow() == hwnd) { return true; }
        uint foreground = GetWindowThreadProcessId(GetForegroundWindow(), IntPtr.Zero);
        uint current = GetCurrentThreadId();
        AttachThreadInput(current, foreground, true);
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        AttachThreadInput(current, foreground, false);
        return GetForegroundWindow() == hwnd;
    }

    public static bool ClickCaption(IntPtr hwnd) {
        RECT window; GetWindowRect(hwnd, out window);
        POINT origin = new POINT(); origin.x = 0; origin.y = 0;
        ClientToScreen(hwnd, ref origin);
        int caption = origin.y - window.Top;
        if (caption < 8) { return false; }
        INPUT[] a = new INPUT[2];
        a[0].type = 0; a[0].mi.dwFlags = LEFT_DOWN;
        a[1].type = 0; a[1].mi.dwFlags = LEFT_UP;
        SetCursorPos(window.Left + 40, window.Top + caption / 2);
        Thread.Sleep(80);
        return SendInput(2, a, Marshal.SizeOf(typeof(INPUT))) == 2;
    }

    public static bool Click(IntPtr hwnd, int x, int y) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        SetCursorPos(p.x, p.y);
        Thread.Sleep(100);
        INPUT[] a = new INPUT[2];
        a[0].type = 0; a[0].mi.dwFlags = LEFT_DOWN;
        a[1].type = 0; a[1].mi.dwFlags = LEFT_UP;
        return SendInput(2, a, Marshal.SizeOf(typeof(INPUT))) == 2;
    }

    public static bool MoveCursor(IntPtr hwnd, int x, int y) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        return SetCursorPos(p.x, p.y);
    }

    public static bool PressEnter() {
        INPUT[] a = new INPUT[2];
        a[0].type = 1; a[0].ki.wVk = 0x0D;
        a[1].type = 1; a[1].ki.wVk = 0x0D; a[1].ki.dwFlags = KEYUP;
        return SendInput(2, a, Marshal.SizeOf(typeof(INPUT))) == 2;
    }

    public static void Shot(IntPtr hwnd, string path) {
        POINT p = new POINT(); p.x = 0; p.y = 0;
        ClientToScreen(hwnd, ref p);
        RECT r; GetClientRect(hwnd, out r);
        using (Bitmap bmp = new Bitmap(r.Right, r.Bottom))
        using (Graphics g = Graphics.FromImage(bmp)) {
            g.CopyFromScreen(p.x, p.y, 0, 0, new Size(r.Right, r.Bottom));
            bmp.Save(path, ImageFormat.Png);
        }
    }

    public static int CountColor(string path, int x0, int y0, int w, int h, int r, int g, int b, int tol) {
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
                        if (Math.Abs(bytes[i] - b) <= tol &&
                            Math.Abs(bytes[i + 1] - g) <= tol &&
                            Math.Abs(bytes[i + 2] - r) <= tol) { count++; }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }

    public static int CountNonBlack(string path) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                int count = 0;
                for (int y = 0; y < bmp.Height; y++) {
                    for (int x = 0; x < bmp.Width; x++) {
                        int i = y * data.Stride + x * 4;
                        if (bytes[i] != 0 || bytes[i + 1] != 0 || bytes[i + 2] != 0) { count++; }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }
}
'@

[Cap]::DpiAware() | Out-Null

# --- file / trace helpers -------------------------------------------------
function Read-FileText([string]$path) {
    if (-not (Test-Path -LiteralPath $path)) { return '' }
    try {
        $stream = [System.IO.File]::Open($path, [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        try {
            $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
            try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
    } catch { return '' }
}

function Get-LogCount([string]$pattern) {
    $text = Read-FileText $script:inst['host'].Log
    return ([regex]::Matches($text, $pattern)).Count
}

function Get-LastLogLine([string]$pattern) {
    $text = Read-FileText $script:inst['host'].Log
    $m = [regex]::Matches($text, ($pattern + '[^\r\n]*'), 'Multiline')
    if ($m.Count -eq 0) { return '' }
    return $m[$m.Count - 1].Value
}

function Wait-LogCount([string]$pattern, [int]$minimum, [int]$timeoutMs, [string]$what) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        if ((Get-LogCount $pattern) -ge $minimum) { return $true }
        Start-Sleep -Milliseconds 150
    }
    return $false
}

function Wait-LogMatch([string]$pattern, [int]$timeoutMs, [string]$what) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        $line = Get-LastLogLine $pattern
        if ($line) { return $line }
        Start-Sleep -Milliseconds 150
    }
    return ''
}

function Get-TraceLineCount([string]$pattern) {
    $text = Read-FileText $script:inst['host'].Trace
    return ([regex]::Matches($text, $pattern, 'Multiline')).Count
}

function Get-TraceLastLine([string]$pattern) {
    $text = Read-FileText $script:inst['host'].Trace
    $m = [regex]::Matches($text, ($pattern + '[^\r\n]*'), 'Multiline')
    if ($m.Count -eq 0) { return '' }
    return $m[$m.Count - 1].Value
}

# --- window / focus -------------------------------------------------------
function Wait-Window($instance, [int]$timeoutMs = 30000) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        $instance.Proc.Refresh()
        if ($instance.Proc.HasExited) {
            throw "$($instance.Name): the client exited before opening a window (exit=$($instance.Proc.ExitCode))"
        }
        if ($instance.Proc.MainWindowHandle -ne [IntPtr]::Zero) { return $instance.Proc.MainWindowHandle }
        Start-Sleep -Milliseconds 150
    }
    throw "$($instance.Name): the client window did not appear within ${timeoutMs} ms"
}

function Get-ClientGeometry($instance) {
    $rect = New-Object Cap+RECT
    [Cap]::GetClientRect($instance.Hwnd, [ref]$rect) | Out-Null
    $instance.W = $rect.Right
    $instance.H = $rect.Bottom
    $instance.Sx = $rect.Right / [double]$logicalWidth
    $instance.Sy = $rect.Bottom / [double]$logicalHeight
}

function Focus-Client {
    $instance = $script:inst['host']
    for ($attempt = 0; $attempt -lt 4; $attempt++) {
        if ([Cap]::Focused($instance.Hwnd)) { return $true }
        if ([Cap]::TakeForeground($instance.Hwnd)) { return $true }
        if ([Cap]::ClickCaption($instance.Hwnd)) {
            Start-Sleep -Milliseconds 180
            if ([Cap]::Focused($instance.Hwnd)) { return $true }
        }
        Start-Sleep -Milliseconds 120
    }
    return [Cap]::Focused($instance.Hwnd)
}

function Convert-Logical([int]$lx, [int]$ly) {
    $instance = $script:inst['host']
    return @([int][math]::Round($lx * $instance.Sx), [int][math]::Round($ly * $instance.Sy))
}

function Click-Logical([int]$lx, [int]$ly, [string]$label) {
    $instance = $script:inst['host']
    if (-not (Focus-Client)) {
        throw "focus is not on the game window: the click ($lx,$ly) [$label] would be lost"
    }
    $client = Convert-Logical $lx $ly
    if ($client[0] -lt 0 -or $client[1] -lt 0 -or
        $client[0] -ge $instance.W -or $client[1] -ge $instance.H) {
        throw "logical ($lx,$ly) [$label] is outside the client $($instance.W)x$($instance.H)"
    }
    if (-not [Cap]::Click($instance.Hwnd, $client[0], $client[1])) {
        throw "SendInput failed for the click ($lx,$ly) [$label]"
    }
    Write-Log ("  click {0,-32} logical ({1},{2})" -f $label, $lx, $ly)
    Start-Sleep -Milliseconds 220
}

function Press-Enter([string]$label) {
    if (-not (Focus-Client)) {
        throw "focus is not on the game window: Enter [$label] would be lost"
    }
    if (-not [Cap]::PressEnter()) { throw "SendInput failed for Enter [$label]" }
    Write-Log "  Enter $label"
    Start-Sleep -Milliseconds 300
}

# Screen name of the last [in] line (menus only).
#
# The probe point alternates by one pixel: SetCursorPos to the point the cursor
# already holds emits no move, so the intro-skip click at (320,479) would make a
# repeated probe silent and the main menu would look like it never appeared.
$script:probeToggle = 0

function Probe-Screen {
    $instance = $script:inst['host']
    if (-not (Focus-Client)) { return 'no-focus' }
    Start-Sleep -Milliseconds 120
    for ($attempt = 0; $attempt -lt 2; $attempt++) {
        $before = Get-TraceLineCount '^\[in\]'
        $script:probeToggle = 1 - $script:probeToggle
        $point = Convert-Logical (320 + $script:probeToggle) (479 - $attempt)
        [Cap]::MoveCursor($instance.Hwnd, $point[0], $point[1]) | Out-Null
        Start-Sleep -Milliseconds 260
        if ((Get-TraceLineCount '^\[in\]') -gt $before) {
            $line = Get-TraceLastLine '^\[in\] screen='
            if ($line -match 'screen=(\w+)') { return $matches[1] }
            return ''
        }
    }
    return ''
}

function Wait-Screen([string[]]$names, [int]$timeoutMs = 8000) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $last = ''
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        $last = Probe-Screen
        if ($names -contains $last) { return $last }
        Start-Sleep -Milliseconds 250
    }
    return $last
}

function Expect-Screen([string[]]$names, [string]$what) {
    $screen = Wait-Screen $names 8000
    if ($names -notcontains $screen) {
        Write-Log "  WARNING after '$what': expected $($names -join '/'), traced '$screen'"
    } else {
        Write-Log "  screen after '$what': $screen"
    }
    return $screen
}

# Startup: the introduction movie is skipped with a click in the corner.
function Enter-MainMenu {
    $deadline = [DateTime]::Now.AddSeconds(40)
    while ([DateTime]::Now -lt $deadline) {
        $screen = Probe-Screen
        if ($screen -eq 'MainMenu') {
            Write-Log '  reached the main menu'
            return $true
        }
        if ($screen -eq 'Introduction') {
            Write-Log '  introduction is playing - skipping'
            Click-Logical 320 479 'skip introduction'
        } else {
            Start-Sleep -Milliseconds 600
        }
    }
    Write-Log '  WARNING: did not reach the main menu within 40 s'
    return $false
}

# --- frames ---------------------------------------------------------------
function Capture([string]$name) {
    $script:step++
    $path = Join-Path $OutDir ("{0:D2}-{1}.png" -f $script:step, $name)
    [Cap]::Shot($script:inst['host'].Hwnd, $path) | Out-Null
    $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    $nonBlack = [Cap]::CountNonBlack($path)
    Write-Log ("  frame {0}: {1} (hash {2}, {3} non-black px)" -f $script:step, $path, $hash.Substring(0, 12), $nonBlack)
    return @{ Step = $script:step; Path = $path; Hash = $hash }
}

# End Turn button rect: (390,2) 72x21 of the 640x480 chrome.
$script:endTurnRect = @{ X = 390; Y = 2; W = 72; H = 21 }
# Captions: RED 1 -> 255,0,0; GREEN 2 -> 0,255,0; released 0xA0 -> 255,251,247.
$script:releasedCaption = @{ R = 255; G = 251; B = 247 }

function Get-EndTurnLook([string]$path) {
    $instance = $script:inst['host']
    $rect = $script:endTurnRect
    $x = [int][math]::Round($rect.X * $instance.Sx)
    $y = [int][math]::Round($rect.Y * $instance.Sy)
    $w = [int][math]::Round($rect.W * $instance.Sx)
    $h = [int][math]::Round($rect.H * $instance.Sy)
    $red = [Cap]::CountColor($path, $x, $y, $w, $h, 255, 0, 0, 8)
    $green = [Cap]::CountColor($path, $x, $y, $w, $h, 0, 255, 0, 8)
    $released = [Cap]::CountColor($path, $x, $y, $w, $h,
        $script:releasedCaption.R, $script:releasedCaption.G, $script:releasedCaption.B, 6)
    return @{ Red = $red; Green = $green; Released = $released }
}

function Format-EndTurnLook($look) {
    return ("red={0} green={1} released={2}" -f $look.Red, $look.Green, $look.Released)
}

# Click on the minimap = camera centering on a world cell (112x112 minimap at
# (15,356) over a 112x112 map, hud::minimap_grid_at).
function Center-Camera([int]$gx, [int]$gy, [string]$label) {
    $mx = 15 + [math]::Min([math]::Max($gx, 0), 111)
    $my = 356 + [math]::Min([math]::Max($gy, 0), 111)
    Click-Logical $mx $my "minimap center on ($gx,$gy) $label"
    Start-Sleep -Milliseconds 250
}

# Mean cell of a team's units in a `unit-positions turn=N units=id:t:x:y:px:py`
# line. The installation frame focuses the player's base; the AI bases land where
# Ai_SetupStrategy picks them, so the harness reads them from the state instead
# of assuming the lobby's default corners.
function Get-TeamCenter([int]$team, [string]$positions) {
    if (-not $positions) { return $null }
    $m = [regex]::Match($positions, 'units=([^\r\n]*)')
    if (-not $m.Success) { return $null }
    $sumX = 0
    $sumY = 0
    $count = 0
    foreach ($unit in ($m.Groups[1].Value.Trim() -split '\s+')) {
        if (-not $unit) { continue }
        $parts = $unit -split ':'
        if ($parts.Count -lt 4) { continue }
        if ([int]$parts[1] -ne $team) { continue }
        $sumX += [int]$parts[2]
        $sumY += [int]$parts[3]
        $count++
    }
    if ($count -eq 0) { return $null }
    return @([int]($sumX / $count), [int]($sumY / $count))
}

# In-game HUD markers of the 1:1 chrome (a menu frame matches almost none).
$script:markers = @(
    @{ Name = 'Files';           X = 50;  Y = 13;  R = 243; G = 219; B = 187 },
    @{ Name = 'Preferences';     X = 119; Y = 13;  R = 183; G = 163; B = 131 },
    @{ Name = 'End Turn';        X = 426; Y = 12;  R = 223; G = 195; B = 155 },
    @{ Name = 'turn counter';    X = 498; Y = 12;  R = 243; G = 219; B = 187 },
    @{ Name = 'left panel';      X = 170; Y = 240; R = 115; G = 103; B = 83 },
    @{ Name = 'panel buttons';   X = 150; Y = 350; R = 115; G = 103; B = 83 },
    @{ Name = 'zoom slider';     X = 76;  Y = 281; R = 131; G = 115; B = 91 }
)

function Test-SessionFrame([string]$path) {
    $instance = $script:inst['host']
    $matched = 0
    try {
        $bitmap = [System.Drawing.Bitmap]::FromFile($path)
        try {
            foreach ($marker in $script:markers) {
                $x = [int][math]::Round($marker.X * $instance.Sx)
                $y = [int][math]::Round($marker.Y * $instance.Sy)
                if ($x -lt 0 -or $y -lt 0 -or $x -ge $bitmap.Width -or $y -ge $bitmap.Height) { continue }
                $color = $bitmap.GetPixel($x, $y)
                if ([math]::Abs($color.R - $marker.R) -le 8 -and
                    [math]::Abs($color.G - $marker.G) -le 8 -and
                    [math]::Abs($color.B - $marker.B) -le 8) { $matched++ }
            }
        } finally { $bitmap.Dispose() }
    } catch { return -1 }
    return $matched
}

# --- instance -------------------------------------------------------------
function Start-Client {
    $dir = Join-Path $OutDir 'host'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $instance = @{
        Name = 'host'; Proc = $null; Hwnd = [IntPtr]::Zero
        Dir = $dir; Log = (Join-Path $dir 'maxgame.log')
        Out = (Join-Path $dir 'stdout.log'); Trace = (Join-Path $dir 'trace.log')
        W = 0; H = 0; Sx = 1.0; Sy = 1.0
    }
    $script:inst['host'] = $instance

    $env:MAX_DEBUG_INPUT = '1'
    $env:MAX_LOG = 'debug'
    $env:MAXBRH_LOG_FILE = $instance.Log
    $env:RUST_BACKTRACE = '1'
    try {
        $instance.Proc = Start-Process -FilePath $exe `
            -ArgumentList @('--data-dir', $dataDir, '--scale', '1', '--no-fow') `
            -WorkingDirectory $root -RedirectStandardError $instance.Trace `
            -RedirectStandardOutput $instance.Out -PassThru
    } finally {
        Remove-Item Env:MAXBRH_LOG_FILE -ErrorAction SilentlyContinue
    }
    $instance.Hwnd = Wait-Window $instance
    Start-Sleep -Milliseconds 400
    Get-ClientGeometry $instance
    Write-Log ("  host pid={0} hwnd=0x{1:X} client={2}x{3}" -f `
        $instance.Proc.Id, $instance.Hwnd.ToInt64(), $instance.W, $instance.H)
}

function Stop-Client {
    $instance = $script:inst['host']
    if ($instance -and $instance.Proc -and -not $instance.Proc.HasExited) {
        [Cap]::Topmost($instance.Hwnd, $false) | Out-Null
        Stop-Process -Id $instance.Proc.Id -Force -ErrorAction SilentlyContinue
    }
}

function Assert-ClientAlive {
    $instance = $script:inst['host']
    $instance.Proc.Refresh()
    if ($instance.Proc.HasExited) {
        throw ("host: the client exited (exit={0})" -f $instance.Proc.ExitCode)
    }
}

# --- run -------------------------------------------------------------------
Write-Log 'net-ai: one-window network-vs-AI playtest (host + 3 computers, The Cooler)'
Write-Log "  exe:  $exe"
Write-Log "  out:  $OutDir"
Write-Log "  turns: $Turns"
Write-Log ''

Get-Process maxgame -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600

$script:exitCode = 1
$script:turnsPlayed = 0
$script:aiCloses = 0
$script:eventFailures = 0
try {
    Write-Log '== 1. launch the host =='
    Start-Client
    [Cap]::MoveTo($script:inst['host'].Hwnd, 0, 0) | Out-Null
    [Cap]::Topmost($script:inst['host'].Hwnd, $true) | Out-Null
    Start-Sleep -Milliseconds 800
    Enter-MainMenu | Out-Null
    Capture 'main-menu' | Out-Null

    Write-Log ''
    Write-Log '== 2. host: Multiplayer Game -> Host Network Game =='
    Click-Logical 485 259 'main menu: Multiplayer Game'
    Expect-Screen @('MultiplayerMenu') 'Multiplayer Game' | Out-Null
    Click-Logical 485 189 'Multiplayer Menu: Host Network Game'
    Expect-Screen @('NetworkMenu') 'Host Network Game' | Out-Null
    Start-Sleep -Milliseconds 1500
    Capture 'host-lobby' | Out-Null
    $hostLine = Get-LastLogLine 'host: ENet|host-lobby'
    Write-Log "  host lobby log: $hostLine"

    if ($TurnTime -gt 0) {
        # Lobby `Options` -> `Turn Time` row -> `Done` (packet 37): the party block
        # the match reads the human clock from.
        $timerValues = @(0, 60, 120, 180, 240, 300, 360)
        $timerIndex = [array]::IndexOf($timerValues, $TurnTime)
        if ($timerIndex -lt 0) {
            throw ("-TurnTime {0} is not a GameConfigMenu row ({1})" -f `
                $TurnTime, ($timerValues -join ', '))
        }
        Click-Logical 297 458 'Options'
        Start-Sleep -Milliseconds 500
        # `CONFIG_ITEMS[15 + index]`: the first Turn Time row is at y=105, step 15.
        $rowY = 105 + 15 * $timerIndex
        Click-Logical 267 ($rowY + 7) ("Turn Time: {0}" -f $TurnTime)
        Start-Sleep -Milliseconds 250
        Capture 'host-lobby-options' | Out-Null
        Click-Logical 568 458 'Options Done'
        Start-Sleep -Milliseconds 400
    }

    Write-Log ''
    Write-Log '== 3. map: three clicks -> The Cooler (world 3, SNOW_4) =='
    for ($i = 1; $i -le 3; $i++) {
        Click-Logical 566 247 "Map (world $i of 3)"
        Capture "host-lobby-map-$i" | Out-Null
    }

    Write-Log ''
    Write-Log '== 4. fill the three free jars with computers =='
    Click-Logical 235 195 'jar 2: computer'
    Click-Logical 102 313 'jar 3: computer'
    Click-Logical 235 313 'jar 4: computer'
    Capture 'host-lobby-3-computers' | Out-Null
    $hosting = Get-LastLogLine 'Hosting on'
    Write-Log "  lobby status: $hosting"

    Write-Log ''
    Write-Log '== 5. Start =='
    Click-Logical 568 458 'Start'
    $startLobby = Wait-LogMatch 'host-lobby: 34' 15000 'host 34'
    Write-Log "  start log: $startLobby"
    $mobilize = Wait-LogMatch 'mission-setup: mobilize' 30000 'CargoMenu'
    if (-not $mobilize) { throw 'the start phases did not begin (no mission-setup: mobilize line)' }
    Write-Log "  start phase: $mobilize"
    Capture 'mobilize-cargomenu' | Out-Null
    # The free loadout is three support units (Constructor, Engineer, Surveyor)
    # and has no attack power: a passive player loses the `survival_status`
    # check as soon as the Constructor dies. Buy four Tanks (12 credits each,
    # 48 of the 150) so the human has combat power while the harness plays the
    # observer. Row 5 of the Available list is `PURCHASE_UNITS[5]` (Tank), the
    # `Buy` button is `BUY_BUTTON` (590,386) 41x22.
    Click-Logical 530 256 'CargoMenu: select Tank'
    for ($i = 1; $i -le 4; $i++) {
        Click-Logical 610 397 "CargoMenu: buy Tank $i"
    }
    Capture 'mobilize-4-tanks' | Out-Null
    Press-Enter 'CargoMenu Done'
    $landing = Wait-LogMatch 'mission-setup: landing' 20000 'landing'
    if (-not $landing) { throw 'no landing screen after the CargoMenu' }
    Write-Log "  start phase: $landing"
    Capture 'landing-site' | Out-Null
    Press-Enter 'landing site confirm'
    $sent = Wait-LogMatch 'mission-setup: supplies sent' 30000 'supplies sent'
    if (-not $sent) { throw "no 'mission-setup: supplies sent' line after the landing" }
    Write-Log "  $sent"
    $world = Wait-LogMatch 'planet=' 40000 'generated world'
    if (-not $world) { throw 'the match did not start (no generated-world log line)' }
    Write-Log "  world: $world"
    if ($world -notmatch 'planet=TheCooler') {
        Write-Log "  WARNING: the generated planet is not TheCooler: $world"
    }
    $startUnits = Wait-LogMatch 'start_units=' 40000 'start units'
    Write-Log "  $startUnits"
    # The human clock the match installed from the party block (`ini_timer`).
    $timerLine = Wait-LogMatch 'network turn timer:' 20000 'party turn timer'
    if (-not $timerLine) {
        Write-Log '  WARNING: the match did not report the party turn timer'
        $script:eventFailures++
    } else {
        Write-Log "  $timerLine"
        if ($TurnTime -gt 0 -and $timerLine -notmatch ("timer: {0} s" -f $TurnTime)) {
            Write-Log ("  FAIL: the human turn clock is not the party Turn Time ({0} s)" -f $TurnTime)
            $script:eventFailures++
        }
    }
    Start-Sleep -Milliseconds 1000
    $first = Capture 'match-turn-1-first-frame' | Out-Null
    $firstFrame = (Join-Path $OutDir ("{0:D2}-match-turn-1-first-frame.png" -f $script:step))
    Write-Log ("  session HUD markers: {0}/7" -f (Test-SessionFrame $firstFrame))
    Write-Log ("  still running after the install: {0}" -f (-not $script:inst['host'].Proc.HasExited))

    # Two frames 200 ms apart must differ (animations + AI): the frozen-window gate.
    Start-Sleep -Milliseconds 200
    $second = Capture 'match-turn-1-second-frame' | Out-Null
    $secondFrame = (Join-Path $OutDir ("{0:D2}-match-turn-1-second-frame.png" -f $script:step))
    $animates = (Get-FileHash -LiteralPath $firstFrame -Algorithm SHA256).Hash -ne
        (Get-FileHash -LiteralPath $secondFrame -Algorithm SHA256).Hash
    Write-Log "  animation gate (frames 200 ms apart differ): $animates"

    $aiTeams = @(
        @{ Name = 'GREEN'; Team = 1 },
        @{ Name = 'BLUE';  Team = 2 },
        @{ Name = 'GRAY';  Team = 3 }
    )
    # Positions of the previous turn close: the base cells are read from the
    # simulation, not assumed (the AI picks its own landing sites).
    $lastPositions = ''

    Write-Log ''
    Write-Log '== 6. play the turns =='
    for ($turn = 1; $turn -le $Turns; $turn++) {
        Assert-ClientAlive

        # The round opens on the human RED team: `network turn: team 0 turn=N`
        # (`net/game_loop.rs`, the Turn Based team sequence RED -> GREEN -> BLUE ->
        # GRAY). Nothing may start the AI before the player presses End Turn.
        $playerTurn = Wait-LogMatch ("network turn: team 0 turn={0}" -f $turn) 30000 "player turn $turn"
        if (-not $playerTurn) {
            throw "the human turn $turn did not start (no 'network turn: team 0 turn=$turn' line)"
        }
        Write-Log "  $playerTurn"

        # Freeze gate, in-window: no computer team may begin a turn while the
        # human's turn is open. The AI turns can only follow the player's 06.
        $aiStartsBefore = Get-LogCount 'network turn: team [123] '
        Start-Sleep -Milliseconds 1500
        $aiStartsDuring = Get-LogCount 'network turn: team [123] '
        if ($aiStartsDuring -ne $aiStartsBefore) {
            Write-Log ("  FAIL turn {0}: a computer turn started during the human turn ({1} -> {2})" -f `
                $turn, $aiStartsBefore, $aiStartsDuring)
            $script:eventFailures++
        } else {
            Write-Log "  freeze gate: no computer turn started while the human turn is open"
        }

        # The player's base: the install frame already looks at the RED base on
        # turn 1; from turn 2 on the mean cell of the RED units is used.
        $playerCenter = Get-TeamCenter 0 $lastPositions
        if ($playerCenter) {
            Center-Camera $playerCenter[0] $playerCenter[1] 'player base'
        }
        $frame = Capture ("turn-{0:D2}-player-base" -f $turn)

        # One AI base per turn, rotating through GREEN/BLUE/GRAY. The cells come
        # from the previous round's `unit-positions` line, i.e. after the AI acted.
        if ($lastPositions) {
            $ai = $aiTeams[($turn - 1) % $aiTeams.Count]
            $aiCenter = Get-TeamCenter $ai.Team $lastPositions
            if ($aiCenter) {
                Center-Camera $aiCenter[0] $aiCenter[1] "$($ai.Name) base"
                $frame = Capture ("turn-{0:D2}-ai-{1}" -f $turn, $ai.Name)
            }
        }
        $look = Get-EndTurnLook $frame.Path
        Write-Log ("  End Turn before the click: {0}" -f (Format-EndTurnLook $look))

        $crcBefore = Get-LogCount 'unit-positions turn='
        # Baselines of the AI close lines, taken BEFORE the click: a line cannot
        # slip in between the click and the first wait (the round close starts at
        # the click), so every wait needs exactly one new line.
        $aiCloseBefore = @{}
        foreach ($ai in $aiTeams) {
            $aiCloseBefore[$ai.Team] = Get-LogCount ("network AI: team {0} closed" -f $ai.Team)
        }
        if ($HumanTimer -and $turn -eq 1) {
            # The human clock gate: no End Turn, the party Turn Time must close it.
            $humanTimerStart = Get-Date
            Write-Log ("  human timer gate: no End Turn; waiting for the party Turn Time ({0} s)" -f $TurnTime)
            $expired = Wait-LogMatch 'network turn timer expired' (($TurnTime + 15) * 1000) 'party turn timer expiry'
            if (-not $expired) {
                Write-Log ("  FAIL turn {0}: the party Turn Time did not close the human turn" -f $turn)
                $script:eventFailures++
            } else {
                $elapsed = ((Get-Date) - $humanTimerStart).TotalSeconds
                Write-Log ("  {0} (elapsed {1:N1} s)" -f $expired, $elapsed)
                if ($elapsed -lt ($TurnTime - 10) -or $elapsed -gt ($TurnTime + 15)) {
                    Write-Log ("  FAIL: the human clock ran {0:N1} s, the party Turn Time is {1} s" -f `
                        $elapsed, $TurnTime)
                    $script:eventFailures++
                }
            }
        } else {
            Click-Logical 426 12 'End Turn'
        }

        # After 06 the round plays the three computer teams one by one, RED's
        # order GREEN -> BLUE -> GRAY: each one starts (`network turn: team N`) and
        # closes its own turn (`network AI: team N closed its turn`). The start is
        # matched by its round number, so a line of an earlier round cannot satisfy
        # the wait.
        foreach ($ai in $aiTeams) {
            $started = Wait-LogMatch ("network turn: team {0} turn={1}" -f $ai.Team, $turn) `
                ($AiWait * 1000) "$($ai.Name) turn"
            if (-not $started) {
                Write-Log ("  WARNING turn {0}: {1} did not start its turn in {2} s" -f `
                    $turn, $ai.Name, $AiWait)
                $script:eventFailures++
                continue
            }
            $closedTurn = Wait-LogCount ("network AI: team {0} closed" -f $ai.Team) `
                ($aiCloseBefore[$ai.Team] + 1) ($AiWait * 1000) "$($ai.Name) close"
            if (-not $closedTurn) {
                Write-Log ("  WARNING turn {0}: {1} did not close its turn in {2} s" -f `
                    $turn, $ai.Name, $AiWait)
                $script:eventFailures++
            } else {
                $script:aiCloses++
                Write-Log ("  turn {0}: {1} played and closed its own turn" -f $turn, $ai.Name)
            }
        }

        $closed = Wait-LogCount 'unit-positions turn=' ($crcBefore + 1) 60000 'turn close'
        if (-not $closed) {
            Write-Log "  FAIL turn ${turn}: the round did not close within 60 s"
            Capture 'failure-turn-not-closed' | Out-Null
            throw "the round did not close (turn $turn)"
        }
        $script:turnsPlayed = $turn
        $lastPositions = Get-LastLogLine 'unit-positions turn='
        Write-Log "  $lastPositions"
        Start-Sleep -Milliseconds 400
        $after = Capture ("turn-{0:D2}-after-end-turn" -f $turn)
        $lookAfter = Get-EndTurnLook $after.Path
        Write-Log ("  End Turn after the click: {0}" -f (Format-EndTurnLook $lookAfter))

        # Turn 1 has no line before the click: show its first AI base now, with
        # the cells the AI reported at the close of the round.
        if ($turn -eq 1) {
            $ai = $aiTeams[0]
            $aiCenter = Get-TeamCenter $ai.Team $lastPositions
            if ($aiCenter) {
                Center-Camera $aiCenter[0] $aiCenter[1] "$($ai.Name) base"
                Capture ("turn-{0:D2}-ai-{1}" -f $turn, $ai.Name) | Out-Null
            }
        }
    }

    Write-Log ''
    Write-Log '== 7. result =='
    Assert-ClientAlive
    $turnsAfter = Get-LogCount 'unit-positions turn='
    $aiAfter = Get-LogCount 'network AI: team [123] closed'
    Write-Log ("  turns closed: {0} (counter lines {1})" -f $script:turnsPlayed, $turnsAfter)
    Write-Log ("  AI turn closes: {0}" -f $aiAfter)
    $positions = Get-LastLogLine 'unit-positions turn='
    Write-Log "  last unit-positions: $positions"
    $script:exitCode = 0

    if ($script:turnsPlayed -lt $Turns) {
        Write-Log ("net-ai: FAIL: only {0} of {1} turns closed" -f $script:turnsPlayed, $Turns)
        $script:exitCode = 1
    }
    if ($script:aiCloses -lt 3 * $script:turnsPlayed) {
        Write-Log ("net-ai: FAIL: {0} AI turn closes for {1} turns" -f $script:aiCloses, $script:turnsPlayed)
        $script:exitCode = 1
    }
    if ($script:eventFailures -gt 0) {
        Write-Log ("net-ai: FAIL: {0} turn event failure(s)" -f $script:eventFailures)
        $script:exitCode = 1
    }
    if (-not $animates) {
        Write-Log 'net-ai: FAIL: the match frames are identical - the window is frozen'
        $script:exitCode = 1
    }
}
catch {
    Write-Log ''
    Write-Log "net-ai: FAIL: $_"
    try { Capture 'failure-evidence' | Out-Null } catch { }
    Write-Log '--- host trace tail ---'
    ((Read-FileText $script:inst['host'].Trace) -split "`n" | Select-Object -Last 15) |
        ForEach-Object { Write-Log "  $_" }
    Write-Log '--- host log tail ---'
    ((Read-FileText $script:inst['host'].Log) -split "`n" | Select-Object -Last 20) |
        ForEach-Object { Write-Log "  $_" }
    $script:exitCode = 1
}
finally {
    if (-not $KeepProcess) { Stop-Client }
    Write-Log ''
    Write-Log "frames: $OutDir"
    Write-Log "run log: $script:logFile"
    Write-Log "game log: $OutDir\host\maxgame.log"
}
exit $script:exitCode
