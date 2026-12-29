# Run on an interactive Windows desktop with MouseFeat closed. Leave mouse and keyboard idle.
# .\tools\MeasureResident.ps1 -Exe .\dist\MouseFeat.exe -Pet Both | Format-Table
# Reports the real --tray process. It never moves the cursor or sends input.
[CmdletBinding()]
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\MouseFeat.exe'),
    [ValidateSet('Cat','Bird','Both')][string]$Pet = 'Both',
    [ValidateRange(8,120)][int]$SleepSeconds = 16
)
$ErrorActionPreference = 'Stop'
$binary = Get-Item -LiteralPath $Exe
$version = $binary.VersionInfo.FileVersion
$root = Join-Path $PSScriptRoot '..\build\resident-bench'
if (-not ('MouseFeatBenchmark' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MouseFeatBenchmark {
    delegate bool Visit(IntPtr h,IntPtr p);
    [DllImport("user32")] static extern bool EnumWindows(Visit visit,IntPtr data);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern int GetWindowLong(IntPtr h,int index);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
    [DllImport("user32")] public static extern int GetGuiResources(IntPtr h,int flags);
    [StructLayout(LayoutKind.Sequential)] struct Last {public uint Size, Time;}
    [DllImport("user32")] static extern bool GetLastInputInfo(ref Last last);
    public static uint LastInput() {
        var last=new Last {Size=8};
        if(!GetLastInputInfo(ref last)) throw new InvalidOperationException("No input status");
        return last.Time;
    }
    public static bool Ready(uint pid) {
        bool found=false;
        EnumWindows(delegate(IntPtr h,IntPtr unused) {
            uint owner;
            GetWindowThreadProcessId(h,out owner);
            const int mask=0x08080000; // WS_EX_NOACTIVATE | WS_EX_LAYERED
            found=owner==pid && IsWindowVisible(h) && (GetWindowLong(h,-20)&mask)==mask;
            return !found;
        },IntPtr.Zero);
        return found;
    }
}
'@
}

function Measure-MouseFeatResident([string]$Animal) {
    $signal = $null
    if ([Threading.EventWaitHandle]::TryOpenExisting('Local\MouseFeat.Open.1',[ref]$signal)) {
        $signal.Dispose()
        throw 'Existing MouseFeat instance detected. No benchmark started.'
    }
    if (Get-Process -Name MouseFeat -ErrorAction SilentlyContinue) {
        throw 'Existing MouseFeat process detected. No benchmark started.'
    }
    $data = Join-Path $root ([Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($data)
    $name = if ($Animal -eq 'Cat') { [string][char]0x58A8 + [char]0x56E2 } else { [string][char]0x84DD + [char]0x7FBD }
    $prefs = @{Selected=$name; Size=100; Distance=12; Response=70; Sleep=12; Outline=$true; Gestures=$true}
    [IO.File]::WriteAllText((Join-Path $data 'options.json'),($prefs | ConvertTo-Json -Compress),[Text.UTF8Encoding]::new($false))
    $start = [Diagnostics.ProcessStartInfo]::new($binary.FullName,'--tray')
    $start.UseShellExecute = $false
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    $start.WorkingDirectory = $binary.DirectoryName
    $start.EnvironmentVariables['MOUSEFEAT_DATA'] = $data
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($start)
    try {
        while (-not [MouseFeatBenchmark]::Ready($process.Id)) {
            if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 15) {
                throw 'No visible click-through overlay in the launched process.'
            }
            Start-Sleep -Milliseconds 15
        }
        $readyMs = [Math]::Round($clock.Elapsed.TotalMilliseconds)
        $idleSince = [MouseFeatBenchmark]::LastInput()
        $clock.Restart()
        # Process start (including startup CPU), 8s awake and 16s asleep by default.
        foreach ($phase in @('Startup','Awake','Sleep')) {
            $offset = @{Startup=0; Awake=3; Sleep=17}[$phase]
            $duration = @{Startup=0; Awake=8; Sleep=$SleepSeconds}[$phase]
            $delay = $offset - $clock.Elapsed.TotalSeconds
            if ($delay -gt 0) { Start-Sleep -Milliseconds ([int]($delay*1000)) }
            $process.Refresh()
            $cpuStart = if ($offset) { $process.TotalProcessorTime.TotalMilliseconds } else { 0 }
            $from = $clock.Elapsed.TotalSeconds
            $samples = do {
                if ($process.HasExited) {throw 'Benchmark process ended early.'}
                $process.Refresh()
                [pscustomobject]@{Working=$process.WorkingSet64; Private=$process.PrivateMemorySize64; Gdi=[MouseFeatBenchmark]::GetGuiResources($process.Handle,0)}
                if ($duration) { Start-Sleep -Milliseconds 250 }
            } while ($clock.Elapsed.TotalSeconds - $from -lt $duration)
            $process.Refresh()
            $elapsed = if ($offset) { $clock.Elapsed.TotalSeconds - $from } else { $readyMs/1000.0 }
            $cpuMs = $process.TotalProcessorTime.TotalMilliseconds - $cpuStart
            if (-not [MouseFeatBenchmark]::Ready($process.Id)) { throw 'Overlay disappeared during sampling.' }
            [pscustomobject]@{
                Version=$version; Pet=$Animal; Phase=$phase; ReadyMs=$readyMs; Seconds=[Math]::Round($elapsed,3)
                WorkingMiB=[Math]::Round(($samples | Measure-Object Working -Average).Average/1MB,2)
                PrivateMiB=[Math]::Round(($samples | Measure-Object Private -Average).Average/1MB,2)
                GdiPeak=($samples | Measure-Object Gdi -Maximum).Maximum
                CpuMs=[Math]::Round($cpuMs,2)
                CorePct=[Math]::Round($cpuMs/(10*$elapsed),3)
                Uninterrupted=($idleSince -eq [MouseFeatBenchmark]::LastInput())
            }
        }
    } finally {
        # Never look up a process by name or by PID to end it. Keep the original child handle.
        if (-not $process.HasExited) { $process.Kill(); [void]$process.WaitForExit(3000) }
        $process.Dispose()
    }
}
if ($Pet -ne 'Bird') { Measure-MouseFeatResident Cat }
if ($Pet -ne 'Cat') { Measure-MouseFeatResident Bird }
