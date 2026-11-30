# Reproduce the BOMBER x4 sprite-scaler sweep (art-bank experiment, no commit).
#
# Every step is deterministic except the two trained networks: Real-ESRGAN is
# reused from the earlier `build/ai-experiment/bomber-bg` run, while waifu2x is
# invoked here (the same input reproduces bit-identically on this GPU/driver,
# which is convenient but not a property of the model).
#
# Requirements:
#   * a release `art-bank.exe` (max-brh-qa-tools\art-bank\target\release),
#   * `max-original/MAX.RES` (the tool decodes the original game data),
#   * tools\ai-upscale\waifu2x\waifu2x-ncnn-vulkan-20250915-windows (download it
#     from https://github.com/nihui/waifu2x-ncnn-vulkan/releases),
#   * Python 3 with Pillow for the sheet/verify/summary scripts (-Python).

param(
    [string]$Python = 'python'
)

$ErrorActionPreference = 'Stop'

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $root

$exe = 'max-brh-qa-tools\art-bank\target\release\art-bank.exe'
$sweep = 'build\ai-experiment\sweep'
$candidates = Join-Path $sweep 'candidates'
$waifu2x = 'tools\ai-upscale\waifu2x\waifu2x-ncnn-vulkan-20250915-windows'
$waifu2xModel = Join-Path $waifu2x 'models-upconv_7_anime_style_art_rgb'

foreach ($directory in $candidates, (Join-Path $sweep 'render'), (Join-Path $sweep 'stability'),
    (Join-Path $sweep 'sheets'), (Join-Path $sweep 'waifu2x')) {
    New-Item -ItemType Directory -Force -Path $directory | Out-Null
}

# 1. Deterministic candidates: the bank identity and the four algorithmic modes.
foreach ($mode in 'identity', 'xbrz', 'epx', 'scalefx', 'hqx') {
    & $exe sprites --sprite-mode $mode --scales 4 --only BOMBER --out (Join-Path $candidates $mode)
}

# 2. Real-ESRGAN candidate: the accepted magenta-background run (quantize off).
$realEsrgan = 'build\ai-experiment\bomber-bg\quantized\sources_x4'

if (Test-Path $realEsrgan) {
    New-Item -ItemType Directory -Force -Path (Join-Path $candidates 'realesrgan\sources_x4') | Out-Null
    Copy-Item (Join-Path $realEsrgan '*.png') (Join-Path $candidates 'realesrgan\sources_x4') -Force
} else {
    Write-Warning "Real-ESRGAN candidate missing: $realEsrgan (rerun the bomber-bg experiment)"
}

# 3. waifu2x: preview on magenta -> anime_style_art_rgb x4 -> quantize to the bank.
& $exe preview --out (Join-Path $sweep 'waifu2x\preview') --scales 4 --background MAGENTA --only BOMBER
New-Item -ItemType Directory -Force -Path (Join-Path $sweep 'waifu2x\ai-x4') | Out-Null
& (Join-Path $waifu2x 'waifu2x-ncnn-vulkan.exe') `
    -i (Join-Path $sweep 'waifu2x\preview\sources_x4') `
    -o (Join-Path $sweep 'waifu2x\ai-x4') `
    -s 4 -m $waifu2xModel -f png -n 0
& $exe quantize --in (Join-Path $sweep 'waifu2x\ai-x4') --out (Join-Path $sweep 'waifu2x\quantized') --scales 4
New-Item -ItemType Directory -Force -Path (Join-Path $candidates 'waifu2x\sources_x4') | Out-Null
Copy-Item (Join-Path $sweep 'waifu2x\quantized\sources_x4\*.png') (Join-Path $candidates 'waifu2x\sources_x4') -Force

# 4. Render every candidate through the palette on magenta (the A/B picture).
foreach ($name in 'identity', 'xbrz', 'epx', 'scalefx', 'hqx', 'realesrgan', 'waifu2x') {
    & $exe render --in (Join-Path $candidates $name) --out (Join-Path $sweep "render\$name") `
        --scales 4 --only BOMBER --background MAGENTA
}

# 5. The stability gate of every candidate against the identity bank.
foreach ($name in 'identity', 'xbrz', 'epx', 'scalefx', 'hqx', 'realesrgan', 'waifu2x') {
    & $exe stability --in (Join-Path $candidates $name) --scales 4 --only BOMBER |
        Out-File -FilePath (Join-Path $sweep "stability\$name.md") -Encoding utf8
}

# 6. Sheets, the independent candidate check and the summary table.
& $Python (Join-Path $PSScriptRoot 'compose_sheets.py') --render-dir (Join-Path $sweep 'render') --out (Join-Path $sweep 'sheets')
& $Python (Join-Path $PSScriptRoot 'verify_candidates.py') --candidates $candidates --out (Join-Path $sweep 'candidate-report.json')
& $Python (Join-Path $PSScriptRoot 'summarize_stability.py') --stability-dir (Join-Path $sweep 'stability') `
    --candidates-json (Join-Path $sweep 'candidate-report.json') --out (Join-Path $sweep 'stability-summary.md')

Write-Host "sweep complete: $sweep"
