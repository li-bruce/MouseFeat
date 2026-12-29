# Compare Windows builds with a synthetic chase, sleep and a single ball action.
# Run with the resident closed. No clicks, mouse movement or personal files.
[CmdletBinding()]
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\MouseFeat.exe'),
    [ValidateSet('2D','3D','Both')][string]$Pet='Both'
)
$ErrorActionPreference='Stop'
$binary=Get-Item -LiteralPath $Exe
$root=Join-Path $PSScriptRoot '..\build'
$prior=$env:MOUSEFEAT_DATA
if(Get-Process -Name MouseFeat -ErrorAction SilentlyContinue){throw 'Close MouseFeat before starting the isolated probe.'}
try {
    foreach($model in @($false,$true)) {
        if(($model -and $Pet -eq '2D') -or (!$model -and $Pet -eq '3D')){continue}
        $path=(New-Item -ItemType Directory -Path (Join-Path $root ("probe-"+[guid]::NewGuid().ToString('N')))).FullName
        $cfg=@{Selected='墨团';Cat3D=$model;FreeMode=1;FreeDelay=7;FreeInterval=3;Size=100;Outline=$true;Economy=$true;Sleep=3;LookWeight=0;StretchWeight=0;GroomWeight=0;PlayWeight=0;ArchWeight=0;BallWeight=1;LickWeight=0}
        if($model){$cfg.CatRig=Get-Content -LiteralPath (Join-Path $PSScriptRoot '../examples/ink-cat.rig.json') -Raw -Encoding UTF8}
        [IO.File]::WriteAllText((Join-Path $path 'options.json'),($cfg|ConvertTo-Json -Compress),[Text.UTF8Encoding]::new($false))
        $env:MOUSEFEAT_DATA=$path
        $process=Start-Process -FilePath $binary.FullName -ArgumentList '--probe','--probe-activity' -WorkingDirectory $binary.DirectoryName -PassThru -WindowStyle Hidden
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $private=0L
        $working=0L
        $count=0
        $busySeconds=0.
        $motionWall=0.
        $last=0.
        $cpu=0.
        while(!$process.WaitForExit(250)){
            $process.Refresh()
            if($process.HasExited){break}
            $now=$watch.Elapsed.TotalSeconds
            $cpu=$process.TotalProcessorTime.TotalSeconds
            if($now -lt 4.0){$busySeconds=$cpu;$motionWall=$now}
            $private=[math]::Max($private,$process.PrivateMemorySize64)
            $working=[math]::Max($working,$process.WorkingSet64)
            $last=$now
            $count++
            if($now -gt 32){throw 'Probe timeout'}
        }
        if($process.ExitCode -ne 0 -or $count -lt 2){throw 'Probe failed'}
        $stats=Get-Content -LiteralPath (Join-Path $path 'probe.json') -Raw|ConvertFrom-Json
        # CPU is normalized to one logical processor, not the whole machine.
        $measured=[ordered]@{
            version=$binary.VersionInfo.FileVersion
            cat3D=$model
            samples=$count
            private_peak_mib=[math]::Round($private/1MB,2)
            working_peak_mib=[math]::Round($working/1MB,2)
            cpu_one_core_pct=[math]::Round(100*$cpu/$last,2)
            chase_cpu_one_core_pct=[math]::Round(100*$busySeconds/$motionWall,2)
            stats=$stats
        }
        $result=$measured|ConvertTo-Json -Depth 3 -Compress
        [IO.File]::WriteAllText((Join-Path $path 'measurement.json'),$result)
        $result
        if(!$stats.woke -or $stats.free_frames -lt 50 -or $stats.sleep_redraws -gt 0){throw 'Wake or sleep regression'}
    }
} finally {$env:MOUSEFEAT_DATA=$prior}
