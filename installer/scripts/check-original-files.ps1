#requires -Version 5.1
<#
.SYNOPSIS
Checks an original M.A.X. game folder against the installer manifest.

.DESCRIPTION
Reads installer/original-files-manifest.json, checks every listed file in the
original game folder (the folder that contains MAX.RES) and writes a
deterministic report. File names are matched case-insensitively because the
retail data set mixes upper-case and lower-case names. Files with a size or
SHA-256 in the manifest are also verified; a mismatch makes the file invalid.

Exit codes:
  0  every manifest file is present and valid
  1  at least one required file is missing or invalid
  2  no required file is missing, but a recommended file is missing or invalid
  3  usage or manifest error

The -Compact switch limits the output to the missing files and is used by the
NSIS folder page (the installer namespace has a fixed string length).

.EXAMPLE
powershell -ExecutionPolicy Bypass -File installer\scripts\check-original-files.ps1 -OriginalDir C:\MAX
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$OriginalDir,
    [string]$Manifest = '',
    [switch]$Compact,
    [int]$MaxList = 8
)

$ErrorActionPreference = 'Stop'

# Windows PowerShell 5.1 does not populate $PSScriptRoot inside a parameter
# default, so the default manifest path is resolved after the parameters bind.
if ([string]::IsNullOrEmpty($Manifest)) {
    $Manifest = Join-Path $PSScriptRoot '..\original-files-manifest.json'
}

function Stop-WithUsageError([string]$Message) {
    [Console]::Error.WriteLine("check-original-files: $Message")
    exit 3
}

function Get-Sha256Hex([string]$Path) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            $bytes = $sha.ComputeHash($stream)
        }
        finally {
            $stream.Dispose()
        }
    }
    finally {
        $sha.Dispose()
    }

    return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
}

function Get-ItemName($Item) {
    if ($Item -is [string]) {
        return [string]$Item
    }

    return [string]$Item.name
}

if ($MaxList -lt 1) {
    Stop-WithUsageError '-MaxList must be at least 1'
}

if (-not [System.IO.Path]::IsPathRooted($Manifest)) {
    $Manifest = Join-Path (Get-Location).Path $Manifest
}
try {
    $manifestPath = [System.IO.Path]::GetFullPath($Manifest)
}
catch {
    Stop-WithUsageError "invalid manifest path: $Manifest"
}

if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    Stop-WithUsageError "manifest not found: $manifestPath"
}

try {
    $manifestText = [System.IO.File]::ReadAllText($manifestPath, [System.Text.Encoding]::UTF8)
    $document = $manifestText | ConvertFrom-Json
}
catch {
    Stop-WithUsageError "cannot read the manifest ${manifestPath}: $($_.Exception.Message)"
}

if ([int]$document.schema -ne 1) {
    Stop-WithUsageError "unsupported manifest schema '$($document.schema)' in $manifestPath"
}

$groups = @($document.groups)
if ($groups.Count -eq 0) {
    Stop-WithUsageError "the manifest has no groups: $manifestPath"
}

# Resolve the folder. A missing folder is not a usage error: every file is
# reported as missing, which is what an unselected or deleted catalog means.
if (-not [System.IO.Path]::IsPathRooted($OriginalDir)) {
    $OriginalDir = Join-Path (Get-Location).Path $OriginalDir
}
try {
    $directory = [System.IO.Path]::GetFullPath($OriginalDir)
}
catch {
    Stop-WithUsageError "invalid original folder: $OriginalDir"
}

$directoryExists = Test-Path -LiteralPath $directory -PathType Container
$present = @{}
if ($directoryExists) {
    # Sorted enumeration keeps duplicate-name handling deterministic if the file
    # system ever reports names that differ only by case.
    $entries = @(Get-ChildItem -LiteralPath $directory -File -ErrorAction SilentlyContinue | Sort-Object -Property Name)
    foreach ($entry in $entries) {
        $present[$entry.Name.ToLowerInvariant()] = $entry.FullName
    }
}

$seenNames = @{}
$groupResults = @()
$requiredFailed = 0
$recommendedFailed = 0
$requiredTotal = 0
$recommendedTotal = 0
$requiredPresent = 0
$recommendedPresent = 0

