# net-ui.ps1 - play a network match in the REAL UI with TWO windows (host + guest).
#
# Owner task: the network game "does something unclear" - play as BOTH players over
# the network in UI mode, taking frames at every step, and describe what is wrong.
#
# Method:
#   * two windowed clients (game-client\target\release\maxgame.exe, --scale 1) are
#     started side by side on the desktop: the host on the left, the guest on the right;
#   * every click goes through SendInput (the target window is raised/focused first,
#     a click without focus is never sent);
#   * the menu flow is the real one: host -> Multiplayer Game -> Host Network Game;
#     guest -> Multiplayer Game -> Join Network Game -> host row -> Ready; host -> Start;
#   * at every step BOTH client areas are captured into <out>\step-N-host.png and
#     <out>\step-N-join.png;
#   * each instance keeps its own log (MAXBRH_LOG_FILE) and stderr input trace
#     (MAX_DEBUG_INPUT=1), so the run.log can correlate frames with the protocol.
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 -TurnWait 15
#   powershell -NoProfile -ExecutionPolicy Bypass -File build\net-ui.ps1 -FirstChooser green
#
# Parameters:
#   -OutDir    output directory (default qa\out\net-ui)
#   -TurnWait  --turn-wait seconds passed to both clients (default 0 = the plain
#              launch, exactly what a player gets from the menu)
#   -FirstChooser  who confirms the landing site first: `red` (host) or `green`
#              (guest)
#   -KeepProcess  keep both clients running after the run (debug)
param(
    [string]$OutDir = '',
    [int]$Turns = 3,
    [int]$TurnWait = 0,
    [switch]$SkipHostPlay,
    [switch]$SkipGuestPlay,
    [switch]$KeepProcess,
    # Diagnosis (see docs/qa/network-diagnosis-2026-12-09.md): an output root
    # for the per-client frame trace/scene dump, an optional turn number and the
    # number of settled frames before the dump.
    [string]$DiagDir = '',
    [int]$DiagTurn = -1,
    [int]$SettleFrames = 90,
    [string]$Camera = '',
    [switch]$Survey,
    [switch]$KeepSelection,
    [switch]$NoFow,
    [switch]$Hd,
    [string]$Aa = '',
    [switch]$Bloom,
    [switch]$FpsStats,
    [switch]$Telemetry,
    # Unique Prometheus `instance` suffix for this run (default: the output dir name).
    [string]$RunTag = '',
    # Who confirms the landing site first: `red` (the host, team 0) or `green`
    # (the guest, team 1). The start phases must not depend on that order: the
    # owner's defect report is the green-first one.
    [ValidateSet('red', 'green')]
    [string]$FirstChooser = 'red',
    # How a client confirms its landing site: `click` - a click on the map cell (what
    # a player does), `enter` - the `Enter` key (the deterministic path). A click only
    # confirms a valid 4x4-land cell, exactly like the oracle.
    [ValidateSet('click', 'enter')]
    [string]$SiteConfirm = 'click',
    # Duration victory limit typed into the host's `Options` screen: a positive value
    # makes the match end on its own at that turn, so both clients paint the
    # victory/defeat table. `0` keeps the lobby default (50 turns).
    [int]$VictoryLimit = 0,
    # Full per-screen capture mode: every step captures BOTH real windows and
    # names them `NN-<slug>-host.png` / `NN-<slug>-join.png`; the run ends with
    # a `summary.txt` (frame order, what each window shows, exit code).
    [switch]$FullCapture,
    # Summary file name inside the output directory (default `summary.txt`).
    [string]$SummaryFile = ''
)

$ErrorActionPreference = 'Stop'
$root = 'D:\dev\max-port-debug'
$exe = Join-Path $root 'game-client\target\release\maxgame.exe'
$dataDir = Join-Path $root 'origins\max-original'
$logicalWidth = 640
$logicalHeight = 480

