# net-ui-frames.ps1 - frame-pair capture and the run summary of the two-window
# network UI playtest (net-ui.ps1).
#
# Dot-sourced by net-ui.ps1, so every function here runs in that script's scope
# and shares $OutDir, $FullCapture, $script:inst, $script:ledger and Write-Log.
#
# Owner requirement: every stage of the match captures BOTH real windows,
# named `NN-<slug>-host.png` / `NN-<slug>-join.png`, and the run ends with a
# `summary.txt` that lists the frame order, what each window shows and the
# process exit code.

# A fresh frame ledger for one run (one entry per captured step).
function Initialize-CaptureLedger {
    $script:ledger = New-Object System.Collections.ArrayList
}

# Frame path of one window: `NN-<slug>-<who>.png` in full-capture mode, the
# historical `step-NN-<who>.png` otherwise.
function Get-CapturePath([string]$number, [string]$slug, [string]$who) {
    if ($FullCapture) {
        return (Join-Path $OutDir ("{0}-{1}-{2}.png" -f $number, $slug, $who))
    }
    return (Join-Path $OutDir ("step-{0}-{1}.png" -f $number, $who))
}

# Bright pixels of the start-phase viewport (CargoMenu / landing map / result
# table). The dark fallback frame of the start-phase sink is RGB 12..18 there.
function Measure-StartPhaseBright([string]$path, $instance) {
    $view = $script:mapView
    return [Cap]::CountBright($path,
        [int][math]::Round($view.X * $instance.Sx),
        [int][math]::Round($view.Y * $instance.Sy),
        [int][math]::Round($view.W * $instance.Sx),
        [int][math]::Round($view.H * $instance.Sy), 90)
}

# Captures BOTH client areas as one numbered step and records what each window
# showed. The record goes to `$script:lastFrame` (the callers assign it), so a
# capture never leaks an object into the console log.
function Capture-Pair {
    param(
        [string]$Slug,
        [string]$Label,
        [string]$HostDesc = '',
        [string]$JoinDesc = ''
    )
    if (-not $Slug) { $Slug = 'screen' }
    $script:step++
    $number = $script:step.ToString('00')
    $hostPath = Get-CapturePath $number $Slug 'host'
    $joinPath = Get-CapturePath $number $Slug 'join'

    # Both windows stay HWND_TOPMOST for the whole run (net-ui Place-Windows),
    # so a client-area capture cannot show the other client.
    [Cap]::Shot($script:inst['host'].Hwnd, $hostPath) | Out-Null
    [Cap]::Shot($script:inst['join'].Hwnd, $joinPath) | Out-Null

    $hostMarkers = Test-SessionFrame $hostPath $script:inst['host']
    $joinMarkers = Test-SessionFrame $joinPath $script:inst['join']
    $hostLook = Get-EndTurnLook 'host' $hostPath
    $joinLook = Get-EndTurnLook 'join' $joinPath
    $hostBright = Measure-StartPhaseBright $hostPath $script:inst['host']
    $joinBright = Measure-StartPhaseBright $joinPath $script:inst['join']

    if (-not $HostDesc) { $HostDesc = $Label }
    if (-not $JoinDesc) { $JoinDesc = $Label }

    Write-Log "STEP ${number}: $Label"
    Write-Log "  host: $hostPath"
    Write-Log "  join: $joinPath"
    Write-Log ("  session HUD markers: host={0}/7 join={1}/7 (bright host={2} join={3})" -f `
        $hostMarkers, $joinMarkers, $hostBright, $joinBright)
    Write-Log ("  End Turn: host[{0}] join[{1}]" -f `
        (Format-EndTurnLook $hostLook), (Format-EndTurnLook $joinLook))

    $entry = [pscustomobject]@{
        Step        = $number
        Slug        = $Slug
        Label       = $Label
        HostPath    = $hostPath
        JoinPath    = $joinPath
        HostDesc    = $HostDesc
        JoinDesc    = $JoinDesc
        HostMarkers = $hostMarkers
        JoinMarkers = $joinMarkers
        HostBright  = $hostBright
        JoinBright  = $joinBright
        HostLook    = $hostLook
        JoinLook    = $joinLook
    }
    [void]$script:ledger.Add($entry)
    $script:lastFrame = $entry
}

