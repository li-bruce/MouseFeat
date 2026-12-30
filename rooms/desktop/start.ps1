param(
    [string] $Room = '',
    [string] $Name = 'Desktop',
    [ValidateRange(0,2)][int] $Pet = 0,
    [string] $Server = 'http://127.0.0.1:8765',
    [switch] $Probe
)
$ErrorActionPreference = 'Stop'
$fx = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$source = Join-Path $PSScriptRoot 'RoomDesktop.cs'
$sprites = Join-Path $PSScriptRoot '..\..\examples\ink-cat-2d.zip'
$exe = Join-Path $PSScriptRoot 'MouseFeatRooms.exe'
if (!(Test-Path $exe) -or (Get-Item $source, $sprites | Where-Object LastWriteTimeUtc -gt (Get-Item $exe).LastWriteTimeUtc)) {
    & "$fx\csc.exe" /nologo /optimize+ /codepage:65001 /target:exe "/out:$exe" "/resource:$sprites,ink.zip" `
        "/lib:$fx\WPF" /r:WindowsBase.dll,PresentationCore.dll,PresentationFramework.dll,System.Xaml.dll `
        /r:System.IO.Compression.dll,System.Net.Http.dll,System.Web.Extensions.dll $source
    if ($LASTEXITCODE) { throw 'Room desktop compilation failed.' }
}
if (!$Room) { $Room = '-' }
& $exe $Server $Room $Name $Pet ([int]$Probe.IsPresent)
if ($LASTEXITCODE) { throw 'Room desktop stopped with an error.' }
