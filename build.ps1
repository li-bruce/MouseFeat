param([switch]$Test,[switch]$Desktop,[switch]$Demo,[switch]$ChecksOnly,[switch]$Package,[switch]$Soak)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$fx = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$csc = Join-Path $fx 'csc.exe'
New-Item -ItemType Directory -Path 'build','dist' -Force | Out-Null
$refs = @('/nologo','/optimize+','/codepage:65001','/platform:x64','/win32manifest:src\app.manifest',
  '/r:System.dll','/r:System.Core.dll','/r:System.Web.Extensions.dll','/r:System.Drawing.dll','/r:System.Windows.Forms.dll',
  '/r:System.IO.Compression.dll','/r:System.IO.Compression.FileSystem.dll','/r:System.Xaml.dll',
  "/r:$fx\WPF\WindowsBase.dll","/r:$fx\WPF\PresentationCore.dll","/r:$fx\WPF\PresentationFramework.dll")
foreach ($item in (Get-ChildItem -LiteralPath 'pets' -File -Filter '*.pet.json')) { $refs += "/resource:$($item.FullName),$($item.Name)" }
foreach ($item in (Get-ChildItem -LiteralPath 'src\Studio' -File -Filter '*.xaml')) { $refs += "/resource:$($item.FullName),$($item.Name)" }
$bird = Get-Item -LiteralPath ('examples\' + [char]0x84DD + [char]0x7FBD + '.zip')
$refs += "/resource:$($bird.FullName),Bird.zip"
if (Test-Path 'templates') {
  $root = (Get-Item -LiteralPath 'templates').FullName
  foreach ($item in (Get-ChildItem -LiteralPath $root -File -Recurse)) {
    $name = $item.FullName.Substring($root.Length+1).Replace('\','/')
    $refs += "/resource:$($item.FullName),kit/templates/$name"
  }
}
if (Test-Path 'docs\ANIMATION.md') { $refs += '/resource:docs\ANIMATION.md,kit/docs/ANIMATION.md' }
$source = @((Get-ChildItem -LiteralPath 'src' -Filter '*.cs' -File -Recurse).FullName)
if ($Test -or $Desktop -or $Demo -or $ChecksOnly -or $Soak) {
  $checks = @((Get-ChildItem -LiteralPath 'tests' -Filter '*.cs' -File).FullName)
  & $csc @refs /target:exe /out:build\Checks.exe /main:MouseFeat.Checks @source @checks
  if ($LASTEXITCODE -ne 0) { throw 'Check build failed' }
  $flags = @()
  if ($Desktop) { $flags += '--desktop' }
  if ($Demo) { $flags += '--demo' }
  if ($Soak) { $flags += '--soak' }
  & '.\build\Checks.exe' @flags
  if ($LASTEXITCODE -ne 0) { throw 'Checks failed' }
}
if (!$ChecksOnly) {
  if (Test-Path 'src\app.ico') { $refs += '/win32icon:src\app.ico' }
  & $csc @refs /target:winexe /out:dist\MouseFeat.exe /main:MouseFeat.Program @source
  if ($LASTEXITCODE -ne 0) { throw 'MouseFeat build failed' }
  Get-Item 'dist\MouseFeat.exe' | Select-Object FullName,Length
  if ($Package) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $output = Join-Path $PSScriptRoot 'dist\MouseFeat-Windows-x64.zip'
    $file = [System.IO.File]::Create($output)
    try {
      $zip = [System.IO.Compression.ZipArchive]::new($file,[System.IO.Compression.ZipArchiveMode]::Create)
      try {
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $PSScriptRoot 'dist\MouseFeat.exe'),'MouseFeat.exe')
        $items = @(Get-Item -LiteralPath README.md,LICENSE) + @(Get-ChildItem -LiteralPath docs,templates,examples,pets -File -Recurse)
        foreach($item in $items) {
          $name = $item.FullName.Substring($PSScriptRoot.Length+1).Replace('\','/')
          [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$item.FullName,$name)
        }
      } finally { $zip.Dispose() }
    } finally { $file.Dispose() }
    Get-FileHash -LiteralPath $output
  }
}
