# Regenerate the qa/saves/ fixture bank and check its digests (Windows).
#
# The PowerShell twin of cicd/scripts/regenerate.sh — same steps, same exit
# codes; CI uses the .sh form, a Windows workstation can use either.
#
#   powershell -ExecutionPolicy Bypass -File cicd/scripts/regenerate.ps1
#   powershell -ExecutionPolicy Bypass -File cicd/scripts/regenerate.ps1 `
#       -DataDir D:\max\origins\max-original -Recipe sp-turn1.dta
#
# Exit code: 0 — every recipe converged and every digest matches;
#            1 — drifted digests, a missing recipe/file or a failed recipe.
[CmdletBinding()]
param(
    [string]$DataDir = "",
    [string]$AssetsDir = "",
    [string[]]$Recipe = @()
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Saves = "qa/saves"
$Manifest = Join-Path $Root "$Saves/manifest.json"

if (-not $DataDir) { $DataDir = Join-Path $Root "origins/max-original" }
if (-not $AssetsDir) { $AssetsDir = Join-Path $Root "assets" }

if ($env:QA_DATA_DIR) { $DataDir = $env:QA_DATA_DIR }
if ($env:QA_ASSETS_DIR) { $AssetsDir = $env:QA_ASSETS_DIR }

$Python = $null
foreach ($candidate in @("python3", "python")) {
    $command = Get-Command $candidate -ErrorAction SilentlyContinue
    if ($command) { $Python = $command.Source; break }
}
if (-not $Python) {
    Write-Error "regenerate.ps1: python3/python not found (needed for the manifest comparison)"
    exit 1
}
if (-not (Test-Path $Manifest)) {
    Write-Error "regenerate.ps1: $Saves/manifest.json not found"
    exit 1
}
if (-not (Test-Path (Join-Path $DataDir "MAX.RES"))) {
    Write-Error "regenerate.ps1: $DataDir/MAX.RES not found - the licensed data is required"
    exit 1
}

# The structural lock first: a broken manifest or a missing bound test is not a
# data problem and must fail before any recipe runs.
& $Python (Join-Path $Root "cicd/scripts/check_saves_manifest.py")
if ($LASTEXITCODE -ne 0) { exit 1 }

$Baseline = Join-Path ([System.IO.Path]::GetTempPath()) ("manifest-baseline-$PID.json")
Copy-Item $Manifest $Baseline -Force
Write-Host "regenerate: baseline $Baseline"

$document = Get-Content $Manifest -Raw | ConvertFrom-Json
$files = @($document.saves | ForEach-Object { $_.file })
if ($Recipe.Count -gt 0) { $files = $Recipe }
if ($files.Count -eq 0) {
    Write-Error "regenerate.ps1: the manifest lists no fixtures"
    exit 1
}

$Failed = $false
foreach ($file in $files) {
    $stem = [System.IO.Path]::GetFileNameWithoutExtension($file)
    $recipe = Join-Path $Root "$Saves/recipes/$stem.qa"
    if (-not (Test-Path $recipe)) {
        Write-Host "regenerate: $file : recipe $Saves/recipes/$stem.qa is missing"
        $Failed = $true
        continue
    }
    Write-Host "regenerate: $file <- $Saves/recipes/$stem.qa"
    Push-Location (Join-Path $Root "game-client")
    try {
        & cargo run -q -p max_app --no-default-features --example qa_run -- `
            "../$Saves/recipes/$stem.qa" "../qa/out/saves-$stem" `
            --data-dir $DataDir --assets-dir $AssetsDir
        $code = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }
    if ($code -ne 0) {
        Write-Host "regenerate: $file : the recipe failed"
        $Failed = $true
        continue
    }
    if (-not (Test-Path (Join-Path $Root "$Saves/$file"))) {
        Write-Host "regenerate: $file : the recipe did not write $Saves/$file"
        $Failed = $true
    }
}

Write-Host "regenerate: comparing the recomputed digests with the committed manifest"
& $Python (Join-Path $Root "cicd/scripts/check_saves_manifest.py") --compare-baseline $Baseline
if ($LASTEXITCODE -ne 0) {
    Write-Host "regenerate: a digest moved - review the state change against the oracle and"
    Write-Host "regenerate: re-pin deliberately (commit the fixture and the manifest together)"
    $Failed = $true
}

if ($Failed) {
    Write-Host "regenerate: FAIL"
    exit 1
}

Write-Host "regenerate: OK ($($files.Count) fixture(s) converged)"
exit 0