foreach ($group in $groups) {
    $severity = [string]$group.severity
    if (($severity -ne 'required') -and ($severity -ne 'recommended')) {
        Stop-WithUsageError "group '$($group.id)' has an unknown severity '$severity'"
    }

    $files = @($group.files)
    $fileResults = @()
    $groupFailed = 0
    $groupPresent = 0

    foreach ($item in $files) {
        $name = Get-ItemName $item
        if ([string]::IsNullOrEmpty($name)) {
            Stop-WithUsageError "group '$($group.id)' has a file entry without a name"
        }

        $key = $name.ToLowerInvariant()
        if ($seenNames.ContainsKey($key)) {
            Stop-WithUsageError "file '$name' is listed more than once in the manifest"
        }
        $seenNames[$key] = $true

        $status = 'present'
        $details = @()

        if (-not $present.ContainsKey($key)) {
            $status = 'missing'
        }
        else {
            $path = $present[$key]

            if ($item -isnot [string]) {
                $sizeProperty = $item.PSObject.Properties['size']
                if (($null -ne $sizeProperty) -and ($null -ne $item.size)) {
                    $expectedSize = [int64]$item.size
                    $actualSize = (Get-Item -LiteralPath $path).Length

                    if ($actualSize -ne $expectedSize) {
                        $status = 'invalid'
                        $details += "size $actualSize, expected $expectedSize"
                    }
                    else {
                        $details += 'size matches'
                    }
                }

                $hashProperty = $item.PSObject.Properties['sha256']
                if (($null -ne $hashProperty) -and ($null -ne $item.sha256)) {
                    $expectedHash = ([string]$item.sha256).Trim().ToLowerInvariant()
                    if ($expectedHash -notmatch '^[0-9a-f]{64}$') {
                        Stop-WithUsageError "file '$name' has an invalid sha256 in the manifest"
                    }

                    $actualHash = Get-Sha256Hex $path
                    if ($actualHash -ne $expectedHash) {
                        $status = 'invalid'
                        $details += "sha256 $actualHash, expected $expectedHash"
                    }
                    else {
                        $details += 'sha256 matches'
                    }
                }
            }
        }

        if ($status -eq 'present') {
            $groupPresent += 1
        }
        else {
            $groupFailed += 1
        }

        $fileResults += [pscustomobject]@{
            name = $name
            status = $status
            detail = ($details -join ', ')
        }
    }

    if ($severity -eq 'required') {
        $requiredTotal += $files.Count
        $requiredPresent += $groupPresent
        $requiredFailed += $groupFailed
    }
    else {
        $recommendedTotal += $files.Count
        $recommendedPresent += $groupPresent
        $recommendedFailed += $groupFailed
    }

    $groupResults += [pscustomobject]@{
        id = [string]$group.id
        title = [string]$group.title
        severity = $severity
        total = $files.Count
        present = $groupPresent
        failed = $groupFailed
        files = $fileResults
    }
}

if ($requiredFailed -gt 0) {
    $exitCode = 1
}
elseif ($recommendedFailed -gt 0) {
    $exitCode = 2
}
else {
    $exitCode = 0
}

if ($Compact) {
    if ($exitCode -eq 0) {
        Write-Output 'OK: all manifest files are present.'
    }
    else {
        foreach ($wanted in @('required', 'recommended')) {
            $failed = @()
            foreach ($group in $groupResults) {
                if ($group.severity -ne $wanted) {
                    continue
                }

                foreach ($file in $group.files) {
                    if ($file.status -eq 'present') {
                        continue
                    }

                    if ($file.status -eq 'invalid') {
                        $failed += "$($file.name) (invalid)"
                    }
                    else {
                        $failed += $file.name
                    }
                }
            }

            if ($failed.Count -eq 0) {
                continue
            }

            $shown = @($failed | Select-Object -First $MaxList)
            $line = "Missing $wanted ($($failed.Count)): $($shown -join ', ')"
            if ($failed.Count -gt $shown.Count) {
                $line += " (+$($failed.Count - $shown.Count) more)"
            }

            Write-Output $line
        }
    }
}
else {
    Write-Output 'Original files check'
    Write-Output "  directory: $directory"
    Write-Output "  manifest:  $manifestPath (schema $($document.schema))"
    if (-not $directoryExists) {
        Write-Output '  the directory does not exist: every manifest file is reported as missing'
    }

    foreach ($group in $groupResults) {
        Write-Output ''
        Write-Output "[$($group.severity)] $($group.id) ($($group.title)): $($group.present)/$($group.total) present"

        foreach ($file in $group.files) {
            switch ($file.status) {
                'present' {
                    if ($file.detail) {
                        Write-Output "  present  $($file.name) ($($file.detail))"
                    }
                    else {
                        Write-Output "  present  $($file.name)"
                    }
                }
                'missing' {
                    Write-Output "  missing  $($file.name)"
                }
                default {
                    Write-Output "  invalid  $($file.name) ($($file.detail))"
                }
            }
        }
    }

    Write-Output ''
    Write-Output "Required:    $requiredPresent/$requiredTotal present, $requiredFailed failed"
    Write-Output "Recommended: $recommendedPresent/$recommendedTotal present, $recommendedFailed failed"

    switch ($exitCode) {
        0 { Write-Output 'Result: OK (all manifest files are present)' }
        1 { Write-Output 'Result: REQUIRED FILES ARE MISSING OR INVALID (exit 1)' }
        default { Write-Output 'Result: RECOMMENDED FILES ARE MISSING OR INVALID (exit 2)' }
    }
}

exit $exitCode
