# Native exercise on an interactive desktop. Use -Editor to open and close
# the real editor twice in an isolated profile. No other MouseFeat may be active.
[CmdletBinding()]
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\MouseFeat.exe'),
    [switch]$Editor,
    [switch]$Play,
    [switch]$MeasureCpu,
    [switch]$SkipProbe,
    [ValidateSet('Cat','Bird','Both')][string]$Pet='Cat'
)
$ErrorActionPreference = 'Stop'
$binary=Get-Item -LiteralPath $Exe
if (Get-Process -Name MouseFeat,MouseFeat.Studio -ErrorAction SilentlyContinue) {
    throw 'Please exit the other MouseFeat instance before starting this test.'
}
if (-not ('MouseFeatWindowTest' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class MouseFeatWindowTest {
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string name,string title);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window,out uint pid);
    [DllImport("user32")] static extern int GetWindowLong(IntPtr h,int index);
    [DllImport("user32")] static extern IntPtr SendMessageTimeout(IntPtr h,int message,IntPtr wp,IntPtr lp,uint flags,uint ms,out IntPtr result);
    [DllImport("user32")] static extern bool PostMessage(IntPtr h,int message,IntPtr wp,IntPtr lp);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h,out Box r);
    [StructLayout(LayoutKind.Sequential)] struct Box { public int x,y,right,bottom; }
    public static bool Exercise(uint pid,int shortcut,bool pointer,bool visible) {
        var h=Resident(pid);
        if(h==IntPtr.Zero || !PostMessage(h,0x0312,new IntPtr(shortcut),IntPtr.Zero))return false;
        for(int attempt=0;attempt<40;attempt++) {
            System.Threading.Thread.Sleep(25);
            var prop=FindWindow("MouseFeat.Target.3",null);
            uint owner;
            if(prop!=IntPtr.Zero && (GetWindowThreadProcessId(prop,out owner)==0 || owner!=pid))return false;
            if(IsWindowVisible(h)!=visible || IsWindowVisible(prop)!=pointer)continue;
            if(!pointer && visible && prop!=IntPtr.Zero)continue;
            if(!Check(h) || (pointer && !Check(prop)))return false;
            return true;
        }
        return false;
    }
    public static int Width(uint pid) {
        Box b;
        return GetWindowRect(Resident(pid),out b) ? b.right-b.x : 0;
    }
    public static IntPtr Resident(uint pid) {
        var h=FindWindow("MouseFeat.Resident.2",null);
        uint owner;
        return h!=IntPtr.Zero && GetWindowThreadProcessId(h,out owner)!=0 && owner==pid ? h : IntPtr.Zero;
    }
    public static bool Check(IntPtr h) {
        const int mask=0x080800A8; // TRANSPARENT, LAYERED, NOACTIVATE, TOOLWINDOW, TOPMOST
        IntPtr hit;
        return (GetWindowLong(h,-20)&mask)==mask && SendMessageTimeout(h,132,IntPtr.Zero,IntPtr.Zero,2,1000,out hit)!=IntPtr.Zero && hit.ToInt64()==-1;
    }
    public static bool Notify(IntPtr h,uint pid,int message) {
        uint owner;
        return GetWindowThreadProcessId(h,out owner)!=0 && owner==pid && PostMessage(h,message,IntPtr.Zero,IntPtr.Zero);
    }
}
'@
}
function Start-IsolatedResident([string]$Name,[string]$Flag) {
    $dir=Join-Path $PSScriptRoot ('..\build\native-test\'+[Guid]::NewGuid().ToString('N'))
    $dir=[IO.Directory]::CreateDirectory($dir).FullName
    $selected=if($Name -eq 'Bird'){[string][char]0x84DD + [char]0x7FBD}else{[string][char]0x58A8 + [char]0x56E2}
    $sleepDelay=if($MeasureCpu){3}else{12}
    $opts=@{Selected=$selected;Economy=$true;Sleep=$sleepDelay} | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $dir 'options.json'),$opts,[Text.UTF8Encoding]::new($false))
    $launch=[Diagnostics.ProcessStartInfo]::new($binary.FullName,$Flag)
    $launch.UseShellExecute=$false
    $launch.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $launch.WorkingDirectory=$binary.DirectoryName
    $launch.EnvironmentVariables['MOUSEFEAT_DATA']=$dir
    $p=[Diagnostics.Process]::Start($launch)
    try {
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 30
            $h=[MouseFeatWindowTest]::Resident($p.Id)
            if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 8) {throw 'Could not find the new native window.'}
        } while ($h -eq [IntPtr]::Zero)
        if(![MouseFeatWindowTest]::Check($h)){throw 'Native styles or HTTRANSPARENT test failed.'}
        if($Flag -eq '--probe') {
            $phases=@{}
            if($MeasureCpu) {
                # Probe motion lasts four seconds. An earlier nap gives us a long
                # interval of stillness before the diagnostic wake at second 20.
                foreach ($phase in @('Move','Sleep')){
                    $at=@{Move=0.45;Sleep=11.0}[$phase]
                    $duration=@{Move=3300;Sleep=8000}[$phase]
                    $delay=$at-$timer.Elapsed.TotalSeconds
                    if($delay -gt 0){Start-Sleep -Milliseconds ([int]($delay*1000))}
                    if($timer.Elapsed.TotalSeconds -gt $at+0.2){throw 'Missed measurement window.'}
                    $p.Refresh()
                    $cpu=$p.TotalProcessorTime.TotalMilliseconds
                    $start=$timer.Elapsed.TotalSeconds
                    Start-Sleep -Milliseconds $duration
                    $p.Refresh()
                    $sec=$timer.Elapsed.TotalSeconds-$start
                    $ms=$p.TotalProcessorTime.TotalMilliseconds-$cpu
                    $phases[$phase+'CpuMs']=[Math]::Round($ms,2)
                    $phases[$phase+'Seconds']=[Math]::Round($sec,3)
                    $phases[$phase+'CorePct']=[Math]::Round($ms/(10*$sec),3)
                }
            }
            if(!$p.WaitForExit(32000) -or $p.ExitCode -ne 0){throw 'Probe failed.'}
            $data=Get-Content -LiteralPath (Join-Path $dir 'probe.json') -Raw | ConvertFrom-Json
            $data | Add-Member NoteProperty Pet $Name
            foreach($item in $phases.GetEnumerator()){$data | Add-Member NoteProperty $item.Key $item.Value}
            $data
            if(!$data.raw_input -or !$data.woke -or !$data.freeze_at -or $data.freeze_at -gt ($sleepDelay+7.1) -or $data.sleep_redraws -ne 0) {
                throw 'Probe did not sleep, wake or register input correctly.'
            }
        } else {
            if($Play) {
                # Private test process only. Post WM_HOTKEY to this app's window
                # without sending input, changing the mouse or starting screen capture.
                Start-Sleep -Milliseconds 150
                $initial=[MouseFeatWindowTest]::Width($p.Id)
                $mode=$false
                $paused=$false
                foreach($key in @(1,3,3,4,6,7,2,2,8,1,1)){
                    if($key -eq 2){$paused=!$paused}
                    $visible=!$paused
                    if($key -eq 1){$mode=!$mode}
                    if($key -eq 8){$mode=$false}
                    if(![MouseFeatWindowTest]::Exercise($p.Id,$key,($visible -and $mode),$visible)){throw "Shortcut $key failed or unavailable."}
                    if($key -eq 7 -and [MouseFeatWindowTest]::Width($p.Id) -le $initial){throw 'Shoal window size did not change.'}
                }
                if([MouseFeatWindowTest]::Width($p.Id) -ne $initial){throw 'Original pet not restored.'}
                'PASS two click-through windows, target cycle, laser, school, pause, resume and disarm'
            }
            for($i=1;$Editor -and $i -le 2;$i++) {
                if(![MouseFeatWindowTest]::Notify($h,$p.Id,32809)){throw 'Studio request failed.'}
                $timer.Restart()
                do {
                    Start-Sleep -Milliseconds 100
                    $child=Get-Process -Name MouseFeat.Studio -ErrorAction SilentlyContinue | Where-Object {
                        $_.MainWindowHandle -ne [IntPtr]::Zero -and $_.Path -eq (Join-Path $binary.DirectoryName 'MouseFeat.Studio.exe')
                    } | Select-Object -First 1
                    if($timer.Elapsed.TotalSeconds -gt 12){throw 'No Studio window.'}
                } while(!$child)
                $owner=Get-CimInstance Win32_Process -Filter ("ProcessId = "+$child.Id) -Property ParentProcessId
                if($owner.ParentProcessId -ne $p.Id){throw 'Unrelated process. Aborting.'}
                [void]$child.Handle
                $child.Refresh()
                if(![MouseFeatWindowTest]::Notify($child.MainWindowHandle,$child.Id,16)){throw 'Editor window changed before close.'}
                if(!$child.WaitForExit(5500)){
                    $child.Refresh()
                    throw "Editor close timeout. Current window: $($child.MainWindowTitle)"
                }
                if($child.ExitCode -ne 0){throw "Unexpected editor exit code: $($child.ExitCode)"}
                $child.Dispose()
                Start-Sleep -Milliseconds 300
                $p.Refresh()
                if($p.HasExited -or ![MouseFeatWindowTest]::Check($h)){throw 'Failed to return to resident.'}
                [pscustomobject]@{Cycle=$i;EditorExited=$true;PrivateMiB=[math]::Round($p.PrivateMemorySize64/1MB,2)}
            }
            if(![MouseFeatWindowTest]::Notify($h,$p.Id,16) -or !$p.WaitForExit(3000) -or $p.ExitCode -ne 0){
                throw 'Resident did not exit gracefully.'
            }
        }
    } finally {
        if(!$p.HasExited){$p.Kill();[void]$p.WaitForExit(3000)}
        $p.Dispose()
    }
}
if (!$SkipProbe) {
    if ($Pet -ne 'Bird') {Start-IsolatedResident Cat '--probe'}
    if ($Pet -ne 'Cat') {Start-IsolatedResident Bird '--probe'}
}
if ($Editor -or $Play) {Start-IsolatedResident Cat '--tray'}
