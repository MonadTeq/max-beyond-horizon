# ui-test-construction.ps1 — LIVE run of the M.A.X. Rust client window:
# the construction site on the map after ordering a building (C++ `DeployConstructionSiteUtilities`
# + `PrepareConstructionSite`).
#
# What is checked in the real window (clicks/keys via SendInput, focus
# is verified):
#  * a new start (menu → Options → Planet → Players → mobilization → landing);
#  * the builder is found via the `MAX_DEBUG_INPUT` trace (type `49`/`CONSTRCT`),
#    and the camera is aimed at it by clicking the minimap (1 px = 1 cell);
#  * BuildMenu opens in TWO ways (`-OpenVia`): with the `B` key (`key`) and
#    with the unit popup's `Build` item (`popup`) — the user path. Both
#    must enable `ORDER_STATE_SELECT_SITE` with the ghost;
#  * the down arrows select Training Hall, `Done` orders the construction;
#  * after `Done` the site selection mode turns on: the `LRGTAPE` ghost tape
#    (`GameManager_TempTape`) is drawn in the frame, while there is still no order or site in the
#    world; the 2×2 anchor always covers the builder's cell (`GetBuilderUnitCursor`);
#  * LMB confirms the spot (`GameManager_PathBuild`) — the real
#    decals `LRGTAPE` (15), `LRGSLAB` (17), `LRGCONES` (19) appear and the site covers
#    the builder;
#  * the slab "grows" in real time (`2^-scaler_adjust` → full size
#    in 1 s): `03-construction-site` (growth frame) and `04-construction-grown`;
#  * the builder is visually at the CENTER of the tape (`PositionInTape`): a bbox check
#    of pixels — the builder sprite center against the yellow-black tape center;
#  * by default the PACKAGED exe is checked (`release/...-ui/max-rust.exe`),
#    the one the player launches; `-Exe` lets you point at another one;
#  * BuildMenu draws `I_*` row icons and the `P_*` portrait of the selected building;
#  * frames `00-menu` … `05-builder-centered` (+ `03-slide-*` — the angled
#    slide after LMB) go to `build/ui-test-construction/`
#    (for `-OpenVia popup` — `build/ui-test-construction-popup/`).
#
# Run: powershell -NoProfile -ExecutionPolicy Bypass -File build\scripts\ui-test-construction.ps1
#
# A built client is required:
#   pwsh -NoProfile -ExecutionPolicy Bypass -File build\scripts\build-windows-ui.ps1 -NoPackage
param(
    [string]$Out = "",
    # Path to the exe under test. By default the packaged artifact
    # `release\max_app-*-windows-x86_64-ui\max-rust.exe` (exactly the one the
    # player launches), otherwise `build\win-msvc-target\release\max-rust.exe`. Previously the script
    # always took build-target and went green while the packaged exe stayed
    # old — that is how the live test and the game drifted apart.
    [string]$Exe = "",
    # BuildMenu opening path: `key` — with the B key, `popup` — with the unit popup's
    # Build item (the player path). Both paths must enable SELECT_SITE with
    # the ghost and center the builder.
    [ValidateSet("key", "popup")]
    [string]$OpenVia = "key",
    [switch]$KeepProcess
)

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;

