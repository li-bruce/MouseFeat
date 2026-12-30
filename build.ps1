param([switch]$Test,[switch]$Desktop,[switch]$Demo,[switch]$ChecksOnly,[switch]$Package,[switch]$Soak,[string]$OutputDirectory="dist")
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
# Embedded resources and ZIP entries are discovered from disk. Git ignore
# patterns alone cannot protect a local profile copied under a sample folder.
function Assert-PublicResource([string]$Name) {
  if ($Name -match '(?i)(^|[\\/])((\.?secrets|credentials)[\\/]|\.env(\.|$)|.*\.env$|(studio-api|api-settings|api-config|api-keys|credentials|secrets?|api|endpoint|model\.local)\.|.*\.local\.(json|toml|ya?ml)$|.*(credentials|secrets)\.json|.*\.(pem|p12|pfx|key)$)') {
    throw 'Local configuration cannot be embedded or packaged. Move the private file outside the asset folders.'
  }
}
foreach ($root in @('templates','pets','examples','docs')) {
  foreach ($entry in Get-ChildItem -LiteralPath $root -File -Recurse) {
    Assert-PublicResource $entry.FullName.Substring($PSScriptRoot.Length+1)
  }
}
function Invoke-MouseFeatCargo {
  $originalPath = $env:PATH
  $originalCargo = $env:CARGO_HOME
  $originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
  try {
    if (!(Get-Command cargo -ErrorAction SilentlyContinue)) {
      $localRust = Join-Path $PSScriptRoot 'build\rust'
      if (!(Test-Path -LiteralPath "$localRust\bin\cargo.exe")) { throw 'Install Rust stable for Windows x64 and add cargo to PATH.' }
      $env:PATH = "$localRust\bin;$localRust\lib\rustlib\x86_64-pc-windows-gnu\bin;$originalPath"
      $env:CARGO_HOME = Join-Path $PSScriptRoot 'build\cargo'
    }
    if ($args -contains '--release') {
      # Strip the local checkout and Cargo cache paths from panic locations.
      $flags = @()
      if ($originalFlags) { $flags += $originalFlags }
      elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Trim() -split '\s+' }
      $cache = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
      $flags += "--remap-path-prefix=$PSScriptRoot=."
      $flags += "--remap-path-prefix=$cache=/cargo"
      $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    }
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw 'Native build or check failed' }
  } finally {
    $env:PATH = $originalPath
    $env:CARGO_HOME = $originalCargo
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
  }
}
$fx = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
$csc = Join-Path $fx 'csc.exe'
$dist = (New-Item -ItemType Directory -Path $OutputDirectory -Force).FullName
New-Item -ItemType Directory -Path 'build' -Force | Out-Null
$refs = @('/nologo','/optimize+','/codepage:65001','/platform:x64','/win32manifest:src\app.manifest',
  '/r:System.dll','/r:System.Core.dll','/r:System.Security.dll','/r:System.Web.Extensions.dll','/r:System.Drawing.dll','/r:System.Windows.Forms.dll',
  '/r:System.IO.Compression.dll','/r:System.IO.Compression.FileSystem.dll','/r:System.Xaml.dll',
  "/r:$fx\WPF\WindowsBase.dll","/r:$fx\WPF\PresentationCore.dll","/r:$fx\WPF\PresentationFramework.dll")