if (-not (Test-Path -LiteralPath $exe)) { throw "net-ui: no built client at $exe" }
if (-not (Test-Path -LiteralPath (Join-Path $dataDir 'MAX.RES'))) {
    throw "net-ui: game data missing at $dataDir\MAX.RES"
}
if (-not $OutDir) {
    $OutDir = if ($FullCapture) { Join-Path $root 'qa\out\net-ui-full' } else { Join-Path $root 'qa\out\net-ui' }
}
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
if (Test-Path -LiteralPath $OutDir) { Remove-Item -LiteralPath $OutDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$script:logFile = Join-Path $OutDir 'run.log'
$script:repoRoot = $root
# Run metadata and gate verdicts for summary.txt (net-ui-frames.ps1).
$script:runInfo = @{
    Started = (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
    Exe     = $exe
    Data    = $dataDir
    Options = ("Turns={0} TurnWait={1} VictoryLimit={2} FirstChooser={3} SiteConfirm={4} FullCapture={5} Hd={6}" -f `
        $Turns, $TurnWait, $VictoryLimit, $FirstChooser, $SiteConfirm, $FullCapture, $Hd)
}
$script:gates = [ordered]@{
    'start-phase screens'      = 'not reached'
    'landing screens'          = 'not reached'
    'landing host=guest'       = 'not reached'
    'phase liveness'           = 'not reached'
    'turn-1 observer button'   = 'not reached'
    'observer End Turn button' = 'not reached'
    'lockstep positions'       = 'not reached'
    'first-turn animation'     = 'not reached'
    'match result'             = 'not reached'
}
# The harness PID, so a stuck run (and its two clients) can be stopped as a tree.
$PID | Out-File -LiteralPath (Join-Path $OutDir 'run.pid') -Encoding ASCII
$script:step = 0
$script:inst = @{}
$script:sessionStarted = $false
$script:probeToggle = 0
# Start-phase freeze gate (step 6): `$true` while every client that waited for the
# peer's packet 12 kept drawing its window.
$script:phaseLiveness = $true
# Start-phase screen gate (step 6): `$false` when a client showed a dark frame
# where its own `CargoMenu`, landing map or wait screen must be.
$script:startScreensOk = $true
# Landing content gate (step 6): `$false` when a landing/wait frame is not the
# real start-phase picture (map colours, team marker, message window) or carries
# the in-game HUD. The per-client measurements are kept for the parity gate.
$script:landingScreensOk = $true
$script:landingParityOk = $true
$script:landingContent = @{}
# Result gate (step 10.5): `$false` when the finished match did not report the same
# winner on both clients, or a client showed no victory/defeat screen.
$script:resultOk = $true

function Write-Log([string]$text) {
    $line = "{0} {1}" -f (Get-Date -Format 'HH:mm:ss.fff'), $text
    Write-Host $line
    Add-Content -LiteralPath $script:logFile -Value $line -Encoding ASCII
}

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;

// Win32 helper of the two-window network playtest: focus, SendInput clicks/keys,
// client-area capture and the pixel probes that classify a frame.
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

    // Places the window at (x, y) without resizing it and without activating it.
    public static void MoveTo(IntPtr hwnd, int x, int y) {
        SetWindowPos(hwnd, IntPtr.Zero, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }

    // Places the CLIENT area origin at screen (x, y): the window frame border is
    // measured and subtracted, so two clients sit exactly side by side whatever
    // the DPI scaling is (the 1280x960 HD targets need every desktop point).
    public static void MoveClientTo(IntPtr hwnd, int x, int y) {
        RECT window; GetWindowRect(hwnd, out window);
        POINT origin = new POINT(); origin.x = 0; origin.y = 0;
        ClientToScreen(hwnd, ref origin);
        int borderX = origin.x - window.Left;
        int borderY = origin.y - window.Top;
        SetWindowPos(hwnd, IntPtr.Zero, x - borderX, y - borderY, 0, 0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }

    // The client area in screen coordinates: the placement check compares these,
    // not the window frames (two adjacent HD clients share only their borders).
    public static RECT ClientScreenRect(IntPtr hwnd) {
        RECT client; GetClientRect(hwnd, out client);
        POINT origin = new POINT(); origin.x = 0; origin.y = 0;
        ClientToScreen(hwnd, ref origin);
        RECT result;
        result.Left = origin.x;
        result.Top = origin.y;
        result.Right = origin.x + client.Right;
        result.Bottom = origin.y + client.Bottom;
        return result;
    }

    // Raises the window above the other non-topmost windows without touching
    // the keyboard focus or the position (HWND_TOP + SWP_NOACTIVATE/SWP_NOMOVE).
    public static void Raise(IntPtr hwnd) {
        SetWindowPos(hwnd, IntPtr.Zero, 0, 0, 0, 0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    }

    // Keeps the playtest windows above every other window (the harness GUI and the
    // console otherwise cover the right window and CopyFromScreen reads them).
    public static void Topmost(IntPtr hwnd, bool on) {
        IntPtr after = on ? (IntPtr)(-1) : (IntPtr)(-2); // HWND_TOPMOST / HWND_NOTOPMOST
        SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE);
    }

    public static bool Focused(IntPtr hwnd) { return GetForegroundWindow() == hwnd; }

    // The thread-input attachment recipe: a process without the foreground right
    // can still hand the focus to another window this way.
    public static bool TakeForeground(IntPtr hwnd) {
        ShowWindow(hwnd, 9); // SW_RESTORE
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

    // Clicks the window caption (activates the window without a client click).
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

    // LMB click at a client-area point (the caller has already checked the focus).
    public static bool Click(IntPtr hwnd, int x, int y) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        SetCursorPos(p.x, p.y);
        Thread.Sleep(120);
        INPUT[] a = new INPUT[2];
        a[0].type = 0; a[0].mi.dwFlags = LEFT_DOWN;
        a[1].type = 0; a[1].mi.dwFlags = LEFT_UP;
        return SendInput(2, a, Marshal.SizeOf(typeof(INPUT))) == 2;
    }

    // Mouse move without a button: wakes the [in] trace with the current screen name.
    public static bool MoveCursor(IntPtr hwnd, int x, int y) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        return SetCursorPos(p.x, p.y);
    }

    // A key press (down + up) in the focused window: the `Options` victory-limit
    // field takes digits/Backspace/Enter, the game-over screen takes Enter.
    public static bool PressKey(int vk) {
        INPUT[] a = new INPUT[2];
        a[0].type = 1; a[0].ki.wVk = (ushort)vk;
        a[1].type = 1; a[1].ki.wVk = (ushort)vk; a[1].ki.dwFlags = KEYUP;
        return SendInput(2, a, Marshal.SizeOf(typeof(INPUT))) == 2;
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
                            Math.Abs(bytes[i + 2] - r) <= tol) {
                            count++;
                        }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }

    // Share of non-black pixels: a black frame means the capture, not the game, failed.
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

    // Pixels of a rectangle whose brightest channel is above `threshold`.
    //
    // The start-phase screens (`CargoMenu`, the landing map) are bright pictures;
    // the dark fallback frame of the start-phase sink is RGB 12..18 everywhere, so
    // it counts zero here. That is the "black screen at the landing site" gate.
    public static int CountBright(string path, int x0, int y0, int w, int h, int threshold) {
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
                        int brightest = Math.Max(bytes[i], Math.Max(bytes[i + 1], bytes[i + 2]));
                        if (brightest > threshold) { count++; }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }

    // Distinct RGB colours of a rectangle: the content probe of the landing map.
    //
    // The real `.WRL` terrain at 4 px/cell has ~120 distinct colours in the map
    // view on both presentations; the native in-game HD frame that the host used
    // to draw instead has 71 (a uniform "unknown" blue field with its dither).
    public static int CountColours(string path, int x0, int y0, int w, int h) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                HashSet<int> colours = new HashSet<int>();
                int maxY = Math.Min(y0 + h, bmp.Height);
                int maxX = Math.Min(x0 + w, bmp.Width);
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int i = y * data.Stride + x * 4;
                        colours.Add(bytes[i] | (bytes[i + 1] << 8) | (bytes[i + 2] << 16));
                    }
                }
                return colours.Count;
            } finally { bmp.UnlockBits(data); }
        }
    }

    // Pixels of a rectangle whose brightest channel is at most `threshold`.
    //
    // The landing message window darkens the map through the palette
    // (`ResourceManager_DarkeningColorIndexTable`) and is the only near-black
    // element of the start phase: the real screen has thousands of such pixels,
    // the native in-game field that replaced it has none.
    public static int CountNearBlack(string path, int x0, int y0, int w, int h, int threshold) {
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
                        int brightest = Math.Max(bytes[i], Math.Max(bytes[i + 1], bytes[i + 2]));
                        if (brightest <= threshold) { count++; }
                    }
                }
                return count;
            } finally { bmp.UnlockBits(data); }
        }
    }
}
'@

[Cap]::DpiAware() | Out-Null

# Frame-pair capture and the run summary live in a separate helper (HR-2.2):
# dot-sourced here, so both files share this script's scope ($OutDir, $FullCapture,
# $script:inst). The helper functions are resolved at call time, after the
# per-frame probes below are defined.
. (Join-Path $PSScriptRoot 'net-ui-frames.ps1')
Initialize-CaptureLedger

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

function Get-LogMatch([string]$who, [string]$pattern) {
    $text = Read-FileText $script:inst[$who].Log
    $m = [regex]::Matches($text, $pattern)
    return $m
}

function Get-LogCount([string]$who, [string]$pattern) {
    return (Get-LogMatch $who $pattern).Count
}

function Get-LastLogLine([string]$who, [string]$pattern) {
    $text = Read-FileText $script:inst[$who].Log
    $m = [regex]::Matches($text, ($pattern + '[^\r\n]*'), 'Multiline')
    if ($m.Count -eq 0) { return '' }
    return $m[$m.Count - 1].Value
}

function Get-OutMatch([string]$who, [string]$pattern) {
    $text = Read-FileText $script:inst[$who].Out
    return [regex]::Matches($text, $pattern)
}

# The last trace LINE whose prefix matches `pattern` (the match is extended to the
# end of the line, so the callers parse the full [in]/[click] record).
function Get-TraceLastLine([string]$who, [string]$pattern) {
    $text = Read-FileText $script:inst[$who].Trace
    $m = [regex]::Matches($text, ($pattern + '[^\r\n]*'), 'Multiline')
    if ($m.Count -eq 0) { return '' }
    return $m[$m.Count - 1].Value
}

function Wait-LogMatch([string]$who, [string]$pattern, [int]$timeoutMs, [string]$what) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        $line = Get-LastLogLine $who $pattern
        if ($line) { return $line }
        Start-Sleep -Milliseconds 150
    }
    return ''
}

function Wait-LogCount([string]$who, [string]$pattern, [int]$minimum, [int]$timeoutMs, [string]$what) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        if ((Get-LogCount $who $pattern) -ge $minimum) { return $true }
        Start-Sleep -Milliseconds 150
    }
    return $false
}

function Test-OutMatch([string]$who, [string]$pattern) {
    return ((Read-FileText $script:inst[$who].Out) -match $pattern)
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

function Focus-Client([string]$who) {
    $instance = $script:inst[$who]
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

function Raise-Client([string]$who) {
    [Cap]::Raise($script:inst[$who].Hwnd) | Out-Null
}

function Convert-Logical([string]$who, [int]$lx, [int]$ly) {
    $instance = $script:inst[$who]
    return @([int][math]::Round($lx * $instance.Sx), [int][math]::Round($ly * $instance.Sy))
}

function Click-Logical([string]$who, [int]$lx, [int]$ly, [string]$label) {
    $instance = $script:inst[$who]
    if (-not (Focus-Client $who)) {
        throw "[$who] focus is not on the game window: the click ($lx,$ly) [$label] would be lost"
    }
    $client = Convert-Logical $who $lx $ly
    if ($client[0] -lt 0 -or $client[1] -lt 0 -or
        $client[0] -ge $instance.W -or $client[1] -ge $instance.H) {
        throw "[$who] logical ($lx,$ly) [$label] is outside the client $($instance.W)x$($instance.H)"
    }
    if (-not [Cap]::Click($instance.Hwnd, $client[0], $client[1])) {
        throw "[$who] SendInput failed for the click ($lx,$ly) [$label]"
    }
    Write-Log ("  [{0}] click {1,-28} logical ({2},{3})" -f $who, $label, $lx, $ly)
    # Local speed-up for the long desync regression: the game consumes input on the
    # next 60 Hz frame, so 200 ms is still several frames and keeps every click real.
    Start-Sleep -Milliseconds 200
}

# Enter in the focused game window: `CargoMenu` Done and the landing-site confirm
# (`Screen::handle_pregame`, ui/pre_game.rs: `Key::Enter`). The network start
# phases ("mission-setup") are driven with it by the two-window playtest.
function Press-Enter([string]$who, [string]$label) {
    $instance = $script:inst[$who]
    if (-not (Focus-Client $who)) {
        throw "[$who] focus is not on the game window: Enter [$label] would be lost"
    }
    if (-not [Cap]::PressEnter()) {
        throw "[$who] SendInput failed for Enter [$label]"
    }
    Write-Log ("  [{0}] Enter {1}" -f $who, $label)
    Start-Sleep -Milliseconds 250
}

# A key in the focused game window. Virtual-key codes: 0x08 Backspace, 0x0D Enter,
# 0x30..0x39 the digits (`Options` limit field, `GameConfigMenu::UpdateTextEdit`).
function Press-Key([string]$who, [int]$vk, [string]$label) {
    $instance = $script:inst[$who]
    if (-not (Focus-Client $who)) {
        throw ("[{0}] focus is not on the game window: key 0x{1:X2} [{2}] would be lost" -f $who, $vk, $label)
    }
    if (-not [Cap]::PressKey($vk)) {
        throw ("[{0}] SendInput failed for key 0x{1:X2} [{2}]" -f $who, $vk, $label)
    }
    Write-Log ("  [{0}] key 0x{1:X2} {2}" -f $who, $vk, $label)
    Start-Sleep -Milliseconds 200
}

# Screen name of the last [in] line (menus only: the session sink prints no [in]).
#
# The probe needs a FRESH line: the [in] line prints the screen before the event is
# handled, so a stale line would report the old screen after a transition. The probe
# point alternates by one pixel (SetCursorPos to the current point emits no move) and
# a silent first move is retried once.
function Get-TraceLineCount([string]$who, [string]$pattern) {
    $text = Read-FileText $script:inst[$who].Trace
    return ([regex]::Matches($text, $pattern, 'Multiline')).Count
}

function Probe-Screen([string]$who) {
    $instance = $script:inst[$who]
    if (-not (Focus-Client $who)) { return 'no-focus' }
    Start-Sleep -Milliseconds 120
    for ($attempt = 0; $attempt -lt 2; $attempt++) {
        $before = Get-TraceLineCount $who '^\[in\]'
        $script:probeToggle = 1 - $script:probeToggle
        $point = Convert-Logical $who (320 + $script:probeToggle) (479 - $attempt)
        [Cap]::MoveCursor($instance.Hwnd, $point[0], $point[1]) | Out-Null
        Start-Sleep -Milliseconds 260
        if ((Get-TraceLineCount $who '^\[in\]') -gt $before) {
            $line = Get-TraceLastLine $who '^\[in\] screen='
            if ($line -match 'screen=(\w+)') { return $matches[1] }
            return ''
        }
    }
    return ''
}

function Wait-Screen([string]$who, [string[]]$names, [int]$timeoutMs = 8000) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $last = ''
    while ($watch.ElapsedMilliseconds -lt $timeoutMs) {
        $last = Probe-Screen $who
        if ($names -contains $last) { return $last }
        Start-Sleep -Milliseconds 250
    }
    return $last
}

# Waits for a menu screen; a timeout is logged, not fatal (the frames are the evidence).
function Expect-Screen([string]$who, [string[]]$names, [string]$what) {
    $screen = Wait-Screen $who $names 8000
    if ($names -notcontains $screen) {
        Write-Log "  WARNING [$who] after '$what': expected screen $($names -join '/'), traced '$screen'"
    } else {
        Write-Log "  [$who] screen after '$what': $screen"
    }
    return $screen
}

# --- window placement ------------------------------------------------------
# SDL centres a new window on the monitor, so both clients start at the same
# point and the second one covers the first. The windows are placed side by side
# only after they are up; the move is verified and repeated because the first
# present after the show may still reset the position.
function Place-Windows {
    $hostInstance = $script:inst['host']
    $joinInstance = $script:inst['join']
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        if ($Hd) {
            # Two 1280x960 HD clients exactly fill a 2560-point desktop: the CLIENT
            # areas are placed at 0 and at the host's client width. The window
            # frames then share only their borders, which is why the overlap check
            # below compares client rectangles, not window rectangles.
            [Cap]::MoveClientTo($hostInstance.Hwnd, 0, 0) | Out-Null
            [Cap]::MoveClientTo($joinInstance.Hwnd, $hostInstance.W, 0) | Out-Null
        } else {
            [Cap]::MoveTo($hostInstance.Hwnd, 0, 0) | Out-Null
            [Cap]::MoveTo($joinInstance.Hwnd, 680, 0) | Out-Null
        }
        [Cap]::Topmost($hostInstance.Hwnd, $true) | Out-Null
        [Cap]::Topmost($joinInstance.Hwnd, $true) | Out-Null
        Start-Sleep -Milliseconds 500
        $hostRect = [Cap]::ClientScreenRect($hostInstance.Hwnd)
        $joinRect = [Cap]::ClientScreenRect($joinInstance.Hwnd)
        $overlap = ($hostRect.Left -lt $joinRect.Right -and $joinRect.Left -lt $hostRect.Right)
        if (-not $overlap) {
            Write-Log ("  windows placed: host client at ({0},{1})-({2},{3}), guest client at ({4},{5})-({6},{7})" -f `
                $hostRect.Left, $hostRect.Top, $hostRect.Right, $hostRect.Bottom,
                $joinRect.Left, $joinRect.Top, $joinRect.Right, $joinRect.Bottom)
            return
        }
        Write-Log ("  placement attempt {0}: client areas still overlap (host {1}..{2}, guest {3}..{4}); retry" -f `
            $attempt, $hostRect.Left, $hostRect.Right, $joinRect.Left, $joinRect.Right)
    }
    Write-Log '  WARNING: the two windows may still overlap; the captures can show the other client'
}

function Get-FrameHash([string]$who) {
    # The probe frame stays outside the output directory: it is a comparison
    # artefact, not one of the captured screens.
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) 'net-ui-probe-frame.png'
    [Cap]::Shot($script:inst[$who].Hwnd, $tmp)
    return (Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash
}

# A menu click the player would make: retried while the expected change did not
# happen (still on the old screen, or the frame did not change at all).
function Click-Menu([string]$who, [int]$lx, [int]$ly, [string]$label,
    [string[]]$rejectScreens, [switch]$NeedFrameChange) {
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $before = ''
        if ($NeedFrameChange) { $before = Get-FrameHash $who }
        Click-Logical $who $lx $ly $label
        Start-Sleep -Milliseconds 700
        $screen = Probe-Screen $who
        $ok = $true
        if ($rejectScreens -and ($rejectScreens -contains $screen)) {
            Write-Log "  [$who] '$label' left the screen at '$screen' (attempt $attempt); retry"
            $ok = $false
        }
        if ($NeedFrameChange -and $before) {
            $after = Get-FrameHash $who
            if ($before -eq $after) {
                Write-Log "  [$who] '$label' changed no pixel (attempt $attempt); retry"
                $ok = $false
            }
        }
        if ($ok) {
            Write-Log "  [$who] '$label': screen now '$screen'"
            return $true
        }
    }
    Write-Log "  WARNING [$who] '$label' did not take effect after 3 attempts"
    return $false
}

# Startup: the client opens the Introduction movie (INTROFLC) and waits; a click in
# the bottom corner skips it, exactly like the player does. Any click on the main
# menu at that point lands on the copyright line, so a repeated click is harmless.
function Enter-MainMenu([string]$who) {
    $deadline = [DateTime]::Now.AddSeconds(35)
    while ([DateTime]::Now -lt $deadline) {
        $screen = Probe-Screen $who
        if ($screen -eq 'MainMenu') {
            Write-Log "  [$who] reached the main menu"
            return $true
        }
        if ($screen -eq 'Introduction') {
            Write-Log "  [$who] introduction is playing - skipping"
            Click-Logical $who 320 479 'skip introduction'
            Start-Sleep -Milliseconds 700
        } else {
            Start-Sleep -Milliseconds 600
        }
    }
    Write-Log "  WARNING [$who] did not reach the main menu within 35 s"
    return $false
}

# --- frames ---------------------------------------------------------------
# End Turn button rect: (390,2) 72x21 of the 640x480 chrome.
$script:endTurnRect = @{ X = 390; Y = 2; W = 72; H = 21 }
# Caption colours of the pressed button: `FontColor(team + 1, ...)` from the
# FRAMEPIC palette (`game_manager.cpp:7860-7883`): RED 1 -> 255,0,0; GREEN 2 ->
# 0,255,0. The released caption is the usual 0xA0 -> 255,251,247.
$script:teamCaption = @{
    1 = @{ Name = 'RED';   R = 255; G = 0; B = 0 };
    2 = @{ Name = 'GREEN'; R = 0; G = 255; B = 0 }
}
$script:releasedCaption = @{ R = 255; G = 251; B = 247 }

# Counts of the End Turn caption colours inside the button rect of a frame.
function Get-EndTurnLook([string]$who, [string]$path) {
    $instance = $script:inst[$who]
    $rect = $script:endTurnRect
    $x = [int][math]::Round($rect.X * $instance.Sx)
    $y = [int][math]::Round($rect.Y * $instance.Sy)
    $w = [int][math]::Round($rect.W * $instance.Sx)
    $h = [int][math]::Round($rect.H * $instance.Sy)
    $red = [Cap]::CountColor($path, $x, $y, $w, $h, 255, 0, 0, 8)
    $green = [Cap]::CountColor($path, $x, $y, $w, $h, 0, 255, 0, 8)
    $released = [Cap]::CountColor($path, $x, $y, $w, $h, 255, 251, 247, 6)
    return @{ Red = $red; Green = $green; Released = $released }
}

function Format-EndTurnLook($look) {
    return ("red={0} green={1} released={2}" -f $look.Red, $look.Green, $look.Released)
}

# One numbered step: captures BOTH client areas (the helper `Capture-Pair` in
# net-ui-frames.ps1) and records what each window showed for summary.txt. The
# record is left in `$script:lastFrame`; a caller that needs it reads that.
function Capture-Step([string]$label, [string]$slug = '', [string]$hostDesc = '', [string]$joinDesc = '') {
    Capture-Pair -Slug $(if ($slug) { $slug } else { 'screen' }) -Label $label `
        -HostDesc $hostDesc -JoinDesc $joinDesc
}

# --- start-phase screens ---------------------------------------------------
# Map viewport of the landing screen (`MAIN_MAP`: 448x448 at 185,23 of the
# 640x480 frame) - the same rectangle `Invoke-UnitMove` uses for the map.
$script:mapView = @{ X = 180; Y = 18; W = 448; H = 448 }
# A real start-phase picture (CargoMenu or the landing map) has tens of thousands
# of bright pixels in that view; the dark fallback frame of the start-phase sink
# has none (RGB 12..18, brightest channel 18).
$script:startScreenBrightMin = 20000

# Gate: a start-phase screen the player is offered (or the wait screen after the
# confirmation) must be a drawn picture, not the sink's dark fallback frame.
# The pair record carries one bright count per window; each client is gated on
# its own frame.
function Assert-StartScreen($frame, [string]$who, [string]$what) {
    $bright = if ($who -eq 'host') { $frame.HostBright } else { $frame.JoinBright }
    if ($bright -lt $script:startScreenBrightMin) {
        $script:startScreensOk = $false
        Write-Log ("  START-SCREEN GATE FAIL [{0}] {1}: {2} bright px (step-{3}: a black start-phase window)" -f `
            $who, $what, $bright, $frame.Step)
    } else {
        Write-Log ("  start screen [{0}] {1}: {2} bright px -> PASS" -f $who, $what, $bright)
    }
}

# --- landing content gate --------------------------------------------------
# The bug class: the host HD landing screen drew the native in-game frame (a
# uniform blue "unknown" field with the HUD) instead of the 1:1 landing picture.
# A bright-pixel gate cannot see that - the native frame is bright - so the
# landing/wait frames are checked for their actual content, in the map view of
# the client area (the same code works for 1:1 and HD captures):
#   * map colours: ~120 on the real `.WRL` terrain (1:1 and HD), 71 on the
#     native in-game field;
#   * team marker: 16 px at 1:1, 48-64 px at S=2, 0 when the landing screen was
#     not drawn;
#   * message window: 5 238 near-black px at 1:1, 20 952 at S=2, 0 in the defect.
$script:landingMapColoursMin = 100
$script:landingMarkerMin = 8
$script:landingDarkMin = 200

# Team marker colours of `MARKER_COLORS` (render.rs): RED, GREEN, BLUE, GRAY.
$script:teamMarkers = @{
    0 = @{ Name = 'RED';   R = 224; G = 48;  B = 48 }
    1 = @{ Name = 'GREEN'; R = 48;  G = 192; B = 72 }
    2 = @{ Name = 'BLUE';  R = 64;  G = 112; B = 224 }
    3 = @{ Name = 'GRAY';  R = 192; G = 192; B = 192 }
}

# The local team of a client: the start-phase log names it
# (`mission-setup: landing (team N, local=N)`), the default lobby is host RED and
# guest GREEN.
function Get-LocalTeam([string]$who) {
    $line = Get-LastLogLine $who 'mission-setup: landing \(team \d+'
    if ($line -match 'landing \(team (\d+)') { return [int]$matches[1] }
    return $(if ($who -eq 'host') { 0 } else { 1 })
}

# Measures the three content probes of one landing frame. The regions are the
# logical 640x480 rectangles scaled by the client geometry (`Sx`/`Sy`).
function Measure-LandingContent([string]$path, $instance, [int]$team) {
    $view = $script:mapView
    $x = [int][math]::Round($view.X * $instance.Sx)
    $y = [int][math]::Round($view.Y * $instance.Sy)
    $w = [int][math]::Round($view.W * $instance.Sx)
    $h = [int][math]::Round($view.H * $instance.Sy)
    $colour = $script:teamMarkers[$team]
    if (-not $colour) { $colour = $script:teamMarkers[3] }
    # The message window sits at the top-left of the map area: `MAIN_MAP` +0,+10,
    # 250x48 logical px covers both the one-line and the two-line wait box.
    $darkX = [int][math]::Round(180 * $instance.Sx)
    $darkY = [int][math]::Round(28 * $instance.Sy)
    $darkW = [int][math]::Round(250 * $instance.Sx)
    $darkH = [int][math]::Round(48 * $instance.Sy)
    return @{
        Team       = $team
        Colours    = [Cap]::CountColours($path, $x, $y, $w, $h)
        Marker     = [Cap]::CountColor($path, $x, $y, $w, $h, $colour.R, $colour.G, $colour.B, 8)
        Dark       = [Cap]::CountNearBlack($path, $darkX, $darkY, $darkW, $darkH, 24)
        MarkerName = $colour.Name
    }
}

# Gate: the landing and wait frames of both clients must be the real start-phase
# picture - terrain map (not a solid field), the selecting team's site marker and
# the dark message window - and must carry no in-game HUD. The measurement is
# remembered per client and stage (`kind`: `landing`/`wait`) for the parity gate.
#
# "No HUD" is the painted End Turn caption: the in-game HUD fills the button with
# `team + 1` (pressed) or the released white, while every start-phase screen only
# has the bare FRAMEPIC chrome (whose base colours match a few of the seven HUD
# marker probes by accident, so the probe count is logged but not gated).
function Assert-LandingContent($frame, [string]$who, [string]$what, [string]$kind) {
    $path = if ($who -eq 'host') { $frame.HostPath } else { $frame.JoinPath }
    $markers = if ($who -eq 'host') { $frame.HostMarkers } else { $frame.JoinMarkers }
    $look = if ($who -eq 'host') { $frame.HostLook } else { $frame.JoinLook }
    $team = Get-LocalTeam $who
    $content = Measure-LandingContent $path $script:inst[$who] $team
    $content.Markers = $markers
    $content.Look = $look
    $content.Path = $path
    $content.Step = $frame.Step
    $content.Kind = $kind
    $script:landingContent["$who-$kind"] = $content

    $fail = New-Object System.Collections.ArrayList
    if ($content.Colours -lt $script:landingMapColoursMin) {
        [void]$fail.Add(("map colours {0} < {1} (solid field)" -f $content.Colours, $script:landingMapColoursMin))
    }
    if ($content.Marker -lt $script:landingMarkerMin) {
        [void]$fail.Add(("team marker {0} < {1} px ({2})" -f $content.Marker, $script:landingMarkerMin, $content.MarkerName))
    }
    if ($content.Dark -lt $script:landingDarkMin) {
        [void]$fail.Add(("message window {0} < {1} near-black px" -f $content.Dark, $script:landingDarkMin))
    }
    if ($look.Released -ne 0 -or $look.Red -ne 0 -or $look.Green -ne 0) {
        [void]$fail.Add(("in-game HUD: End Turn caption red={0} green={1} released={2}" -f `
            $look.Red, $look.Green, $look.Released))
    }

    if ($fail.Count -gt 0) {
        $script:landingScreensOk = $false
        Write-Log ("  LANDING GATE FAIL [{0}] {1} (step-{2}): {3}" -f `
            $who, $what, $frame.Step, ($fail -join '; '))
    } else {
        Write-Log ("  landing [{0}] {1}: map colours {2}, {3} marker {4} px, message {5} px, HUD End Turn red={6} green={7} released={8} -> PASS" -f `
            $who, $what, $content.Colours, $content.MarkerName, $content.Marker, $content.Dark,
            $look.Red, $look.Green, $look.Released)
    }
}

# Parity gate: the host and the guest must see the same start-phase screen (the
# task's "host HD landing = guest HD landing"). The two windows show their own
# terrain and their own team marker, so the gate compares the three content
# probes plus "no HUD" and requires every probe to pass on both sides.
function Assert-LandingParity {
    # The landing-site frames of both clients: the wait frames carry the extra
    # two-line box and are gated separately, but the parity is the actual screen
    # the player chose the site on.
    $hostContent = $script:landingContent['host-landing']
    $joinContent = $script:landingContent['join-landing']
    if (-not $hostContent -or -not $joinContent) {
        $script:landingParityOk = $false
        Write-Log '  LANDING PARITY GATE FAIL: a client has no landing-site frame'
        return
    }
    $hostHud = ($hostContent.Look.Released -ne 0 -or $hostContent.Look.Red -ne 0 -or
        $hostContent.Look.Green -ne 0)
    $joinHud = ($joinContent.Look.Released -ne 0 -or $joinContent.Look.Red -ne 0 -or
        $joinContent.Look.Green -ne 0)
    $ok = ($hostContent.Colours -ge $script:landingMapColoursMin) -and
        ($joinContent.Colours -ge $script:landingMapColoursMin) -and
        ($hostContent.Marker -ge $script:landingMarkerMin) -and
        ($joinContent.Marker -ge $script:landingMarkerMin) -and
        ($hostContent.Dark -ge $script:landingDarkMin) -and
        ($joinContent.Dark -ge $script:landingDarkMin) -and
        (-not $hostHud) -and (-not $joinHud)
    if (-not $ok) { $script:landingParityOk = $false }
    Write-Log ("  landing parity: host (map {0}, {1} marker {2} px, message {3} px, HUD released={4}) vs guest (map {5}, {6} marker {7} px, message {8} px, HUD released={9}) -> {10}" -f `
        $hostContent.Colours, $hostContent.MarkerName, $hostContent.Marker, $hostContent.Dark, $hostContent.Look.Released,
        $joinContent.Colours, $joinContent.MarkerName, $joinContent.Marker, $joinContent.Dark, $joinContent.Look.Released,
        $(if ($ok) { 'PASS (host landing = guest landing)' } else { 'FAIL' }))
}

# Buys one unit on the CargoMenu the way a player does: selects the first row of
# the "Available" list and presses `Buy` (cargomenu.cpp layout: the list rows are
# 32 px from y = 80 in 482..605; the Buy button is 590,386 41x22). A purchase the
# treasury cannot pay for changes nothing, like the oracle; the frame is captured
# either way, so the purchase attempt stays visible.
function Invoke-CargoPurchase([string]$who) {
    $before = Get-FrameHash $who
    Click-Logical $who 540 96 'CargoMenu: first available unit row'
    Click-Logical $who 610 397 'CargoMenu: Buy'
    Start-Sleep -Milliseconds 400
    $after = Get-FrameHash $who
    Write-Log ("  [{0}] cargo purchase: frame changed = {1}" -f $who, $(if ($before -ne $after) { 'yes' } else { 'no' }))
}

# Drives one client from its CargoMenu to the confirmed landing site.
#
# The player buys the loadout on `CargoMenu` (`Enter` = Done, `ui/pre_game.rs`
# `Screen::handle_pregame`) and then confirms the landing point on the map. The
# landing map of a click is the same `commit_landing` the `Enter` confirm runs, so
# the deterministic key drives the phase; the screen itself is captured and gated
# before the confirmation, so "the client was never offered the site" fails here.
# `$slugPrefix` names the stage frames (`host-cargo-menu`, `join-landing-site`);
# `$peerDesc` describes the other window, whose client is still on its CargoMenu
# (first chooser) or already on the wait screen (second chooser).
function Invoke-LandingScreen([string]$who, [string]$slugPrefix, [string]$peerDesc) {
    $stage = Get-LastLogLine $who 'mission-setup: (mobilize|landing|finished)'
    if ($stage -match 'mission-setup: mobilize') {
        Invoke-CargoPurchase $who
        $cargoHost = if ($who -eq 'host') {
            'CargoMenu (CARGOPIC) on the host: Available/Purchased lists, stats, gold bar, Buy/Done'
        } else { $peerDesc }
        $cargoJoin = if ($who -eq 'join') {
            'CargoMenu (CARGOPIC) on the guest: Available/Purchased lists, stats, gold bar, Buy/Done'
        } else { $peerDesc }
        Capture-Pair -Slug "$slugPrefix-cargo-menu" `
            -Label "[$who] CargoMenu with the pre-landing purchase" `
            -HostDesc $cargoHost -JoinDesc $cargoJoin
        $cargo = $script:lastFrame
        Assert-StartScreen $cargo $who 'CargoMenu'
        Press-Enter $who 'CargoMenu Done'
        $stage = Wait-LogMatch $who 'mission-setup: landing' 20000 "landing ($who)"
        if (-not $stage) { throw "[$who] no landing screen after the CargoMenu" }
        Write-Log "  [$who] start phase: $stage"
    }

    # A zero-credit lobby has no CargoMenu (`Mobilization::needed`): the phase plan
    # goes straight to the landing site, and that screen is gated below as well.
    Start-Sleep -Milliseconds 400
    $landingHost = if ($who -eq 'host') {
        'landing-site map on the host: "Select starting location." over the world map'
    } else { $peerDesc }
    $landingJoin = if ($who -eq 'join') {
        'landing-site map on the guest: "Select starting location." over the world map'
    } else { $peerDesc }
    Capture-Pair -Slug "$slugPrefix-landing-site" `
        -Label "[$who] landing-site selection (the client's own map)" `
        -HostDesc $landingHost -JoinDesc $landingJoin
    $landing = $script:lastFrame
    Assert-StartScreen $landing $who 'landing site'
    Assert-LandingContent $landing $who 'landing site' 'landing'
    Confirm-Site $who

    $sent = Wait-LogMatch $who 'mission-setup: supplies sent' 30000 "supplies sent ($who)"
    if (-not $sent) { throw "[$who] no 'mission-setup: supplies sent' line after the landing" }
    Write-Log "  [$who] $sent"
}

# The landing-site confirm of one client: a map click (the player's action) or `Enter`.
#
# A click confirms only a valid 4x4-land cell (`LandingScreen::click`): an invalid one
# just moves the point, exactly like the oracle, so the scan walks candidate cells
# until the client logs its packet 12. The team start cells are `START_POSITIONS`
# (22,22 / 88,88 / 88,22 / 22,88); the map center and the rings around it cover land
# when a start cell is water.
function Confirm-Site([string]$who) {
    if ($SiteConfirm -eq 'enter') {
        Press-Enter $who 'landing site confirm'
        return
    }

    $team = 0
    $line = Get-LastLogLine $who 'mission-setup: landing \(team \d+'
    if ($line -match 'landing \(team (\d+)') { $team = [int]$matches[1] }

    $starts = @{ 0 = @(22, 22); 1 = @(88, 88); 2 = @(88, 22); 3 = @(22, 88) }
    $start = $starts[$team]
    $cells = New-Object System.Collections.ArrayList
    [void]$cells.Add(@($start[0], $start[1]))
    [void]$cells.Add(@(56, 56))
    foreach ($radius in @(8, 16, 24)) {
        for ($step = 0; $step -lt 16; $step++) {
            $dx = [int][math]::Round($radius * [math]::Cos($step * [math]::PI / 8))
            $dy = [int][math]::Round($radius * [math]::Sin($step * [math]::PI / 8))
            [void]$cells.Add(@((56 + $dx), (56 + $dy)))
        }
    }

    $before = Get-LogCount $who 'mission-setup: supplies sent'
    foreach ($cell in $cells) {
        $gx = [math]::Min([math]::Max($cell[0], 0), 111)
        $gy = [math]::Min([math]::Max($cell[1], 0), 111)
        # Grid cell → frame pixel (`LANDING_CELL` = 4 px, `LANDING_AREA` = MAIN_MAP).
        $lx = 180 + $gx * 4 + 2
        $ly = 18 + $gy * 4 + 2

        Click-Logical $who $lx $ly "landing map click ($gx,$gy)"
        if ((Get-LogCount $who 'mission-setup: supplies sent') -gt $before) {
            Write-Log "  [$who] the map click confirmed cell ($gx,$gy)"
            return
        }
    }

    throw "[$who] no map cell confirmed the landing site (clicked $($cells.Count) cells)"
}

# --- lockstep positions ----------------------------------------------------
# Every turn close logs `unit-positions turn=N units=<id>:<team>:<x>:<y>:<px>:<py> ...`
# on both clients (`net/game_loop.rs::log_round_positions`). The cells of every unit
# must be identical on the host and the guest: that is the lockstep position parity.
function Read-Positions([string]$who) {
    $text = Read-FileText $script:inst[$who].Log
    $map = @{}
    foreach ($match in [regex]::Matches($text, 'unit-positions turn=(\d+) units=([^\r\n]*)')) {
        $turn = [int]$match.Groups[1].Value
        $cells = @{}
        foreach ($unit in ($match.Groups[2].Value.Trim() -split '\s+')) {
            if (-not $unit) { continue }
            $parts = $unit -split ':'
            if ($parts.Count -lt 4) { continue }
            $cells[$parts[0]] = @{
                Team = $parts[1]
                Cell = "$($parts[2]),$($parts[3])"
                Pixel = if ($parts.Count -ge 6) { "$($parts[4]),$($parts[5])" } else { '' }
            }
        }
        $map[$turn] = $cells
    }
    return $map
}

function Compare-Positions {
    $hostPositions = Read-Positions 'host'
    $joinPositions = Read-Positions 'join'
    $common = @($hostPositions.Keys | Where-Object { $joinPositions.ContainsKey($_) } | Sort-Object)
    $mismatches = @()
    foreach ($turn in $common) {
        $hostCells = $hostPositions[$turn]
        $joinCells = $joinPositions[$turn]
        $ids = @($hostCells.Keys + $joinCells.Keys | Sort-Object -Unique)
        foreach ($id in $ids) {
            $hostCell = if ($hostCells.ContainsKey($id)) { $hostCells[$id] } else { $null }
            $joinCell = if ($joinCells.ContainsKey($id)) { $joinCells[$id] } else { $null }
            if (-not $hostCell -or -not $joinCell) {
                $mismatches += "turn $turn unit $id missing on $(if ($hostCell) { 'join' } else { 'host' })"
                continue
            }
            if ($hostCell.Cell -ne $joinCell.Cell) {
                $mismatches += ("turn {0} unit {1} host={2} join={3}" -f `
                    $turn, $id, $hostCell.Cell, $joinCell.Cell)
            }
        }
    }
    return @{ Turns = $common; Mismatches = $mismatches }
}