public static class MaxUiBuild {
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

    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);

    const uint LEFT_DOWN = 0x0002, LEFT_UP = 0x0004, RIGHT_DOWN = 0x0008, RIGHT_UP = 0x0010;
    const uint KEYEVENTF_KEYUP = 0x0002;

    public static bool Click(IntPtr hwnd, int x, int y, bool right) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        SetCursorPos(p.x, p.y);
        Thread.Sleep(150);

        INPUT[] a = new INPUT[2];
        a[0].type = 0;
        a[0].mi.dwFlags = right ? RIGHT_DOWN : LEFT_DOWN;
        a[1].type = 0;
        a[1].mi.dwFlags = right ? RIGHT_UP : LEFT_UP;
        uint sent = SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
        Thread.Sleep(120);
        return sent == 2;
    }

    public static bool PressKey(ushort vk) {
        INPUT[] a = new INPUT[2];
        a[0].type = 1; a[0].ki.wVk = vk;
        a[1].type = 1; a[1].ki.wVk = vk; a[1].ki.dwFlags = KEYEVENTF_KEYUP;
        uint sent = SendInput(2, a, Marshal.SizeOf(typeof(INPUT)));
        Thread.Sleep(90);
        return sent == 2;
    }

    public static bool IsFocused(IntPtr hwnd) {
        return GetForegroundWindow() == hwnd;
    }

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

    // Сколько пикселей области различаются больше tolerance по любому каналу.
    // Нужно для кадров «вырастания»: плита растёт, значит кадр меняется.
    public static int DiffPixels(string pathA, string pathB, int x0, int y0, int w, int h, int tolerance) {
        using (Bitmap a = new Bitmap(pathA))
        using (Bitmap b = new Bitmap(pathB)) {
            if (a.Width != b.Width || a.Height != b.Height) { return -1; }

            Rectangle rect = new Rectangle(0, 0, a.Width, a.Height);
            BitmapData da = a.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            BitmapData db = b.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytesA = new byte[da.Stride * a.Height];
                byte[] bytesB = new byte[db.Stride * b.Height];
                Marshal.Copy(da.Scan0, bytesA, 0, bytesA.Length);
                Marshal.Copy(db.Scan0, bytesB, 0, bytesB.Length);
                int count = 0;
                int maxY = Math.Min(y0 + h, a.Height);
                int maxX = Math.Min(x0 + w, a.Width);
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int ia = y * da.Stride + x * 4;
                        int ib = y * db.Stride + x * 4;
                        int delta = Math.Max(
                            Math.Abs(bytesA[ia] - bytesB[ib]),
                            Math.Max(Math.Abs(bytesA[ia + 1] - bytesB[ib + 1]),
                                     Math.Abs(bytesA[ia + 2] - bytesB[ib + 2])));
                        if (delta > tolerance) { count++; }
                    }
                }
                return count;
            } finally { a.UnlockBits(da); b.UnlockBits(db); }
        }
    }

    // Движение мыши без клика: после `Done` курсор уходит с кнопки на карту,
    // и `GameManager_GetBuilderUnitCursor` переставляет призрак под курсор.
    public static bool Move(IntPtr hwnd, int x, int y) {
        POINT p = new POINT(); p.x = x; p.y = y;
        ClientToScreen(hwnd, ref p);
        SetCursorPos(p.x, p.y);
        Thread.Sleep(140);
        return true;
    }

    // BBox пикселей цвета (r,g,b) с допуском tol в прямоугольнике.
    // Возвращает {x0,y0,x1,y1,count} или нули.
    public static int[] ColorBBox(string path, int x0, int y0, int w, int h,
                                   int r, int g, int b, int tol) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                int bx0 = int.MaxValue, by0 = int.MaxValue, bx1 = -1, by1 = -1, count = 0;
                int maxY = Math.Min(y0 + h, bmp.Height);
                int maxX = Math.Min(x0 + w, bmp.Width);
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int i = y * data.Stride + x * 4;
                        if (Math.Abs(bytes[i + 2] - r) <= tol &&
                            Math.Abs(bytes[i + 1] - g) <= tol &&
                            Math.Abs(bytes[i] - b) <= tol) {
                            if (x < bx0) bx0 = x;
                            if (x > bx1) bx1 = x;
                            if (y < by0) by0 = y;
                            if (y > by1) by1 = y;
                            count++;
                        }
                    }
                }
                return count == 0 ? new int[] { 0, 0, 0, 0, 0 }
                                  : new int[] { bx0, by0, bx1, by1, count };
            } finally { bmp.UnlockBits(data); }
        }
    }

    // BBox пикселей, заметно отличающихся от медианного цвета области
    // (внутренность плиты 2×2): так измеряется спрайт строителя без разметки.
    public static int[] MedianBBox(string path, int x0, int y0, int w, int h, int threshold) {
        using (Bitmap bmp = new Bitmap(path)) {
            Rectangle rect = new Rectangle(0, 0, bmp.Width, bmp.Height);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try {
                byte[] bytes = new byte[data.Stride * bmp.Height];
                Marshal.Copy(data.Scan0, bytes, 0, bytes.Length);
                int maxY = Math.Min(y0 + h, bmp.Height);
                int maxX = Math.Min(x0 + w, bmp.Width);
                int n = (maxY - Math.Max(0, y0)) * (maxX - Math.Max(0, x0));
                if (n <= 0) { return new int[] { 0, 0, 0, 0, 0 }; }
                int[] rr = new int[n];
                int[] gg = new int[n];
                int[] bb = new int[n];
                int k = 0;
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int i = y * data.Stride + x * 4;
                        bb[k] = bytes[i]; gg[k] = bytes[i + 1]; rr[k] = bytes[i + 2]; k++;
                    }
                }
                Array.Sort(rr); Array.Sort(gg); Array.Sort(bb);
                int mr = rr[n / 2], mg = gg[n / 2], mb = bb[n / 2];
                int bx0 = int.MaxValue, by0 = int.MaxValue, bx1 = -1, by1 = -1, count = 0;
                for (int y = Math.Max(0, y0); y < maxY; y++) {
                    for (int x = Math.Max(0, x0); x < maxX; x++) {
                        int i = y * data.Stride + x * 4;
                        int delta = Math.Max(Math.Abs(bytes[i + 2] - mr),
                                    Math.Max(Math.Abs(bytes[i + 1] - mg),
                                             Math.Abs(bytes[i] - mb)));
                        if (delta > threshold) {
                            if (x < bx0) bx0 = x;
                            if (x > bx1) bx1 = x;
                            if (y < by0) by0 = y;
                            if (y > by1) by1 = y;
                            count++;
                        }
                    }
                }
                return count == 0 ? new int[] { 0, 0, 0, 0, 0 }
                                  : new int[] { bx0, by0, bx1, by1, count };
            } finally { bmp.UnlockBits(data); }
        }
    }
}
'@