# A frame path relative to the repository root (the summary stays portable).
function Get-RelativeFramePath([string]$path) {
    $root = $script:repoRoot
    if ($root -and $path.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)) {
        return $path.Substring($root.Length).TrimStart('\', '/')
    }
    return $path
}

# Writes <out>\summary.txt: the ordered frame list, what each window showed, the
# gate verdicts and the process exit code (UTF-8 without BOM, per HR-1.2).
function Write-CaptureSummary([string]$path) {
    $lines = New-Object System.Collections.ArrayList
    $run = $script:runInfo

    [void]$lines.Add('M.A.X.: Beyond Rust Horizon - full two-window network UI playtest')
    [void]$lines.Add('=' * 78)
    [void]$lines.Add('')
    [void]$lines.Add('Run')
    [void]$lines.Add("  started:     $($run.Started)")
    [void]$lines.Add("  exe:         $(Get-RelativeFramePath $run.Exe)")
    [void]$lines.Add("  data:        $(Get-RelativeFramePath $run.Data)")
    [void]$lines.Add("  frames:      $(Get-RelativeFramePath $OutDir)")
    [void]$lines.Add("  options:     $($run.Options)")
    [void]$lines.Add('  windows:     2 (host = RED, guest = GREEN), 640x480 client area, --scale 1')
    [void]$lines.Add(("  captured:    {0} steps x 2 windows = {1} PNG" -f `
        $script:ledger.Count, ($script:ledger.Count * 2)))
    [void]$lines.Add("  exit code:   $($script:exitCode)")
    [void]$lines.Add('')

    [void]$lines.Add('Frame index (capture order)')
    [void]$lines.Add(("  {0}  {1,-32} {2,-34} {3}" -f 'NN', 'name', 'host frame', 'join frame'))
    foreach ($entry in $script:ledger) {
        [void]$lines.Add(("  {0}  {1,-32} {2,-34} {3}" -f `
            $entry.Step, $entry.Slug, (Split-Path -Leaf $entry.HostPath), (Split-Path -Leaf $entry.JoinPath)))
    }
    [void]$lines.Add('')

    [void]$lines.Add('Screen by screen')
    foreach ($entry in $script:ledger) {
        [void]$lines.Add(("  {0}  {1}" -f $entry.Step, $entry.Slug))
        [void]$lines.Add(("        host {0}" -f (Get-RelativeFramePath $entry.HostPath)))
        [void]$lines.Add(("             {0}" -f $entry.HostDesc))
        [void]$lines.Add(("        join {0}" -f (Get-RelativeFramePath $entry.JoinPath)))
        [void]$lines.Add(("             {0}" -f $entry.JoinDesc))
        [void]$lines.Add(("        evidence: HUD markers host={0}/7 join={1}/7; bright px host={2} join={3}; End Turn host[{4}] join[{5}]" -f `
            $entry.HostMarkers, $entry.JoinMarkers, $entry.HostBright, $entry.JoinBright,
            (Format-EndTurnLook $entry.HostLook), (Format-EndTurnLook $entry.JoinLook)))
    }
    [void]$lines.Add('')

    [void]$lines.Add('Landing screen content (measured on the captured frame)')
    if (-not $script:landingContent -or $script:landingContent.Count -eq 0) {
        [void]$lines.Add('  (no landing frame was measured)')
    } else {
        foreach ($key in @('host-landing', 'host-wait', 'join-landing', 'join-wait')) {
            $content = $script:landingContent[$key]
            if (-not $content) { continue }
            [void]$lines.Add(("  {0}: step {1} - map colours {2}, {3} marker {4} px, message {5} near-black px, HUD End Turn released={6}" -f `
                $key, $content.Step, $content.Colours, $content.MarkerName, $content.Marker, $content.Dark,
                $content.Look.Released))
        }
    }
    [void]$lines.Add('')

    [void]$lines.Add('Gates')
    foreach ($name in $script:gates.Keys) {
        [void]$lines.Add(("  {0,-34} {1}" -f $name, $script:gates[$name]))
    }
    [void]$lines.Add('')

    [void]$lines.Add("Exit code: $($script:exitCode)")
    [void]$lines.Add('')
    [void]$lines.Add('Frame naming: NN-<stage>-host.png is the host (RED) window,')
    [void]$lines.Add('NN-<stage>-join.png is the guest (GREEN) window; both are captured')
    [void]$lines.Add('at every stage, in the order listed above.')

    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllLines($path, [string[]]$lines, $utf8)
}