# The landing site a client confirmed: `mission-setup: supplies sent (team N,
# 5 units, gold ..., site gx,gy)`. The match units are placed around that site,
# not around the team start cell, so the play loop centers on it.
function Get-LandingSite([string]$who) {
    $line = Get-LastLogLine $who 'mission-setup: supplies sent'
    if ($line -match 'site (\d+),(\d+)') { return @([int]$matches[1], [int]$matches[2]) }
    return $null
}


# In-game HUD pixels of the 1:1 chrome (same markers as build\capture-ingame.ps1).
# Six of the seven must match; a menu frame matches almost none.
$script:markers = @(
    @{ Name = 'Files';           X = 50;  Y = 13;  R = 243; G = 219; B = 187 },
    @{ Name = 'Preferences';     X = 119; Y = 13;  R = 183; G = 163; B = 131 },
    @{ Name = 'End Turn';        X = 426; Y = 12;  R = 223; G = 195; B = 155 },
    @{ Name = 'turn counter';    X = 498; Y = 12;  R = 243; G = 219; B = 187 },
    @{ Name = 'left panel';      X = 170; Y = 240; R = 115; G = 103; B = 83 },
    @{ Name = 'panel buttons';   X = 150; Y = 350; R = 115; G = 103; B = 83 },
    @{ Name = 'zoom slider';     X = 76;  Y = 281; R = 131; G = 115; B = 91 }
)