$ErrorActionPreference = 'Stop'
$root = 'D:\dev\max-port-debug'
if (-not $Out) {
    $suffix = if ($OpenVia -eq 'popup') { '-popup' } else { '' }
    $Out = Join-Path $root "build\ui-test-construction$suffix"
}
New-Item -ItemType Directory -Force $Out | Out-Null
Get-ChildItem $Out -Filter '*.png' -ErrorAction SilentlyContinue | Remove-Item -Force

# Packaged artifacts come first: the user launches exactly those, and the live
# test must check the same exe (not just a fresh build-target).
$exeCandidates = @()
if ($Exe) {
    $exeCandidates += $Exe
} else {
    $exeCandidates += @(Get-ChildItem (Join-Path $root 'release') -Directory -Filter 'max_app-*-windows-x86_64-ui' `
        -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending |
        ForEach-Object { Join-Path $_.FullName 'max-rust.exe' })
    $exeCandidates += (Join-Path $root 'build\win-msvc-target\release\max-rust.exe')
    $exeCandidates += (Join-Path $root 'release\max_app-0.1.28-alpha-windows-x86_64-ui\max-rust.exe')
}
$exe = $exeCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $exe) { throw "ui-test-construction: нет собранного max-rust.exe (build-windows-ui.ps1 -NoPackage)" }
Write-Host "EXE: $exe"
Write-Host "PATH: $OpenVia"

$env:MAX_DEBUG_INPUT = '1'
$script:trace = Join-Path $Out 'trace.log'

Get-Process max-rust -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

$script:process = Start-Process -FilePath $exe `
    -ArgumentList '--scale', '1', '--data-dir', (Join-Path $root 'origins/max-original'), `
        '--assets-dir', (Join-Path $root 'assets') `
    -WorkingDirectory $root -RedirectStandardError $script:trace -PassThru

function Read-Trace {
    try {
        if (-not (Test-Path $script:trace)) { return '' }
        $stream = [System.IO.File]::Open(
            $script:trace,
            [System.IO.FileMode]::Open,
            [System.IO.FileAccess]::Read,
            [System.IO.FileShare]::ReadWrite)
        try {
            $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
            try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
    } catch { return '' }
}

function Wait-Trace([string]$pattern, [int]$timeoutMs = 8000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        if ((Read-Trace) -match $pattern) { return $true }
        Start-Sleep -Milliseconds 120
    }
    return $false
}

function Wait-Window([int]$timeoutMs = 20000) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $timeoutMs) {
        $script:process.Refresh()
        if ($script:process.HasExited) { throw "окно: процесс завершился (exit=$($script:process.ExitCode))" }
        if ($script:process.MainWindowHandle -ne 0) { return $script:process.MainWindowHandle }
        Start-Sleep -Milliseconds 200
    }
    throw 'окно не появилось за 20 с'
}