foreach ($item in (Get-ChildItem -LiteralPath 'pets' -File -Filter '*.pet.json')) { $refs += "/resource:$($item.FullName),$($item.Name)" }
foreach ($item in (Get-ChildItem -LiteralPath 'src\Studio' -File -Filter '*.xaml')) { $refs += "/resource:$($item.FullName),$($item.Name)" }
$bird = Get-Item -LiteralPath ('examples\' + [char]0x84DD + [char]0x7FBD + '.zip')
$refs += "/resource:$($bird.FullName),Bird.zip"
$refs += '/resource:examples\ink-cat.rig.json,InkCatRig.json'
foreach($name in @('dog.glb','dog.blend','README.md')){
  $refs += "/resource:examples\dog\$name,kit/examples/dog/$name"
}
if(Test-Path 'docs\MODELS.md'){ $refs += '/resource:docs\MODELS.md,kit/docs/MODELS.md' }
$refs += '/resource:examples\ink-cat.rig.json,kit/examples/ink-cat.rig.json'
foreach($coat in @('cat-2d.pet.json','cat-3d.pet.json')){
  $refs += "/resource:examples\$coat,kit/examples/$coat"
}
foreach ($asset in @('ink-cat-2d.zip','ink-cat-2d-template.zip')) {
  $refs += "/resource:examples\$asset,kit/examples/$asset"
}
if (Test-Path 'templates') {
  $root = (Get-Item -LiteralPath 'templates').FullName
  foreach ($item in (Get-ChildItem -LiteralPath $root -File -Recurse | Where-Object { $_.Extension -ne '.pyc' })) {
    $name = $item.FullName.Substring($root.Length+1).Replace('\','/')
    $refs += "/resource:$($item.FullName),kit/templates/$name"
  }
}
if (Test-Path 'docs\ANIMATION.md') { $refs += '/resource:docs\ANIMATION.md,kit/docs/ANIMATION.md' }
foreach ($guide in @('EDITORS.md','TEMPLATES.md','FELINE.md','BINDINGS.md','STUDIO.md','AI.md','COAT.md',
    'studio-home.png','studio-create.png','studio-learn.png','studio-library.png','studio-actions.png',
    'studio-assistant.png','quiet-zone.png','studio-frame.png','rig-edit.png','coat-editor.png')) {
  if(Test-Path "docs\$guide") { $refs += "/resource:docs\$guide,kit/docs/$guide" }
}
$source = @((Get-ChildItem -LiteralPath 'src' -Filter '*.cs' -File -Recurse).FullName)
$target = Join-Path $PSScriptRoot 'build\target'
if ($Test) {
  Invoke-MouseFeatCargo test --locked --manifest-path native/Cargo.toml --target-dir $target
}
if ($Soak -and !$ChecksOnly) {
  Invoke-MouseFeatCargo test --release --locked --manifest-path native/Cargo.toml --target-dir $target '--' --ignored --nocapture
}
if ($ChecksOnly) {
  Invoke-MouseFeatCargo build --lib --release --locked --manifest-path native/Cargo.toml --target-dir $target
} else {
  Invoke-MouseFeatCargo build --release --locked --manifest-path native/Cargo.toml --target-dir $target
  Copy-Item -LiteralPath "$target\release\mousefeat_preview.dll" -Destination $dist -Force
}
Copy-Item -LiteralPath "$target\release\mousefeat_preview.dll" -Destination 'build' -Force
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
  & $csc @refs /target:winexe "/out:$dist\MouseFeat.Studio.exe" /main:MouseFeat.Program @source
  if ($LASTEXITCODE -ne 0) { throw 'MouseFeat build failed' }
  # Only the main editor embeds preview art, templates and WPF resources.
  $entryRefs = @('/nologo','/optimize+','/codepage:65001','/platform:x64','/target:winexe',
    '/win32manifest:src\app.manifest','/r:System.dll','/r:System.Windows.Forms.dll')
  if (Test-Path 'src\app.ico') { $entryRefs += '/win32icon:src\app.ico' }
  foreach ($mode in @('2D','3D')) {
    & $csc @entryRefs "/define:WORKSHOP_$mode" "/out:$dist\MouseFeat.$mode.exe" src\Program.cs
    if ($LASTEXITCODE -ne 0) { throw "MouseFeat $mode launcher build failed" }
  }
  & $csc /nologo /target:exe /out:build\StampNative.exe tools\StampNative.cs
  if ($LASTEXITCODE -ne 0) { throw 'Could not build resource tool' }
  Copy-Item -LiteralPath "$target\release\mousefeat.exe" -Destination "$dist\MouseFeat.exe" -Force
  & '.\build\StampNative.exe' "$dist\MouseFeat.Studio.exe" "$dist\MouseFeat.exe"
  if ($LASTEXITCODE -ne 0) { throw 'Native resource copy failed' }
  New-Item -ItemType Directory -Path "$dist\templates" -Force | Out-Null
  Copy-Item -LiteralPath 'templates\creator.html' -Destination "$dist\templates\creator.html" -Force
  $runtime = @('MouseFeat.exe','MouseFeat.2D.exe','MouseFeat.3D.exe','MouseFeat.Studio.exe','mousefeat_preview.dll')
  $runtime | ForEach-Object { Get-Item -LiteralPath (Join-Path $dist $_) } | Select-Object FullName,Length
  if ($Package) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $output = Join-Path $dist 'MouseFeat-Windows-x64.zip'
    $file = [System.IO.File]::Create($output)
    try {
      $zip = [System.IO.Compression.ZipArchive]::new($file,[System.IO.Compression.ZipArchiveMode]::Create)
      try {
        foreach ($name in $runtime) {
          [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $dist $name),$name)
        }
        $items = @(Get-Item -LiteralPath README.md,LICENSE,THIRD_PARTY_NOTICES.txt) + @(Get-ChildItem -LiteralPath docs,templates,examples,pets -File -Recurse | Where-Object { $_.Extension -notin '.pyc','.blend1','.blend2' -and $_.FullName -notlike "$PSScriptRoot\docs\site\*" -and $_.Name -ne 'index.html' })
        foreach($item in $items) {
          $name = $item.FullName.Substring($PSScriptRoot.Length+1).Replace('\','/')
          [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$item.FullName,$name)
        }
      } finally { $zip.Dispose() }
    } finally { $file.Dispose() }
    Get-FileHash -LiteralPath $output
  }
}
