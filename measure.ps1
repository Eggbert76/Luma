<#
.SYNOPSIS
Measures one or two Fynvi builds on this PC with the same automated steps.

.DESCRIPTION
Both builds must include the timing in src/timing.rs, and use the
playback engine of the installed Fynvi unless they have their own beside them.
Sign in to Fynvi first, close it, and leave the PC alone while this runs.

Each run uses a temporary copy of your Fynvi profile, deleted afterwards, with
Discord and Trakt turned off. Your own settings are not changed.
Playback resumes the first Continue watching title for about 15 seconds. That is
reported to Jellyfin and can move its saved position by a few seconds.
Use -SkipPlayback to leave it out.

The output holds timings and hardware names only: no titles, addresses or accounts.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File measure.ps1 -Baseline .\4.4\Fynvi.exe -Candidate .\4.5\Fynvi.exe
#>
param(
    [Parameter(Mandatory)][string]$Baseline,
    [string]$Candidate,
    [ValidateSet(1, 3, 5, 7, 9)][int]$Runs = 5,
    [int]$SettleSeconds = 10,
    [int]$IdleSeconds = 30,
    [switch]$SkipPlayback,
    [string]$Output = (Join-Path $PSScriptRoot ('outputs\measure-{0:yyyyMMdd-HHmmss}' -f (Get-Date)))
)
$ErrorActionPreference = 'Stop'
$culture = [Globalization.CultureInfo]::InvariantCulture

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class FynviWindow {
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int b, uint flags);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    struct Rect { public int Left, Top, Right, Bottom; }
    public static IntPtr Find(int pid) {
        IntPtr h = IntPtr.Zero;
        while ((h = FindWindowExW(IntPtr.Zero, h, "FynviWindow", null)) != IntPtr.Zero) {
            uint owner;
            GetWindowThreadProcessId(h, out owner);
            if (owner == pid) return h;
        }
        return IntPtr.Zero;
    }
    // Real pixels, whatever the display scaling: Fynvi lays out in pixels.
    public static bool Resize(IntPtr h, int w, int b) {
        SetThreadDpiAwarenessContext(new IntPtr(-2));
        SetWindowPos(h, IntPtr.Zero, 20, 20, w, b, 0x14);
        Rect r;
        return GetClientRect(h, out r) && r.Right == w && r.Bottom == b;
    }
    public static void Click(IntPtr h, int x, int y) { PostMessageW(h, 0x202, IntPtr.Zero, new IntPtr(y << 16 | x)); }
    public static void Wheel(IntPtr h, int delta) { PostMessageW(h, 0x20A, new IntPtr(delta << 16), IntPtr.Zero); }
    public static void Key(IntPtr h, int key) { PostMessageW(h, 0x100, new IntPtr(key), IntPtr.Zero); }
    public static void Close(IntPtr h) { PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
    public static bool CtrlR(IntPtr h) {
        SetForegroundWindow(h);
        System.Threading.Thread.Sleep(300);
        if (GetForegroundWindow() != h) return false;
        keybd_event(0x11, 0, 0, UIntPtr.Zero);
        keybd_event(0x52, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(50);
        keybd_event(0x52, 0, 2, UIntPtr.Zero);
        keybd_event(0x11, 0, 2, UIntPtr.Zero);
        return true;
    }
}
'@

# Navigation centres in a 1440 x 900 window (Ui::navigation).
$width = 1440; $height = 900
$homeTab = 228, 38
$moviesTab = 323, 38

function Read-Marks([string]$Path) {
    if (!(Test-Path $Path)) { return }
    foreach ($line in Get-Content $Path) {
        $part = $line.Split(' ')
        # The last line can be half written while Fynvi is running.
        if ($part.Count -eq 3 -and $part[2]) {
            [pscustomobject]@{ Ms = [long]$part[0] / 1000; Code = $part[1]; Value = [long]$part[2] / 1000 }
        }
    }
}
function Wait-Mark([string]$Path, [string]$Code, [int]$Count, [int]$Seconds, [string]$Problem) {
    $until = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $until) {
        $codes = @(Read-Marks $Path | ForEach-Object Code)
        if (@($codes -eq $Code).Count -ge $Count) { return }
        if ($codes -contains 'load_failed') { throw 'Fynvi could not load from Jellyfin. Check the server and try again.' }
        Start-Sleep -Milliseconds 100
    }
    throw $Problem
}
function Get-Percentile($Values, [double]$Part) {
    $sorted = @($Values | Where-Object { $null -ne $_ } | Sort-Object)
    if ($sorted.Count) { $sorted[[int][Math]::Floor(($sorted.Count - 1) * $Part)] }
}
function Get-GpuSample([int]$Id) {
    # Counter names are English only; figures stay blank on other systems.
    try {
        $set = (Get-Counter '\GPU Engine(*)\Utilization Percentage', '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue).CounterSamples |
            Where-Object InstanceName -like "pid_${Id}_*"
        if (!$set) { return }
        [pscustomobject]@{
            Load = ($set | Where-Object Path -like '*utilization percentage' | Measure-Object CookedValue -Sum).Sum
            Memory = ($set | Where-Object Path -like '*dedicated usage' | Measure-Object CookedValue -Sum).Sum / 1MB
        }
    } catch { }
}
function Get-Figures($Marks) {
    $figures = [ordered]@{}
    $first = { param($codes, $after) $Marks | Where-Object { $_.Code -in $codes -and $_.Ms -ge $after } | Select-Object -First 1 }
    $painted = 'frame', 'scroll'
    $loads = @($Marks | Where-Object Code -eq 'load_start')
    $figures['Window shown (ms)'] = (& $first 'window_shown' 0).Ms
    $figures['Home loaded, behind the splash (ms)'] = (& $first 'load_done' 0).Ms
    $content = (& $first ('load_cached', 'load_done') 0).Ms
    $splash = & $first 'splash_done' 0
    if ($splash) { $content = [Math]::Max($content, $splash.Ms) }
    $figures['Home ready (ms)'] = (& $first $painted $content).Ms
    $opened = $loads[1].Ms
    $titles = (& $first ('load_cached', 'load_done') $opened).Ms
    $figures['Movies first titles (ms)'] = (& $first $painted $titles).Ms - $opened
    $figures['Movies up to date (ms)'] = (& $first $painted (& $first 'load_done' $opened).Ms).Ms - $opened

    # Only gaps between two frames of the same scroll count as frame times.
    $frames = @($Marks | Where-Object Code -in $painted)
    $gaps = for ($i = 1; $i -lt $frames.Count; $i++) {
        if ($frames[$i].Code -eq 'scroll' -and $frames[$i - 1].Code -eq 'scroll') { $frames[$i].Ms - $frames[$i - 1].Ms }
    }
    $draws = $frames | Where-Object Code -eq 'scroll' | ForEach-Object Value
    $figures['Scroll frame time, median (ms)'] = Get-Percentile $gaps 0.5
    $figures['Scroll frame time, 95th percentile (ms)'] = Get-Percentile $gaps 0.95
    $figures['Scroll frame time, worst (ms)'] = Get-Percentile $gaps 1
    $figures['Scroll drawing, median (ms)'] = Get-Percentile $draws 0.5
    $figures['Scroll drawing, 95th percentile (ms)'] = Get-Percentile $draws 0.95

    $delay = { param($mark) $ready = & $first 'play_ready' $mark.Ms; if ($ready) { $ready.Ms - $mark.Ms } }
    $play = & $first 'play_request' 0
    if ($play) {
        $figures['Playback start (ms)'] = & $delay $play
        $figures['Seek (ms)'] = Get-Percentile ($Marks | Where-Object Code -eq 'seek' | ForEach-Object { & $delay $_ }) 0.5
    }
    $figures
}
function Measure-Run([string]$Exe, [string]$Timing) {
    Remove-Item (Join-Path $work 'live') -Recurse -Force -ErrorAction SilentlyContinue
    Copy-Item (Join-Path $work 'pristine') (Join-Path $work 'live') -Recurse
    $real = $env:LOCALAPPDATA
    try {
        $env:LOCALAPPDATA = Join-Path $work 'live'
        $env:FYNVI_TIMING = $Timing
        $app = Start-Process $Exe -PassThru
    } finally {
        $env:LOCALAPPDATA = $real
        $env:FYNVI_TIMING = $null
    }
    try {
        Wait-Mark $Timing 'window_shown' 1 30 'This build has no timing support, or did not open.'
        Wait-Mark $Timing 'load_start' 1 5 'Fynvi is not signed in. Open Fynvi, sign in, close it and try again.'
        Wait-Mark $Timing 'load_done' 1 60 'Home did not finish loading.'
        $window = [FynviWindow]::Find($app.Id)
        if (![FynviWindow]::Resize($window, $width, $height)) { throw "This needs a display with room for a $width x $height window." }
        Start-Sleep 5
        [FynviWindow]::Click($window, $moviesTab[0], $moviesTab[1])
        Wait-Mark $Timing 'load_done' 2 60 'The Movies page did not open.'
        Start-Sleep $SettleSeconds

        # Movies has no video preview, so this is Fynvi doing nothing.
        $app.Refresh()
        $cpu = $app.TotalProcessorTime.TotalMilliseconds
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $gpu = @(while ($clock.Elapsed.TotalSeconds -lt $IdleSeconds) { Get-GpuSample $app.Id; Start-Sleep 1 })
        $app.Refresh()
        $gpuLoad = $gpuMemory = $null
        if ($gpu.Count) {
            $gpuLoad = ($gpu | Measure-Object Load -Average).Average
            $gpuMemory = ($gpu | Measure-Object Memory -Average).Average
        }
        $extra = [ordered]@{
            'Idle CPU (% of one core)' = ($app.TotalProcessorTime.TotalMilliseconds - $cpu) / $clock.Elapsed.TotalMilliseconds * 100
            'Idle GPU (%)' = $gpuLoad
            'GPU memory (MB)' = $gpuMemory
            'Idle memory, working set (MB)' = $app.WorkingSet64 / 1MB
            'Idle memory, private (MB)' = $app.PrivateMemorySize64 / 1MB
        }

        $cpu = $app.TotalProcessorTime.TotalMilliseconds
        $clock.Restart()
        foreach ($delta in -120, 120, -120, 120) {
            foreach ($notch in 1..10) { [FynviWindow]::Wheel($window, $delta); Start-Sleep -Milliseconds 60 }
            Start-Sleep -Milliseconds 800
        }
        $app.Refresh()
        $extra['CPU while scrolling (% of one core)'] = ($app.TotalProcessorTime.TotalMilliseconds - $cpu) / $clock.Elapsed.TotalMilliseconds * 100
        $extra['Memory after scrolling, private (MB)'] = $app.PrivateMemorySize64 / 1MB

        if (!$SkipPlayback) {
            [FynviWindow]::Click($window, $homeTab[0], $homeTab[1])
            Wait-Mark $Timing 'load_done' 3 60 'Home did not reopen.'
            Start-Sleep 2
            if (![FynviWindow]::CtrlR($window)) { throw 'Another window took the focus. Leave the PC alone during the run.' }
            Wait-Mark $Timing 'play_request' 1 5 'Nothing to resume. Start any film, watch a minute, stop, and try again, or use -SkipPlayback.'
            Wait-Mark $Timing 'play_ready' 1 60 'Playback did not start.'
            Start-Sleep 4
            # Forward once and back twice, so the saved position barely moves.
            foreach ($key in 39, 37, 37) { [FynviWindow]::Key($window, $key); Start-Sleep 3 }
        }
        [FynviWindow]::Close($window)
        if (!$app.WaitForExit(20000)) { throw 'Fynvi did not close.' }
    } finally {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
    }
    $figures = Get-Figures @(Read-Marks $Timing)
    foreach ($name in $extra.Keys) { $figures[$name] = $extra[$name] }
    $figures
}

if (Get-Process Fynvi -ErrorAction SilentlyContinue) { throw 'Close Fynvi first.' }
$builds = [ordered]@{ Baseline = (Resolve-Path $Baseline).Path }
if ($Candidate) { $builds['Candidate'] = (Resolve-Path $Candidate).Path }
$hashes = @{}
foreach ($name in $builds.Keys) { $hashes[$name] = (Get-FileHash $builds[$name]).Hash }
$profileName = @('Fynvi', 'Luma') | Where-Object { Test-Path (Join-Path $env:LOCALAPPDATA $_) } | Select-Object -First 1
if (!$profileName) { throw 'Fynvi is not signed in. Open Fynvi, sign in, close it and try again.' }

$null = New-Item $Output -ItemType Directory -Force
$Output = (Resolve-Path $Output).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('fynvi-measure-' + [guid]::NewGuid())
$rows = New-Object Collections.Generic.List[object]
try {
    $pristine = Join-Path $work "pristine\$profileName"
    $null = New-Item $pristine -ItemType Directory
    # Unsent watch positions stay behind, so a run can never send an old one.
    Get-ChildItem (Join-Path $env:LOCALAPPDATA $profileName) |
        Where-Object Name -notin 'Runtime', 'Releases', 'Updates', 'Diagnostics', 'JellyfinWeb', 'SeerrWeb' |
        Where-Object Name -notlike 'pending-progress-*' |
        Copy-Item -Destination $pristine -Recurse
    $options = Join-Path $pristine 'options.json'
    if (Test-Path $options) {
        $config = [IO.File]::ReadAllText($options) | ConvertFrom-Json
        foreach ($name in 'discord', 'trakt_sync') { $config | Add-Member $name $false -Force }
        $config.PSObject.Properties.Remove('updates')
        [IO.File]::WriteAllText($options, ($config | ConvertTo-Json -Depth 100))
    }
    foreach ($name in @($builds.Keys)) {
        $folder = New-Item (Join-Path $work $name) -ItemType Directory
        foreach ($file in 'libmpv-2.dll', 'WebView2Loader.dll') {
            $found = @((Split-Path $builds[$name]), (Join-Path $env:ProgramFiles 'Fynvi')) |
                ForEach-Object { Join-Path $_ $file } | Where-Object { Test-Path $_ } | Select-Object -First 1
            if (!$found) { throw "$file was not found. Install Fynvi first." }
            Copy-Item $found $folder
        }
        Copy-Item $builds[$name] (Join-Path $folder 'Fynvi.exe')
        $builds[$name] = Join-Path $folder 'Fynvi.exe'
    }
    # Alternate builds so a slow spell on the PC or server affects both.
    foreach ($run in 1..$Runs) {
        foreach ($name in $builds.Keys) {
            Write-Host "Run $run of ${Runs}: $name"
            $figures = Measure-Run $builds[$name] (Join-Path $Output "$name-$run.txt")
            foreach ($figure in $figures.Keys) {
                $rows.Add([pscustomobject]@{ Build = $name; Run = $run; Figure = $figure; Value = $figures[$figure] })
            }
        }
    }
} finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path $work) { Write-Warning "Delete this folder yourself, it holds a copy of your Fynvi sign-in: $work" }
}