function Ensure-Focus {
    for ($i = 0; $i -lt 12; $i++) {
        [MaxUiBuild]::ShowWindow($script:hwnd, 9) | Out-Null
        [MaxUiBuild]::SetForegroundWindow($script:hwnd) | Out-Null
        Start-Sleep -Milliseconds 120
        if ([MaxUiBuild]::IsFocused($script:hwnd)) { return $true }
    }
    return $false
}

function Shot([string]$name) {
    Ensure-Focus | Out-Null
    $p0 = New-Object MaxUiBuild+POINT
    $p0.x = 0; $p0.y = 0
    [MaxUiBuild]::ClientToScreen($script:hwnd, [ref]$p0) | Out-Null
    $bmp = New-Object System.Drawing.Bitmap(640, 480)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($p0.x, $p0.y, 0, 0, (New-Object System.Drawing.Size(640, 480)))
    $path = Join-Path $Out "$name.png"
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
    return $path
}

function Click-Client([int]$cx, [int]$cy, [bool]$right = $false) {
    if (-not (Ensure-Focus)) {
        throw "фокус не на игровом окне: клик ($cx,$cy) не будет доставлен"
    }
    [MaxUiBuild]::Click($script:hwnd, $cx, $cy, $right) | Out-Null
}

# Mouse movement without a click: the site selection mode must receive MouseMove
# after `Done` and move the ghost under the cursor (`GetBuilderUnitCursor`).
function Move-Client([int]$cx, [int]$cy) {
    if (-not (Ensure-Focus)) {
        throw "фокус не на игровом окне: движение ($cx,$cy) не будет доставлено"
    }
    [MaxUiBuild]::Move($script:hwnd, $cx, $cy) | Out-Null
}

function Press-Key([int]$vk) {
    if (-not (Ensure-Focus)) { throw 'фокус не на игровом окне: клавиша не будет доставлена' }
    [MaxUiBuild]::PressKey([uint16]$vk) | Out-Null
}

function Find-Line([string]$text, [string]$pattern) {
    @($text -split "`r?`n" | Where-Object { $_ -match $pattern }) | Select-Object -Last 1
}

$failures = New-Object System.Collections.Generic.List[string]
function Fail([string]$message) {
    $failures.Add($message) | Out-Null
    Write-Host "FAIL: $message" -ForegroundColor Red
}
function Step([string]$message) { Write-Host "== $message ==" -ForegroundColor Cyan }