function Test-SessionFrame([string]$path, $instance) {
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
                    [math]::Abs($color.B - $marker.B) -le 8) {
                    $matched++
                }
            }
        } finally { $bitmap.Dispose() }
    } catch { return -1 }
    return $matched
}

function Test-FrameSize([string]$path, $instance) {
    try {
        $image = [System.Drawing.Image]::FromFile($path)
        $w = $image.Width
        $h = $image.Height
        $image.Dispose()
        return ($w -eq $instance.W -and $h -eq $instance.H)
    } catch { return $false }
}

# --- instances -------------------------------------------------------------
function Start-Client([string]$who) {
    $dir = Join-Path $OutDir $who
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $instance = @{
        Name = $who; Proc = $null; Hwnd = [IntPtr]::Zero
        Dir = $dir; Log = (Join-Path $dir 'maxgame.log')
        Out = (Join-Path $dir 'stdout.log'); Trace = (Join-Path $dir 'trace.log')
        W = 0; H = 0; Sx = 1.0; Sy = 1.0
    }
    $script:inst[$who] = $instance

    $arguments = @('--data-dir', $dataDir)
    if ($Hd) {
        # The exact 1280x960 target: `--hd` alone picks a window scale for the
        # desktop, and at S=2 that opens a 2560x1920 window - too large for the
        # two-window playtest. The standard target fixes the window to
        # 1280x960 points with the S=2 frame, so both clients fit side by side.
        $arguments += @('--resolution', '1280x960')
    } else {
        $arguments += @('--scale', '1')
    }
    if ($TurnWait -gt 0) { $arguments += @('--turn-wait', "$TurnWait") }
    if ($NoFow) { $arguments += '--no-fow' }
    if ($Aa) { $arguments += @('--aa', $Aa) }
    if ($Bloom) { $arguments += @('--bloom', 'on') }
    if ($FpsStats) { $arguments += '--fps' }
    if ($Telemetry) {
        $arguments += @('--debug-trace', '--metrics-endpoint', '7070')
        # Split the two clients in Prometheus: the OTLP receiver keeps the
        # resource attributes as labels, so one instance id per process. The run
        # tag makes a series unique across runs: Prometheus otherwise keeps the
        # previous process value under the same label and the counter jumps.
        $tag = if ($RunTag) { $RunTag } else { Split-Path -Leaf $OutDir }
        $env:OTEL_RESOURCE_ATTRIBUTES = "service.instance.id=$who-$tag"
    }

    $env:MAX_DEBUG_INPUT = '1'
    $env:MAX_LOG = 'debug'
    # `-FpsStats` also enables the network frame probe (`net/perf.rs`): the
    # session log then gets a `NETPROF:` line every 300 frames with the
    # pump/tick/render/present/send breakdown and the measured fps of the match.
    if ($FpsStats) { $env:MAX_NET_PROFILE = '1' }
    $env:MAXBRH_LOG_FILE = $instance.Log
    $env:RUST_BACKTRACE = '1'
    if ($DiagDir) {
        $diagRoot = if ([System.IO.Path]::IsPathRooted($DiagDir)) {
            $DiagDir
        } else {
            Join-Path $root $DiagDir
        }
        $diagClientDir = Join-Path ([System.IO.Path]::GetFullPath($diagRoot)) $who
        New-Item -ItemType Directory -Force -Path $diagClientDir | Out-Null
        $env:MAXBRH_DIAG_DIR = $diagClientDir
        $env:MAXBRH_DIAG_ROLE = $who
        $env:MAXBRH_DIAG_FRAME_TRACE = '1'
        $env:MAXBRH_DIAG_SETTLE_FRAMES = "$SettleFrames"
        if ($DiagTurn -ge 0) { $env:MAXBRH_DIAG_DUMP_TURN = "$DiagTurn" }
        if ($Camera) { $env:MAXBRH_DIAG_CAMERA = $Camera }
        if (-not $KeepSelection) { $env:MAXBRH_DIAG_CLEAR_SELECTION = '1' }
        if ($Survey) {
            $env:MAXBRH_DIAG_SURVEY = '1'
            $env:MAXBRH_DIAG_MAXSURVEY = '1'
        }
    }
    try {
        $instance.Proc = Start-Process -FilePath $exe -ArgumentList $arguments `
            -WorkingDirectory $root -RedirectStandardError $instance.Trace `
            -RedirectStandardOutput $instance.Out -PassThru
    } finally {
        Remove-Item Env:MAXBRH_LOG_FILE -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_DIR -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_ROLE -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_FRAME_TRACE -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_SETTLE_FRAMES -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_DUMP_TURN -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_CAMERA -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_CLEAR_SELECTION -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_SURVEY -ErrorAction SilentlyContinue
        Remove-Item Env:MAXBRH_DIAG_MAXSURVEY -ErrorAction SilentlyContinue
        Remove-Item Env:OTEL_RESOURCE_ATTRIBUTES -ErrorAction SilentlyContinue
    }
    $instance.Hwnd = Wait-Window $instance
    Start-Sleep -Milliseconds 400
    Get-ClientGeometry $instance
    Write-Log ("  [{0}] pid={1} hwnd=0x{2:X} client={3}x{4}" -f `
        $who, $instance.Proc.Id, $instance.Hwnd.ToInt64(), $instance.W, $instance.H)
}

# A live session is over when the client prints its report (the guest's
# "network:" line) or the match loop logs the end-of-game check (the host's UI
# match returns to the menu without the headless "host-game:" line).
function Test-SessionOver([string]$who) {
    if (Test-OutMatch $who '(?m)^network:') { return $true }
    if ((Get-LogCount $who 'check_end_game_conditions') -gt 0) { return $true }
    return $false
}

# --- match helpers ---------------------------------------------------------
# Click on the minimap = camera centering on a world cell (1:1: 112x112 minimap
# at (15,356) over a 112x112 map, hud::minimap_grid_at).
function Center-Camera([string]$who, [int]$gx, [int]$gy) {
    $mx = 15 + [math]::Min([math]::Max($gx, 0), 111)
    $my = 356 + [math]::Min([math]::Max($gy, 0), 111)
    Click-Logical $who $mx $my "minimap center on ($gx,$gy)"
    Start-Sleep -Milliseconds 250
}

function Read-ClickGrid([string]$who) {
    $line = Get-TraceLastLine $who '^\[click\] map='
    if ($line -match 'grid=\((-?\d+),(-?\d+)\)') { return @([int]$matches[1], [int]$matches[2]) }
    return $null
}

function Read-LastOrder([string]$who) {
    $text = Read-FileText $script:inst[$who].Trace
    $m = [regex]::Matches($text, '^\[order\][^\r\n]*', 'Multiline')
    if ($m.Count -eq 0) { return '' }
    return $m[$m.Count - 1].Value
}

# Number of [order] lines - the mark a click sequence starts from.
function Get-OrderCount([string]$who) {
    $text = Read-FileText $script:inst[$who].Trace
    return ([regex]::Matches($text, '^\[order\]', 'Multiline')).Count
}

function Get-CrcTurns([string]$who) {
    return (Get-LogCount $who 'CRC 0x[0-9A-F]+')
}

# Finds an own unit near the team start, selects it and gives it a move order.
# Evidence: the [click] trace (units_at), the [order] trace (selected id / result).
function Invoke-UnitMove([string]$who, [int]$teamStartX, [int]$teamStartY) {
    $result = @{ Found = $false; Moved = $false; SelectedId = ''; Detail = '' }
    Center-Camera $who $teamStartX $teamStartY
    Click-Logical $who 404 242 'map centre (calibration)'
    Start-Sleep -Milliseconds 250
    $centre = Read-ClickGrid $who
    if (-not $centre) {
        $result.Detail = 'no [click] trace line after the calibration click'
        Write-Log "  [$who] $($result.Detail)"
        return $result
    }
    Write-Log ("  [{0}] map centre is grid ({1},{2})" -f $who, $centre[0], $centre[1])

    # Scale: click 64 px right and compare the grid (zoom 1 => 1 cell = 64 px).
    Click-Logical $who 468 242 'map centre +64 (calibration)'
    Start-Sleep -Milliseconds 200
    $right = Read-ClickGrid $who
    $cellPx = 64.0
    if ($right -and ($right[0] -ne $centre[0])) {
        $cellPx = 64.0 / [double]($right[0] - $centre[0])
    }
    Write-Log ("  [{0}] one cell = {1} px" -f $who, $cellPx)
    if ($cellPx -lt 8 -or $cellPx -gt 256) { $cellPx = 64.0 }

    $offsets = @(
        @(0, 0), @(1, 0), @(-1, 0), @(0, 1), @(0, -1),
        @(1, 1), @(-1, -1), @(1, -1), @(-1, 1),
        @(2, 0), @(-2, 0), @(0, 2), @(0, -2),
        @(2, 1), @(2, -1), @(-2, 1), @(-2, -1),
        @(1, 2), @(-1, 2), @(1, -2), @(-1, -2),
        @(3, 0), @(-3, 0), @(0, 3), @(0, -3)
    )
    foreach ($offset in $offsets) {
        if (Test-SessionOver $who) { $result.Detail = 'the session ended during the scan'; return $result }
        $lx = [int][math]::Round(404 + $offset[0] * $cellPx)
        $ly = [int][math]::Round(242 + $offset[1] * $cellPx)
        if ($lx -lt 185 -or $lx -gt 623 -or $ly -lt 23 -or $ly -gt 461) { continue }
        Click-Logical $who $lx $ly "scan cell offset ($($offset[0]),$($offset[1]))"
        $clickLine = Get-TraceLastLine $who '^\[click\] map='
        if ($clickLine -and $clickLine -match 'units_at=(\d+)') {
            if ([int]$matches[1] -le 0) { continue }
        } else { continue }
        # Something stands on the cell: try an order two cells to the left
        # (own unit -> move; enemy -> "enemy-selected"; own unit but blocked ->
        # "cannot-move", which still proves the selection).
        $before = Get-OrderCount $who
        $destX = [int][math]::Round($lx - 2 * $cellPx)
        $destY = $ly
        Click-Logical $who $destX $destY 'move order (2 cells left)'
        Start-Sleep -Milliseconds 250
        $order = Read-LastOrder $who
        $hasNew = (Get-OrderCount $who) -gt $before
        if ($hasNew) {
            Write-Log "  [$who] order trace: $order"
            if ($order -match 'result=enemy-selected') { continue }
            if ($order -match 'result=move') {
                $result.Found = $true
                if ($order -match 'selected=(\d+)') { $result.SelectedId = $matches[1] }
                $result.Moved = $true
                $result.Detail = $order
                break
            }
            if ($order -match 'selected=(\d+)') {
                $result.Found = $true
                $result.SelectedId = $matches[1]
                $result.Detail = $order
            }
            if ($order -match 'result=cannot-move' -and $result.Found) {
                # The unit is selected but this cell is not reachable (or the unit
                # is a building). Try the other three cell neighbours.
                $moved = $false
                foreach ($dir in @(@(0, 1), @(0, -1), @(1, 0), @(-1, 0),
                        @(1, 1), @(-1, 1), @(1, -1), @(-1, -1))) {
                    $dx = [int][math]::Round($lx + $dir[0] * $cellPx)
                    $dy = [int][math]::Round($ly + $dir[1] * $cellPx)
                    $beforeDir = Get-OrderCount $who
                    Click-Logical $who $dx $dy "move 1 cell ($($dir[0]),$($dir[1]))"
                    Start-Sleep -Milliseconds 200
                    $dirOrder = Read-LastOrder $who
                    if ((Get-OrderCount $who) -le $beforeDir) { continue }
                    Write-Log "  [$who] order trace: $dirOrder"
                    if ($dirOrder -match 'result=move') {
                        $result.Moved = $true
                        $result.Detail = $dirOrder
                        if ($dirOrder -match 'selected=(\d+)') { $result.SelectedId = $matches[1] }
                        $moved = $true
                        break
                    }
                    if ($dirOrder -match 'result=cannot-move') { continue }
                    # A different unit was selected (or an enemy): stop this unit's
                    # attempts and go back to the scan.
                    break
                }
                if ($moved) { break }
            }
        }
    }
    return $result
}

# --- run -------------------------------------------------------------------
Write-Log "net-ui: two-window live network playtest"
Write-Log "  exe:   $exe"
Write-Log "  data:  $dataDir"
Write-Log "  out:   $OutDir"
Write-Log "  turn-wait: $TurnWait"
Write-Log "  first chooser: $FirstChooser"
Write-Log ""

Get-Process maxgame -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 600

$script:exitCode = 1
$script:report = @()
try {
    Write-Log '== 1. launch host and guest =='
    Start-Client 'host'
    Start-Client 'join'
    Start-Sleep -Milliseconds 1200

    # SDL centres both windows at the same point: place them side by side (and on
    # top) BEFORE any click, otherwise a click on a covered window is delivered to
    # whatever window is above it.
    Place-Windows
    foreach ($who in @('host', 'join')) {
        Enter-MainMenu $who | Out-Null
    }
    Capture-Step 'both clients on the main menu' 'main-menu' `
        'main menu (title art, menu buttons, copyright line)' `
        'main menu (title art, menu buttons, copyright line)'

    Write-Log ''
    Write-Log '== 2. host: Multiplayer Game -> Host Network Game =='
    Click-Menu 'host' 485 259 'main menu: Multiplayer Game' -rejectScreens @('MainMenu') | Out-Null
    Capture-Step 'host on the Multiplayer Menu' 'host-multiplayer-menu' `
        'Multiplayer menu (Host Network Game / Join Network Game / back)' `
        'main menu (the guest has not opened Multiplayer yet)'
    Click-Menu 'host' 485 189 'Multiplayer Menu: Host Network Game' -NeedFrameChange | Out-Null
    Start-Sleep -Milliseconds 2000
    Capture-Step 'host on the Multiplayer Setup Menu (live host lobby)' 'host-lobby' `
        'Host Network Game lobby: party settings, four team jars, chat, Options/Cancel/Start' `
        'main menu (the guest has not joined yet)'
    $hostLine = Get-LastLogLine 'host' 'host|Host|UDP|lobby|Lobby'
    Write-Log "  host lobby log: $hostLine"

    # The clan emblem button opens `ClanSelectMenu` (`networkmenu.cpp:388-393`):
    # eight clan cards, Random/Cancel/?/Done; Done commits the pick to the party.
    Write-Log ''
    Write-Log '== 2a. host: clan emblem (ClanSelectMenu) from the party lobby =='
    $beforeClan = Get-FrameHash 'host'
    Click-Logical 'host' 253 67 'party lobby: clan emblem button'
    Start-Sleep -Milliseconds 600
    # Pick the `Musashi` card (second row, first column) before `Done`, so the run
    # covers the real clan flow: the highlighted card, then the emblem and the
    # clan name in the lobby roster.
    Click-Logical 'host' 91 237 'ClanSelectMenu: Musashi card'
    Start-Sleep -Milliseconds 300
    Capture-Step 'host: clan selection screen (ClanSelectMenu)' 'host-clan-select' `
        'ClanSelectMenu: eight clan cards (emblem, description, bonuses), Random/Cancel/?/Done; Musashi highlighted' `
        'main menu (the guest has not joined yet)'
    $afterClan = Get-FrameHash 'host'
    if ($beforeClan -eq $afterClan) { Write-Log '  WARNING: the clan button changed no pixel on the host' }
    Click-Logical 'host' 568 458 'ClanSelectMenu: Done'
    Start-Sleep -Milliseconds 500
    Capture-Step 'host back in the party lobby after the clan pick' 'host-lobby-after-clan' `
        'Host Network Game lobby with the Musashi emblem on the clan button and the clan name in the roster' `
        'main menu (the guest has not joined yet)'

    # A short match ends on its own: the host types the Duration victory limit into
    # the party `Options` (`GameConfigMenu`, `networkmenu/options.rs` — the field is
    # `CONFIG_ITEMS[67]` at 447,370 60x20). `Done` (`OPTIONS_DONE` 514,438 109x40)
    # accepts the typed value and commits the block to the live lobby (packet 37)
    # before the guest reads it; `Enter` over the field only accepts the text and
    # keeps the screen open (`ui/network.rs`). The limit is set before the guest
    # joins, so both clients start with the same `ini_victory_*`.
    if ($VictoryLimit -gt 0) {
        Write-Log ''
        Write-Log "== 2b. host: victory limit $VictoryLimit in the party options =="
        Click-Logical 'host' 297 458 'Multiplayer Setup Menu: Options'
        Start-Sleep -Milliseconds 600
        Capture-Step 'host: party options screen' 'host-options' `
            'party Options (GameConfigMenu): game configuration items, duration/victory limit field, Done' `
            'main menu (the guest has not joined yet)'
        Click-Logical 'host' 477 380 'Options: Duration victory limit field'
        Start-Sleep -Milliseconds 250
        # The field starts with the lobby value ("50"): clear it, then type the limit.
        for ($i = 0; $i -lt 5; $i++) { Press-Key 'host' 0x08 'Options: clear limit' }
        foreach ($digit in "$VictoryLimit".ToCharArray()) {
            Press-Key 'host' ([int][char]$digit) "Options: type '$digit'"
        }
        Click-Logical 'host' 568 458 'Options: Done (apply the limit)'
        Start-Sleep -Milliseconds 700
        Capture-Step "host: lobby with the $VictoryLimit-turn victory limit" 'host-lobby-options' `
            "Host Network Game lobby: Options committed, the ${VictoryLimit}-turn limit is in the party block" `
            'main menu (the guest has not joined yet)'
    }

    Write-Log ''
    Write-Log '== 3. guest: Multiplayer Game -> Join Network Game (host list) =='
    Click-Menu 'join' 485 259 'main menu: Multiplayer Game' -rejectScreens @('MainMenu') | Out-Null
    Capture-Step 'guest on the Multiplayer Menu' 'join-multiplayer-menu' `
        'Host Network Game lobby (live, listening)' `
        'Multiplayer menu on the guest (Join Network Game)'
    Click-Menu 'join' 485 224 'Multiplayer Menu: Join Network Game' -NeedFrameChange | Out-Null
    Start-Sleep -Milliseconds 2000
    Capture-Step 'guest on the join list (packet-28 discovery)' 'join-host-list' `
        'Host Network Game lobby (live host, listening)' `
        'Join Network Game host list (rows from the 3 s packet-28/29/30 discovery)'

    Write-Log ''
    Write-Log '== 4. guest: click the host row, then Ready =='
    # The row is a packet-28/29/30 round: the form changes only when a host was
    # found and answered. An unchanged frame means the list was empty - the
    # discovery refresh repeats every 3 s, so the click is retried.
    $joined = $false
    for ($attempt = 1; $attempt -le 3 -and -not $joined; $attempt++) {
        $before = Get-FrameHash 'join'
        Click-Logical 'join' 460 38 'join list: first host row'
        $probeLog = Wait-LogMatch 'join' 'probe:' 6000 'guest probe'
        Start-Sleep -Milliseconds 800
        $after = Get-FrameHash 'join'
        if ($before -ne $after -or $probeLog) {
            $joined = $true
            Write-Log "  guest join list answered (attempt $attempt): $probeLog"
        } else {
            Write-Log "  guest join list unchanged (attempt $attempt): no host row yet, waiting for the 3 s discovery refresh"
            Start-Sleep -Milliseconds 3500
        }
    }
    Capture-Step 'guest after the host-row click (packet 29/30 probe)' 'join-probe' `
        'Host Network Game lobby: the host answered the probe, the guest jar is in the party' `
        'joined party on the guest: the host row opened the party and its team jars'
    $probeLine = Get-LastLogLine 'join' 'probe|29|30'
    Write-Log "  guest probe log: $probeLine"

    # `EventReady` (client_state = 2) sends packet 35 and enters `run_lobby`, which
    # prints "36/35 (..., READY)" at once and then waits for the host's 32. The
    # "05 ack" line only appears after the host presses Start - it is not a
    # readiness signal.
    $readyAccepted = $false
    for ($attempt = 1; $attempt -le 3 -and -not $readyAccepted; $attempt++) {
        Click-Logical 'join' 568 458 'Ready'
        $readyLog = Wait-LogMatch 'join' 'READY' 6000 'guest ready'
        if ($readyLog) {
            $readyAccepted = $true
            Write-Log "  guest lobby log: $readyLog"
        } else {
            Write-Log "  guest Ready not accepted (attempt $attempt): no READY line in the guest log"
            Click-Logical 'join' 460 38 'join list: first host row (retry)'
            Start-Sleep -Milliseconds 2500
        }
    }
    Capture-Step 'guest after Ready (run_lobby / warming up)' 'join-ready' `
        'Host Network Game lobby: the guest jar shows READY, Start is enabled' `
        'joined party after Ready (waiting for the host Start)'
    if (-not $readyAccepted) { Write-Log '  WARNING: the guest never entered run_lobby' }

    Write-Log ''
    Write-Log '== 5. host: wait for the guest READY, then Start =='
    $readyLine = Wait-LogMatch 'host' '35 .*ready=true' 10000 'host ready'
    if (-not $readyLine) {
        $readyLine = Get-LastLogLine 'host' '35 '
    }
    Write-Log "  host roster log: $readyLine"
    Capture-Step 'host roster before Start' 'host-roster' `
        'Host Network Game lobby: full roster, the guest READY, Start enabled' `
        'joined party, waiting for the host Start'
    Click-Logical 'host' 568 458 'Start'
    Start-Sleep -Milliseconds 1500
    Capture-Step 'host after Start' 'host-after-start' `
        'host after Start: the CargoMenu of the start phase (Purchase Menu, loadout lists)' `
        'guest after Start: the CargoMenu of the start phase (Purchase Menu, loadout lists)'
    $hostStart = Wait-LogMatch 'host' '34 start|34 ' 15000 'host start'
    Write-Log "  host start log: $hostStart"

    Write-Log ''
    Write-Log '== 6. start phases: mobilization (CargoMenu) and landing site =='
    # The network start phases run after packet 34 and before the world exists
    # (`net/landing.rs`): each client buys its pre-landing loadout and selects its
    # landing point, then sends packet 12 and waits for the peer's. The stage is
    # logged once per screen ("mission-setup: mobilize/landing"), so the keys go to
    # the right screen.
    #
    # The order of the two clients is a user choice, not a protocol step: the owner
    # buys on both windows, and WHOEVER confirms the landing site first must keep
    # seeing it while the other one is still choosing. `-FirstChooser green` is the
    # owner's report: after the green click its window went black and the red one was
    # never offered the site.
    #
    # Screen gate: every screen a client is offered (CargoMenu, landing map) and the
    # wait screen after its own confirmation must be a drawn picture; the dark
    # fallback frame of the start-phase sink fails the step (Assert-StartScreen).
    #
    # Freeze gate: a client that confirmed its own site waits for the peer's packet
    # 12 in the same loop, and that loop draws (one "mission-setup: waiting" line per
    # second) and polls the transport. A client that stops drawing there freezes on
    # the landing screen until the peer confirms - the "everything hung at the
    # landing site" report. The wait of the first chooser is real: the second client
    # is still on its CargoMenu.
    $firstPlayer = if ($FirstChooser -eq 'green') { 'join' } else { 'host' }
    $secondPlayer = if ($firstPlayer -eq 'host') { 'join' } else { 'host' }
    Write-Log ("  order: {0} chooses first ({1}), then {2}" -f `
        $firstPlayer, $(if ($firstPlayer -eq 'join') { 'GREEN' } else { 'RED' }), $secondPlayer)

    # Both clients buy first: the owner's repro has both CargoMenu windows open
    # before anybody picks a site.
    foreach ($who in @('host', 'join')) {
        $stage = Wait-LogMatch $who 'mission-setup: (mobilize|landing|finished)' 30000 "start phase ($who)"
        if (-not $stage) { throw "[$who] the start phases did not begin (no 'mission-setup:' line)" }
        Write-Log "  [$who] start phase: $stage"
    }
    Capture-Step 'both clients in their start phase (loadouts)' 'start-phase-loadouts' `
        'CargoMenu of the host (RED): Available list with prices, Purchased list, stats, gold bar' `
        'CargoMenu of the guest (GREEN): Available list with prices, Purchased list, stats, gold bar'

    # 6a. The first chooser: its own screens, then the wait for the peer.
    Invoke-LandingScreen $firstPlayer $firstPlayer 'CargoMenu on the other client (still choosing its loadout)'

    # The wait screen of the client that confirmed first: the peer is still on its
    # CargoMenu, so this frame is the "phase keeps drawing" evidence - and the
    # "black screen after the landing click" defect if it is the dark fallback.
    # The liveness line is written once per second, so two lines mean the phase has
    # been drawing (and polling) for at least a second.
    $alive = Wait-LogCount $firstPlayer 'mission-setup: waiting for packet 12' 2 8000 'phase liveness'
    $waitHostDesc = if ($firstPlayer -eq 'host') {
        'wait screen on the host: "Waiting for remote player to select starting location..."'
    } else {
        'start phase on the host: the guest is choosing its landing site'
    }
    $waitJoinDesc = if ($firstPlayer -eq 'join') {
        'wait screen on the guest: "Waiting for remote player to select starting location..."'
    } else {
        'start phase on the guest: still on its CargoMenu while the host chooses'
    }
    Capture-Pair -Slug "$firstPlayer-wait-screen" `
        -Label "[$firstPlayer] wait screen while the peer is still choosing" `
        -HostDesc $waitHostDesc -JoinDesc $waitJoinDesc
    $waitFrame = $script:lastFrame
    Assert-StartScreen $waitFrame $firstPlayer 'wait screen'
    Assert-LandingContent $waitFrame $firstPlayer 'wait screen' 'wait'
    $script:phaseLiveness = $script:phaseLiveness -and $alive
    if ($alive) {
        Write-Log "  [$firstPlayer] $(Get-LastLogLine $firstPlayer 'mission-setup: waiting for packet 12')"
        Write-Log "  [$firstPlayer] phase liveness: the window kept drawing while the peer's packet 12 was pending"
    } else {
        Write-Log "  [$firstPlayer] phase liveness: FAIL - no start-phase frame while the peer's packet 12 was pending (frozen window)"
    }

    # 6b. The second chooser: it must get its OWN landing screen, independent of
    # the peer's packet 12 that is already in.
    Invoke-LandingScreen $secondPlayer $secondPlayer 'wait screen on the host: "Waiting for remote player to select starting location..."'
    # Both clients have now shown their landing picture: the host's must be the
    # same start-phase screen as the guest's (map, marker, message, no HUD).
    Assert-LandingParity

    foreach ($who in @('host', 'join')) {
        if ((Get-LogCount $who 'mission-setup: supplies sent') -eq 0) {
            throw "[$who] no 'mission-setup: supplies sent' line after the start phases"
        }
    }
    Write-Log '  start phases: both clients sent their landing supplies'
    Capture-Step 'start phases complete (both supplies sent)' 'start-phase-complete' `
        'the world appears on the host: match map drawn, HUD panels still coming up' `
        'the world appears on the guest: match map drawn, HUD panels still coming up'

    Write-Log ''
    Write-Log '== 7. both: enter the match =='
    $hostWorld = Wait-LogMatch 'host' 'start_units=' 40000 'host world'
    $joinWorld = Wait-LogMatch 'join' 'start_units=' 40000 'join world'
    Write-Log "  host world: $hostWorld"
    Write-Log "  join world: $joinWorld"
    if (-not $hostWorld -or -not $joinWorld) {
        throw 'the match did not start on both clients (no generated-world log line)'
    }
    $script:sessionStarted = $true
    Start-Sleep -Milliseconds 500
    Capture-Step 'both in the match (first frame)' 'match-turn-1' `
        'in-match HUD, turn 1: the host (RED) is the acting team of the round' `
        'in-match HUD, turn 1: the guest (GREEN) observes the host turn'
    $firstFrame = $script:lastFrame
    $firstHostFrame = $firstFrame.HostPath
    $secondHostFrame = ''

    # Turn 1 observer gate: the host (RED) is the first playing team of the round,
    # so the guest's End Turn button must be pressed with the RED caption while the
    # guest's own GREEN caption is absent. Before the fix every client painted its
    # own released button on turn 1 (the "all buttons released" defect).
    $firstTurnObserverOk = ($firstFrame.JoinLook.Red -gt 20) -and `
        ($firstFrame.JoinLook.Green -eq 0) -and ($firstFrame.JoinLook.Released -eq 0)
    Write-Log ("  turn 1 observer gate: guest button red={0} green={1} released={2} -> {3}" -f `
        $firstFrame.JoinLook.Red, $firstFrame.JoinLook.Green, $firstFrame.JoinLook.Released, `
        $(if ($firstTurnObserverOk) { 'PASS' } else { 'FAIL' }))

    # A time series of the first two seconds: the turn counter/CRC count shows
    # whether the match waits for the players or races on by itself.
    for ($i = 1; $i -le 8; $i++) {
        Start-Sleep -Milliseconds 250
        if ((Test-SessionOver 'host') -and (Test-SessionOver 'join')) {
            Write-Log "  both sessions ended before burst frame $i"
            break
        }
        Capture-Step "match, +$([int]($i * 250)) ms after the first frame" "match-burst-$i" `
            "in-match HUD (host), +$([int]($i * 250)) ms after the first frame" `
            "in-match HUD (guest), +$([int]($i * 250)) ms after the first frame"
        $burst = $script:lastFrame
        if (-not $secondHostFrame) { $secondHostFrame = $burst.HostPath }
    }
    Write-Log ("  turns closed so far: host={0} join={1}" -f (Get-CrcTurns 'host'), (Get-CrcTurns 'join'))
    Write-Log ("  host session over: {0}; join session over: {1}" -f (Test-SessionOver 'host'), (Test-SessionOver 'join'))

    # The palette is anchored to the turn but keeps running on the local frame
    # clock, and the sprite clocks always run: two frames 250 ms apart must not be
    # byte-identical. A frozen match window (the P1-4 regression) fails here.
    $animationsPlay = $false
    if ((Test-Path -LiteralPath $secondHostFrame) -and (Test-Path -LiteralPath $firstHostFrame)) {
        $firstHash = (Get-FileHash -LiteralPath $firstHostFrame -Algorithm SHA256).Hash
        $secondHash = (Get-FileHash -LiteralPath $secondHostFrame -Algorithm SHA256).Hash
        $animationsPlay = $firstHash -ne $secondHash
    }
    Write-Log ("  first-turn animation: frames differ = {0}" -f $(if ($animationsPlay) { 'yes' } else { 'no' }))

    # --- play the match ----------------------------------------------------
    $teamStart = @(@(20, 20), @(90, 20), @(20, 90), @(90, 90))
    $hostTeam = 0
    $joinTeam = 1
    # The guest's jar is the host roster's packet-35 slot (0-based).
    $slotLine = Get-LastLogLine 'host' '35 node=\d+\D+\d+ ready=true'
    if ($slotLine -and $slotLine -match '35 node=\d+\D+(\d+) ready=true') {
        $slot = [int]$matches[1]
        if ($slot -ge 0 -and $slot -le 3) { $joinTeam = $slot }
        Write-Log "  guest jar from the host roster: slot $slot (team start $($teamStart[$joinTeam][0]),$($teamStart[$joinTeam][1]))"
    }
    # The units are placed around the landing site the player clicked, not around
    # the team start cell: center each client's play loop on its own site.
    $hostSite = Get-LandingSite 'host'
    if ($hostSite) { $teamStart[$hostTeam] = $hostSite }
    $joinSite = Get-LandingSite 'join'
    if ($joinSite) { $teamStart[$joinTeam] = $joinSite }
    Write-Log ("  landing sites: host=({0},{1}) guest=({2},{3})" -f `
        $teamStart[$hostTeam][0], $teamStart[$hostTeam][1], $teamStart[$joinTeam][0], $teamStart[$joinTeam][1])

    # A Turn Based round plays its teams one after another, RED -> GREEN
    # (`GameManager_TeamTurnTurnBased`): the host (RED) opens the round, then the
    # guest (GREEN). While a team plays, the other client is the observer; its End
    # Turn button must be pressed with the acting team's colour
    # (`game_manager.cpp:3977-3983`: `CopyDown(R_ENDT_D + ActiveTurnTeam)`;
    # `:7860-7883`: the caption is baked per team).
    $observerChecks = @()
    $hostTeamTurn = [int]$hostTeam
    $joinTeamTurn = [int]$joinTeam
    for ($turn = 1; $turn -le $Turns; $turn++) {
        if ((Test-SessionOver 'host') -and (Test-SessionOver 'join')) { break }

        # The round closes when every team has played, 06/52/54/45 complete: count
        # the CRC-45 lines BEFORE the host opens the round.
        $hostBefore = Get-CrcTurns 'host'
        $joinBefore = Get-CrcTurns 'join'

        # --- the host's team opens the round ---------------------------------
        Write-Log ''
        Write-Log "== 8.$turn. host (RED) plays turn $turn =="
        $redTurn = Wait-LogMatch 'host' ("network turn: team {0} turn={1}" -f $hostTeamTurn, $turn) 30000 'host turn'
        if (-not $redTurn) {
            throw "the host's turn $turn did not start (no 'network turn: team $hostTeamTurn turn=$turn' line)"
        }
        Write-Log "  $redTurn"
        $joinRedTurn = Wait-LogMatch 'join' ("network turn: team {0} turn={1}" -f $hostTeamTurn, $turn) 15000 'host turn on the guest'
        if (-not $joinRedTurn) {
            Write-Log "  WARNING: the guest did not log the host's turn start"
        }

        # The guest observes the host's open turn: pressed in RED.
        Start-Sleep -Milliseconds 300
        Capture-Step "guest observes the host turn $turn" "turn-$turn-observe-red" `
            "host (RED) turn ${turn}: own turn, released End Turn" `
            "guest (GREEN) observes the host (RED) turn ${turn} (End Turn pressed in RED)"
        $observingRed = $script:lastFrame
        $observerChecks += @{ Turn = $turn; Look = $observingRed.JoinLook; Acting = $hostTeamTurn; Observer = 'join' }

        if ($SkipHostPlay) {
            Write-Log '  host play skipped by -SkipHostPlay'
        } elseif (-not (Test-SessionOver 'host')) {
            $move = Invoke-UnitMove 'host' $teamStart[$hostTeam][0] $teamStart[$hostTeam][1]
            Write-Log ("  host select: found={0} moved={1} id={2} detail={3}" -f `
                $move.Found, $move.Moved, $move.SelectedId, $move.Detail)
            $moveText = if ($move.Moved) {
                "unit $($move.SelectedId) selected, move order given"
            } elseif ($move.Found) {
                "unit $($move.SelectedId) selected (the destination was not reachable)"
            } else {
                'map clicks after the selection scan: no own unit at the scanned cells'
            }
            Capture-Step "host turn $turn after select/move (guest observing)" "turn-$turn-host-select" `
                "host (RED) turn ${turn}: $moveText" `
                "guest (GREEN) window: observing the host (RED) turn ${turn}"
        }
        if (-not (Test-SessionOver 'host')) {
            Click-Logical 'host' 426 12 'End Turn'
            Start-Sleep -Milliseconds 500
            Capture-Step "host turn $turn after End Turn" "turn-$turn-host-end" `
                "host (RED) closed turn ${turn}" `
                "guest (GREEN) turn ${turn} opens"
        }

        # --- the guest's team follows in the same round ----------------------
        Write-Log ''
        Write-Log "== 8.$turn. guest (GREEN) plays turn $turn =="
        $greenTurn = Wait-LogMatch 'join' ("network turn: team {0} turn={1}" -f $joinTeamTurn, $turn) 30000 'guest turn'
        if (-not $greenTurn) {
            Write-Log "  WARNING: the guest's turn $turn did not start (no 'network turn: team $joinTeamTurn turn=$turn' line)"
        } else {
            Write-Log "  $greenTurn"
        }

        # The host observes the guest's open turn: pressed in GREEN.
        Start-Sleep -Milliseconds 300
        Capture-Step "host observes the guest turn $turn" "turn-$turn-observe-green" `
            "host (RED) observes the guest (GREEN) turn ${turn} (End Turn pressed in GREEN)" `
            "guest (GREEN) turn ${turn}: own turn, released End Turn"
        $observingGreen = $script:lastFrame
        $observerChecks += @{ Turn = $turn; Look = $observingGreen.HostLook; Acting = $joinTeamTurn; Observer = 'host' }

        if (-not (Test-SessionOver 'join')) {
            if ($SkipGuestPlay) {
                Write-Log '  guest play skipped by -SkipGuestPlay'
            } else {
                $moveJoin = Invoke-UnitMove 'join' $teamStart[$joinTeam][0] $teamStart[$joinTeam][1]
                Write-Log ("  guest select: found={0} moved={1} id={2} detail={3}" -f `
                    $moveJoin.Found, $moveJoin.Moved, $moveJoin.SelectedId, $moveJoin.Detail)
                $moveJoinText = if ($moveJoin.Moved) {
                    "unit $($moveJoin.SelectedId) selected, move order given"
                } elseif ($moveJoin.Found) {
                    "unit $($moveJoin.SelectedId) selected (the destination was not reachable)"
                } else {
                    'map clicks after the selection scan: no own unit at the scanned cells'
                }
                Capture-Step "guest turn $turn after select/move" "turn-$turn-guest-select" `
                    "host (RED) window: observing the guest (GREEN) turn ${turn}" `
                    "guest (GREEN) turn ${turn}: $moveJoinText"
            }
            Click-Logical 'join' 426 12 'End Turn'
            Start-Sleep -Milliseconds 500
            Capture-Step "guest turn $turn after End Turn" "turn-$turn-guest-end" `
                "host (RED) turn ${turn} closes after the guest" `
                "guest turn ${turn} closed"
        }

        $advancedHost = Wait-LogCount 'host' 'CRC 0x[0-9A-F]+' ($hostBefore + 1) 30000 'host turn'
        $advancedJoin = Wait-LogCount 'join' 'CRC 0x[0-9A-F]+' ($joinBefore + 1) 30000 'join turn'
        Write-Log ("  round $turn closed: host={0} join={1} (CRC lines host={2} join={3})" -f `
            $advancedHost, $advancedJoin, (Get-CrcTurns 'host'), (Get-CrcTurns 'join'))
        if ((Test-SessionOver 'host') -and (Test-SessionOver 'join')) { break }
    }

    # --- gate: the observer's button shows the acting team ---------------------
    Write-Log ''
    Write-Log '== 9. observer End Turn button =='
    # The host is RED (team 0) and the guest GREEN (team 1) in the default lobby;
    # the pressed caption of the acting team is `team + 1` in the FRAMEPIC palette.
    # Each check names the acting team and the client that observed it.
    $observerPressed = 0
    foreach ($check in $observerChecks) {
        $look = $check.Look
        $acting = [int]$check.Acting
        $ownTeam = if ($check.Observer -eq 'host') { [int]$hostTeam } else { [int]$joinTeam }
        $pressed = if ($acting -eq 0) { $look.Red } else { $look.Green }
        $ownPressed = if ($ownTeam -eq 0) { $look.Red } else { $look.Green }
        $ok = ($pressed -gt 20) -and ($look.Released -eq 0) -and ($ownPressed -eq 0)
        if ($ok) { $observerPressed++ }
        Write-Log ("  turn {0} ({1} observes team {2}): acting caption {3} px, own-team {4} px, released {5} px -> {6}" -f `
            $check.Turn, $check.Observer, $acting, $pressed, $ownPressed, $look.Released, $(if ($ok) { 'PASS' } else { 'FAIL' }))
    }
    if ($observerChecks.Count -eq 0) {
        Write-Log '  WARNING: no observer frame was captured'
    }

    # --- gate: the lockstep positions of the two clients -----------------------
    Write-Log ''
    Write-Log '== 10. lockstep positions (unit-positions per turn) =='
    $positions = Compare-Positions
    Write-Log ("  turns compared: {0} ({1})" -f $positions.Turns.Count, ($positions.Turns -join ', '))
    foreach ($mismatch in $positions.Mismatches) { Write-Log "  POSITION MISMATCH: $mismatch" }
    Write-Log ("  position mismatches: {0}" -f $positions.Mismatches.Count)

    # --- gate: the match result (victory/defeat) ------------------------------
    # A finished match reports one line per client (`net/landing.rs`:
    # `match over: winner=0 local=0 rank=1 turn=2 teams=2`) and paints the oracle's
    # game-over table (`menu_draw_game_over_screen`). Both clients must agree on the
    # winner; the client that is not the winner must see its own 2nd place (defeat).
    if ($VictoryLimit -gt 0) {
        Write-Log ''
        Write-Log "== 10.5. match result (${VictoryLimit}-turn victory limit) =="
        $hostResult = Wait-LogMatch 'host' 'match over:' 90000 'host result'
        $joinResult = Wait-LogMatch 'join' 'match over:' 90000 'join result'
        Write-Log "  host result: $hostResult"
        Write-Log "  join result: $joinResult"

        $hostParsed = $null
        $joinParsed = $null
        if ($hostResult -match 'match over: winner=(-?\d+) local=(\d+) rank=(\d+) turn=(\d+) teams=(\d+)') {
            $hostParsed = @{ Winner = [int]$matches[1]; Local = [int]$matches[2]; Rank = [int]$matches[3]; Turn = [int]$matches[4]; Teams = [int]$matches[5] }
        }
        if ($joinResult -match 'match over: winner=(-?\d+) local=(\d+) rank=(\d+) turn=(\d+) teams=(\d+)') {
            $joinParsed = @{ Winner = [int]$matches[1]; Local = [int]$matches[2]; Rank = [int]$matches[3]; Turn = [int]$matches[4]; Teams = [int]$matches[5] }
        }

        if (-not $hostParsed -or -not $joinParsed) {
            $script:resultOk = $false
            Write-Log '  RESULT GATE FAIL: a client did not report the finished match'
        } elseif ($hostParsed.Winner -ne $joinParsed.Winner -or
            $hostParsed.Winner -lt 0 -or $hostParsed.Turn -ne $joinParsed.Turn) {
            $script:resultOk = $false
            Write-Log ("  RESULT GATE FAIL: the clients disagree (host winner={0} turn={1}; join winner={2} turn={3})" -f `
                $hostParsed.Winner, $hostParsed.Turn, $joinParsed.Winner, $joinParsed.Turn)
        } elseif ($hostParsed.Rank -eq $joinParsed.Rank) {
            $script:resultOk = $false
            Write-Log ("  RESULT GATE FAIL: both clients report place {0}" -f $hostParsed.Rank)
        } else {
            $winnerWho = if ($hostParsed.Winner -eq $hostParsed.Local) { 'host' } else { 'join' }
            $loserWho = if ($winnerWho -eq 'host') { 'join' } else { 'host' }
            Write-Log ("  winner: {0} (team {1}); places: host {2}, join {3}; turn {4} of {5} teams" -f `
                $winnerWho, $hostParsed.Winner, $hostParsed.Rank, $joinParsed.Rank, $hostParsed.Turn, $hostParsed.Teams)
            if (($hostParsed.Rank -ne 1) -and ($joinParsed.Rank -ne 1)) {
                $script:resultOk = $false
                Write-Log '  RESULT GATE FAIL: no 1st place on either client'
            }
            Write-Log ("  result: {0} wins, {1} loses" -f $winnerWho, $loserWho)
        }

        # The result table of each player's own window (the owner's check).
        Capture-Pair -Slug 'result-victory-defeat' `
            -Label 'victory/defeat table on both clients' `
            -HostDesc 'game-over table ("Game Over") on the host: team places, points, buildings, units, credits' `
            -JoinDesc 'game-over table ("Game Over") on the guest: team places, points, buildings, units, credits'
        $resultFrame = $script:lastFrame
        Assert-StartScreen $resultFrame 'host' 'result screen'
        Assert-StartScreen $resultFrame 'join' 'result screen'

        # Close the result screen on both clients (`session_over`: Enter/Esc/OK).
        Press-Enter 'host' 'result screen: back to the menu'
        Press-Enter 'join' 'result screen: back to the menu'
        Start-Sleep -Milliseconds 800
    }

    Start-Sleep -Milliseconds 1500
    Capture-Step 'final frames after the play loop' 'final-main-menu' `
        'main menu after the result screen was closed' `
        'main menu after the result screen was closed'
    Write-Log ''
    Write-Log '== 11. result =='
    Write-Log ("  host session over: {0}" -f (Test-SessionOver 'host'))
    Write-Log ("  guest session over: {0}" -f (Test-SessionOver 'join'))
    Write-Log ("  CRC (turn) lines: host={0} join={1}" -f (Get-CrcTurns 'host'), (Get-CrcTurns 'join'))
    $hostReport = Get-LastLogLine 'host' 'host-game:'
    $joinReport = Get-LastLogLine 'join' '(?m)^network:'
    Write-Log "  host report: $hostReport"
    Write-Log "  guest report: $joinReport"
    Write-Log ("  start-phase screens: {0}; landing screens: {1}; landing host=guest: {2}; phase liveness: {3}" -f `
        $(if ($script:startScreensOk) { 'PASS' } else { 'FAIL' }), `
        $(if ($script:landingScreensOk) { 'PASS' } else { 'FAIL' }), `
        $(if ($script:landingParityOk) { 'PASS' } else { 'FAIL' }), `
        $(if ($script:phaseLiveness) { 'PASS' } else { 'FAIL' }))
    if ($VictoryLimit -gt 0) {
        Write-Log ("  match result: {0}" -f $(if ($script:resultOk) { 'PASS' } else { 'FAIL' }))
    }

    # Gate verdicts for summary.txt.
    $script:gates['start-phase screens'] = if ($script:startScreensOk) { 'PASS' } else { 'FAIL' }
    $script:gates['landing screens'] = if ($script:landingScreensOk) { 'PASS' } else { 'FAIL' }
    $script:gates['landing host=guest'] = if ($script:landingParityOk) { 'PASS' } else { 'FAIL' }
    $script:gates['phase liveness'] = if ($script:phaseLiveness) { 'PASS' } else { 'FAIL' }
    $script:gates['turn-1 observer button'] = if ($firstTurnObserverOk) { 'PASS' } else { 'FAIL' }
    $script:gates['observer End Turn button'] = if ($observerChecks.Count -eq 0) {
        'not run (no observer frame)'
    } elseif ($observerPressed -eq $observerChecks.Count) {
        "PASS ($($observerChecks.Count)/$($observerChecks.Count) frames)"
    } else {
        "FAIL ($observerPressed/$($observerChecks.Count) frames)"
    }
    $script:gates['lockstep positions'] = if ($positions.Mismatches.Count -eq 0) {
        "PASS ($($positions.Turns.Count) turns compared)"
    } else {
        "FAIL ($($positions.Mismatches.Count) mismatches)"
    }
    $script:gates['first-turn animation'] = if ($animationsPlay) { 'PASS' } else { 'FAIL' }
    $script:gates['match result'] = if ($VictoryLimit -gt 0) {
        if ($script:resultOk) { 'PASS' } else { 'FAIL' }
    } else {
        'not run (no victory limit)'
    }
    $script:exitCode = 0

    # A live match must pass both gates: the observer's button (at least one
    # captured frame of a foreign turn) and the position parity of every closed
    # turn both clients logged.
    if ($positions.Mismatches.Count -gt 0) {
        Write-Log "net-ui: FAIL: {0} lockstep position mismatches between the host and the guest" -f $positions.Mismatches.Count
        $script:exitCode = 1
    }
    if ($observerChecks.Count -gt 0 -and $observerPressed -lt $observerChecks.Count) {
        Write-Log ("net-ui: FAIL: the observer's End Turn button passed {0} of {1} checks" -f `
            $observerPressed, $observerChecks.Count)
        $script:exitCode = 1
    }
    if (-not $firstTurnObserverOk) {
        Write-Log 'net-ui: FAIL: turn 1 - the observer''s End Turn button is not pressed with the acting team colour'
        $script:exitCode = 1
    }
    if (-not $animationsPlay) {
        Write-Log 'net-ui: FAIL: the first two match frames are identical - the match window is not animating'
        $script:exitCode = 1
    }
    if (-not $script:phaseLiveness) {
        Write-Log 'net-ui: FAIL: a client stopped drawing while the peer''s landing site was pending (start-phase freeze)'
        $script:exitCode = 1
    }
    if (-not $script:startScreensOk) {
        Write-Log 'net-ui: FAIL: a start-phase screen was not drawn - a black CargoMenu/landing/wait window'
        $script:exitCode = 1
    }
    if (-not $script:landingScreensOk) {
        Write-Log 'net-ui: FAIL: a landing screen lacks its map, team marker or message window, or shows the in-game HUD'
        $script:exitCode = 1
    }
    if (-not $script:landingParityOk) {
        Write-Log 'net-ui: FAIL: the host and the guest are not showing the same landing screen'
        $script:exitCode = 1
    }
    if (-not $script:resultOk) {
        Write-Log 'net-ui: FAIL: the finished match has no agreed victory/defeat result'
        $script:exitCode = 1
    }
}
catch {
    Write-Log ''
    Write-Log "net-ui: FAIL: $_"
    try {
        Capture-Step 'failure evidence (both windows)' 'failure-evidence'
    } catch {
        Write-Log "  (the failure capture also failed: $_)"
    }
    Write-Log '--- host trace tail ---'
    ((Read-FileText $script:inst['host'].Trace) -split "`n" | Select-Object -Last 12) |
        ForEach-Object { Write-Log "  $_" }
    Write-Log '--- guest trace tail ---'
    ((Read-FileText $script:inst['join'].Trace) -split "`n" | Select-Object -Last 12) |
        ForEach-Object { Write-Log "  $_" }
    $script:exitCode = 1
}
finally {
    if (-not $KeepProcess) {
        foreach ($who in @('host', 'join')) {
            $instance = $script:inst[$who]
            if ($instance -and $instance.Hwnd -ne [IntPtr]::Zero) {
                [Cap]::Topmost($instance.Hwnd, $false) | Out-Null
            }
            if ($instance -and $instance.Proc -and -not $instance.Proc.HasExited) {
                Stop-Process -Id $instance.Proc.Id -Force -ErrorAction SilentlyContinue
            }
        }
        Get-Process maxgame -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
    Write-Log ''
    Write-Log "frames: $OutDir"
    Write-Log "run log: $script:logFile"
    Write-Log "logs: $OutDir\host\maxgame.log, $OutDir\join\maxgame.log"
    # summary.txt: the ordered frame list, what each window showed and the exit code.
    try {
        $summaryPath = if ($SummaryFile) { $SummaryFile } else { 'summary.txt' }
        if (-not [System.IO.Path]::IsPathRooted($summaryPath)) {
            $summaryPath = Join-Path $OutDir $summaryPath
        }
        Write-CaptureSummary $summaryPath
        Write-Log "summary: $summaryPath"
    } catch {
        Write-Log "  (summary.txt was not written: $_)"
    }
    Write-Log "net-ui: exit code $script:exitCode"
}
exit $script:exitCode