$rows | Export-Csv (Join-Path $Output 'runs.csv') -NoTypeInformation -Encoding UTF8
$format = { param($value) if ($null -eq $value) { 'not measured' } else { ([double]$value).ToString('0.00', $culture) } }
$text = @('# Fynvi measurements', '', "Median of $Runs runs per build, with the lowest and highest run in brackets.", '')
$text += '| Figure | ' + ($builds.Keys -join ' | ') + ' |'
$text += '| --- |' + (' ---: |' * $builds.Count)
foreach ($figure in $rows | Select-Object -ExpandProperty Figure -Unique) {
    $cells = foreach ($name in $builds.Keys) {
        $values = @($rows | Where-Object { $_.Build -eq $name -and $_.Figure -eq $figure } | ForEach-Object Value)
        $middle = Get-Percentile $values 0.5
        if ($null -eq $middle) { 'not measured' }
        else { '{0} ({1} to {2})' -f (& $format $middle), (& $format (Get-Percentile $values 0)), (& $format (Get-Percentile $values 1)) }
    }
    $text += "| $figure | " + ($cells -join ' | ') + ' |'
}
$text += '', 'Frame times are when Fynvi hands a frame to Windows, not when the monitor shows it.', ''
foreach ($name in $builds.Keys) { $text += "- $name SHA-256: $($hashes[$name])" }
try {
    $gpus = @(Get-CimInstance Win32_VideoController)
    $text += "- Processor: $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
    $text += "- Graphics: $(($gpus | ForEach-Object Name) -join ', ')"
    $text += "- Refresh rate: $(($gpus | Where-Object CurrentRefreshRate | ForEach-Object CurrentRefreshRate) -join ', ') Hz"
    $text += "- Memory: $([Math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)) GB"
    $text += "- Windows: $([Environment]::OSVersion.Version)"
} catch { $text += '- Hardware details were not available.' }
$text | Set-Content (Join-Path $Output 'summary.md') -Encoding UTF8
$text | Write-Host
Write-Host "Saved in $Output"