try {
    Step 'окно и меню -> партия'
    $script:hwnd = Wait-Window
    if (-not (Ensure-Focus)) { Fail 'окно не получает фокус перед стартом' }
    Shot '00-menu' | Out-Null

    Click-Client 485 189; Start-Sleep -Seconds 1        # New Game
    Click-Client 568 458; Start-Sleep -Milliseconds 800 # Done (Options)
    Click-Client 568 458; Start-Sleep -Milliseconds 800 # Done (Planet)
    Click-Client 568 458; Start-Sleep -Milliseconds 800 # Done (Players)
    Click-Client 474 463; Start-Sleep -Milliseconds 800 # Done (CargoMenu)
    Press-Key 0x0D                                       # Enter — landing
    Start-Sleep -Seconds 1

    if (-not (Wait-Trace '(?m)^\[tick ' 20000)) {
        Fail 'партия не началась: нет тиков InSession'
        throw 'меню не пройдено'
    }
    Shot '01-game' | Out-Null

    Step 'конструктор по трассе -> камера на него'
    $tick = Find-Line (Read-Trace) '^\[tick .* units='
    if (-not $tick) { throw 'в трассе нет строки tick' }
    if ($tick -notmatch '(?:^|\s)49@\((\d+),(\d+)\)') {
        Fail "в трассе нет конструктора (тип 49): $tick"
        throw 'нет конструктора'
    }
    $cx = [int]$Matches[1]; $cy = [int]$Matches[2]
    Write-Host "constructor at ($cx,$cy)"
    # Minimap 112×112 at (15,356): 1 px = 1 world cell.
    Click-Client (15 + $cx) (356 + $cy)
    Start-Sleep -Milliseconds 500
    Click-Client 404 242
    Start-Sleep -Milliseconds 500
    Shot '02-constructor-selected' | Out-Null

    $clickLine = Find-Line (Read-Trace) '^\[click\]'
    Write-Host "A: $clickLine"
    if (-not $clickLine) { Fail 'клик по конструктору не дошёл до окна' }
    # The camera's top-left world pixel — cells are projected through it into
    # frame pixels (MAIN_MAP 183,25; 1:1 scale).
    $originX = 0; $originY = 0
    if ($clickLine -match 'viewport_origin=\((\d+),(\d+)\)') {
        $originX = [int]$Matches[1]; $originY = [int]$Matches[2]
    } else {
        Fail "в трассе клика нет viewport_origin: $clickLine"
    }

    if ($OpenVia -eq 'popup') {
        Step 'попап юнита -> Build -> Training Hall (13 × «вниз») -> Done'
        # A second click on the already selected builder opens the command menu
        # (C++ `GameManager_ClickUnit` → `GameManager_InitPopupButtons`).
        Click-Client 404 242
        Start-Sleep -Milliseconds 450
        Shot '02-unit-menu' | Out-Null
        # The `Build` item is position `1` in the popup (`UnitsManager_Popup_InitBuilders`);
        # it is the same `open_build_menu` handler as the `B` key's.
        Press-Key 0x31
        Start-Sleep -Milliseconds 650
    } else {
        Step 'B -> BuildMenu -> Training Hall (13 × «вниз») -> Done'
        Press-Key 0x42
        Start-Sleep -Milliseconds 700
    }
    # The list down arrow `BLDDWN_U` — `LIST_DOWN` (491,441,18,17), center
    # (500,449); the click goes into the menu, as the player's does.
    for ($i = 0; $i -lt 13; $i++) {
        Click-Client 500 449
        Start-Sleep -Milliseconds 90
    }
    Shot '02-buildmenu' | Out-Null
    Click-Client 424 463   # `Done` (397,452,54,23) — `Build()`: site selection
    # C++ `MobileBuildMenu::Build` for a building: `ORDER_STATE_SELECT_SITE` and
    # a temporary `LRGTAPE` tape (`GameManager_TempTape`) anchored 2×2 to
    # the builder. The order is NOT placed yet — only the ghost is on the map.
    Start-Sleep -Milliseconds 320
    # After `Done` the cursor leaves the button for the map: MouseMove moves
    # the ghost (`GameManager_GetBuilderUnitCursor`), and the frame shows exactly
    # the construction cell, not the `Done` button.
    Move-Client 404 242
    Start-Sleep -Milliseconds 250
    Shot '03-site-select' | Out-Null

    Step 'призрак 2×2 накрывает строителя; площадки в мире ещё нет'
    $ax = $cx; $ay = $cy; $siteValid = 0
    $siteOpen = Find-Line (Read-Trace) 'site=open@\d+,\d+'
    Write-Host "S: $siteOpen"
    if (-not $siteOpen) {
        Fail 'режим выбора места не включён после Done (SELECT_SITE)'
    } elseif ($siteOpen -match 'site=open@(\d+),(\d+) cursor=\d+,\d+ valid=(\d)') {
        $ax = [int]$Matches[1]; $ay = [int]$Matches[2]; $siteValid = [int]$Matches[3]
        Write-Host "S: anchor=($ax,$ay) valid=$siteValid builder=($cx,$cy)"
        if ($siteValid -ne 1) { Fail "клетка под курсором невалидна (anchor $ax,$ay)" }
        if ([math]::Abs($ax - $cx) -gt 1 -or [math]::Abs($ay - $cy) -gt 1) {
            Fail "призрак не накрывает строителя: anchor=($ax,$ay), builder=($cx,$cy)"
        }
    } else {
        Fail "не разобран site=open: $siteOpen"
    }

    # Before LMB there must be no tape/cones in the world: otherwise the exe places the site
    # immediately into an automatically found cell (an old SELECT_SITE artifact).
    $beforePlace = Find-Line (Read-Trace) '^\[tick '
    if ($beforePlace -match '(?:^|\s)(?:15|19)@') {
        Fail 'площадка уже в мире до LMB — SELECT_SITE не включён (старый exe?)'
    }

    # Center of the 2×2 site in frame pixels: world (anchor+1)*64 → screen.
    $siteCenterX = (($ax + 1) * 64 - $originX) + 183
    $siteCenterY = (($ay + 1) * 64 - $originY) + 25
    Write-Host "S: site center on frame ($siteCenterX,$siteCenterY)"

    $ghostDiff = [MaxUiBuild]::DiffPixels(
        (Join-Path $Out '02-constructor-selected.png'),
        (Join-Path $Out '03-site-select.png'),
        ($siteCenterX - 80), ($siteCenterY - 80), 160, 160, 40)
    Write-Host "G: ghost diff pixels: $ghostDiff"
    if ($ghostDiff -lt 200) { Fail "призрак площадки не нарисован (diff=$ghostDiff)" }

    Step 'LMB по клетке строителя — подтверждение места (`PathBuild`)'
    Click-Client 404 242
    # The site is placed by `UnitInfo::StartBuilding` on the next tick. Then
    # `UnitInfo::PositionInTape`: first `Paths_UpdateAngle` turns
    # the builder toward the tape, then four ticks of `OffsetDrawZones` move the sprite along
    # `DIRECTION_OFFSETS[angle]` by 8 px — the sliding "before/after" frames (the slab
    # "grows" in real time, `GROWTH_ANIM_SECONDS = 1 s`).
    Start-Sleep -Milliseconds 30
    Shot '03-slide-a' | Out-Null
    Start-Sleep -Milliseconds 90
    Shot '03-slide-b' | Out-Null
    # A growth frame right after the confirmation and the full size after ~1.5 s.
    Start-Sleep -Milliseconds 120
    Shot '03-construction-site' | Out-Null

    Step 'стройплощадка на карте: LRGTAPE/LRGSLAB/LRGCONES'
    Start-Sleep -Milliseconds 1600
    $after = Read-Trace
    $tape = Find-Line $after '(?:^|[^0-9])15@\(\d+,\d+\)'
    $slab = Find-Line $after '(?:^|[^0-9])17@\(\d+,\d+\)'
    $cones = Find-Line $after '(?:^|[^0-9])19@\(\d+,\d+\)'
    Write-Host "B: tape=$tape"
    Write-Host "C: slab=$slab"
    Write-Host "D: cones=$cones"
    if (-not $tape) { Fail 'LRGTAPE (15) не появился в состоянии после заказа' }
    if (-not $slab) { Fail 'LRGSLAB (17) не появился в состоянии после заказа' }
    if (-not $cones) { Fail 'LRGCONES (19) не появился в состоянии после заказа' }
    # C++ `GameManager_PathBuild`: `move_to = TempTape->grid`, and the anchor is always
    # one of the four 2×2 squares around the builder — the site must cover its
    # cell, otherwise the builder "builds remotely".
    $sx = $ax; $sy = $ay
    if ($tape -match '15@\((\d+),(\d+)\)') {
        $sx = [int]$Matches[1]; $sy = [int]$Matches[2]
        Write-Host "B: site=($sx,$sy) builder=($cx,$cy)"
        if ([math]::Abs($sx - $cx) -gt 1 -or [math]::Abs($sy - $cy) -gt 1) {
            Fail "площадка не накрывает строителя: site=($sx,$sy), builder=($cx,$cy)"
        }
    }
    Shot '04-construction-grown' | Out-Null

    # Contrast: in the frame the plate/tape covers a noticeable area (yellow/black
    # pattern), so we check that the map center is filled with a color other than snow.
    $sitePixels = [MaxUiBuild]::CountColor((Join-Path $Out '04-construction-grown.png'), 250, 150, 300, 200, 0, 0, 0, 90)
    Write-Host "E: dark decoration pixels: $sitePixels"
    if ($sitePixels -lt 500) { Fail "стройплощадка почти не видна (тёмных пикселей: $sitePixels)" }

    # "Growing": the map region between the growth frame and the full one must change
    # (the slab grew to its full size).
    $grownDiff = [MaxUiBuild]::DiffPixels(
        (Join-Path $Out '03-construction-site.png'),
        (Join-Path $Out '04-construction-grown.png'),
        183, 25, 450, 405, 40)
    Write-Host "F: growth diff pixels: $grownDiff"
    if ($grownDiff -lt 200) { Fail "плита не «выросла»: кадры почти совпадают (diff=$grownDiff)" }

    Step 'строитель визуально в центре ленты (`PositionInTape`)'
    # Layer 2 (QA) checks the shift numerically (`assert build-center=yes`); here —
    # a bbox check of frame pixels: the builder sprite center (pixels differing
    # from the plate's median color) coincides with the center of the yellow-black 2×2 tape.
    Start-Sleep -Milliseconds 1200
    $centeredFrame = Join-Path $Out '05-builder-centered.png'
    Shot '05-builder-centered' | Out-Null

    if ($sx -ne $ax -or $sy -ne $ay) {
        Fail "площадка поставлена не в якорь призрака: site=($sx,$sy), anchor=($ax,$ay)"
    }

    $tapeBox = [MaxUiBuild]::ColorBBox(
        $centeredFrame, ($siteCenterX - 80), ($siteCenterY - 80), 160, 160, 210, 190, 40, 70)
    # The inside of the 2×2 plate is narrower than the tape: ±44 px do not touch the dark
    # plate edge (otherwise the bbox stretches down and the "center" drifts).
    $builderBox = [MaxUiBuild]::MedianBBox(
        $centeredFrame, ($siteCenterX - 44), ($siteCenterY - 44), 88, 88, 70)
    Write-Host ("H: tape bbox=({0},{1})-({2},{3}) n={4}" -f $tapeBox[0], $tapeBox[1], $tapeBox[2], $tapeBox[3], $tapeBox[4])
    Write-Host ("H: builder bbox=({0},{1})-({2},{3}) n={4}" -f $builderBox[0], $builderBox[1], $builderBox[2], $builderBox[3], $builderBox[4])
    if ($tapeBox[4] -lt 100) { Fail "лента 2×2 не найдена в кадре (пикселей: $($tapeBox[4]))" }
    if ($builderBox[4] -lt 50) { Fail "спрайт строителя не найден в клетке ленты (пикселей: $($builderBox[4]))" }
    $tapeCx = ($tapeBox[0] + $tapeBox[2]) / 2.0
    $tapeCy = ($tapeBox[1] + $tapeBox[3]) / 2.0
    $builderCx = ($builderBox[0] + $builderBox[2]) / 2.0
    $builderCy = ($builderBox[1] + $builderBox[3]) / 2.0
    $centerDx = [math]::Abs($tapeCx - $builderCx)
    $centerDy = [math]::Abs($tapeCy - $builderCy)
    Write-Host ("H: centers tape=({0:N1},{1:N1}) builder=({2:N1},{3:N1}) d=({4:N1},{5:N1})" -f $tapeCx, $tapeCy, $builderCx, $builderCy, $centerDx, $centerDy)
    if ($centerDx -gt 10 -or $centerDy -gt 10) {
        Fail ("строитель не в центре ленты: d=({0:N1},{1:N1}) px" -f $centerDx, $centerDy)
    }

    Write-Host ''
    Write-Host '--- evidence ------------------------------------------------'
    Write-Host "A: $clickLine"
    Write-Host "B: $tape"
    Write-Host "C: $slab"
    Write-Host "D: $cones"
    Write-Host "E: dark decoration pixels=$sitePixels"
    Write-Host "F: growth diff pixels=$grownDiff"
    Write-Host ("H: builder-center d=({0:N1},{1:N1}) px" -f $centerDx, $centerDy)
    Write-Host "EXE: $exe"
    Write-Host "PATH: $OpenVia"

    if ($failures.Count -gt 0) {
        Write-Host ''
        Write-Host "ui-test-construction: FAIL ($($failures.Count), path=$OpenVia, exe=$exe)" -ForegroundColor Red
        foreach ($failure in $failures) { Write-Host " - $failure" -ForegroundColor Red }
        Write-Host "trace: $script:trace"
        exit 1
    }

    Write-Host ''
    Write-Host "ui-test-construction: PASS (path=$OpenVia, exe=$exe)" -ForegroundColor Green
    Write-Host "trace: $script:trace"
    Write-Host "shots: $Out"
    exit 0
}
catch {
    Write-Host "ui-test-construction: ERROR: $_" -ForegroundColor Red
    $tail = @((Read-Trace) -split "`r?`n" | Select-Object -Last 25)
    Write-Host '--- trace tail ---'
    $tail | ForEach-Object { Write-Host $_ }
    exit 1
}
finally {
    if (-not $KeepProcess) {
        if ($script:process -and -not $script:process.HasExited) {
            Stop-Process -Id $script:process.Id -Force -ErrorAction SilentlyContinue
        }
        Get-Process max-rust -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
}
