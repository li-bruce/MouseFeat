# Regenerate the GIFs offline from the same Rust renderer as the resident.
# The optional output flag skips rendering and re-encodes an existing capture.
param([switch]$EncodeOnly, [switch]$PortalOnly)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$work = Join-Path $repo 'build\play\capture'
$fx = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
New-Item -ItemType Directory -Force -Path $work | Out-Null
$pathBefore = $env:PATH
$cargoBefore = $env:CARGO_HOME
$dirBefore = $env:MOUSEFEAT_PREVIEW_DIR
$portalBefore = $env:MOUSEFEAT_PREVIEW_PORTAL_ONLY
$flagsBefore = $env:CARGO_ENCODED_RUSTFLAGS
try {
    if (!$EncodeOnly) {
        if (!(Get-Command cargo -ErrorAction SilentlyContinue)) {
            $local = Join-Path $repo 'build\rust'
            if (!(Test-Path -LiteralPath "$local\bin\cargo.exe")) { throw 'Install Rust stable for Windows x64 and add cargo to PATH.' }
            $env:PATH = "$local\bin;$local\lib\rustlib\x86_64-pc-windows-gnu\bin;$pathBefore"
            $env:CARGO_HOME = Join-Path $repo 'build\cargo'
        }
        if (!$flagsBefore -and !$env:RUSTFLAGS) {
            $cache = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
            $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$repo=.","--remap-path-prefix=$cache=/cargo") -join [char]31
        }
        $env:MOUSEFEAT_PREVIEW_DIR = $work
        $env:MOUSEFEAT_PREVIEW_PORTAL_ONLY = if ($PortalOnly) { '1' } else { $null }
        & cargo test --bin mousefeat --release --locked --manifest-path "$repo\native\Cargo.toml" --target-dir "$repo\build\target" scene::preview::make_previews '--' --ignored --nocapture
        if ($LASTEXITCODE -ne 0) { throw 'Rust scene replay failed' }
    }
    & "$fx\csc.exe" /nologo /platform:x64 /optimize+ "/out:$work\EncodePreviews.exe" /r:System.Drawing.dll "/r:$fx\WPF\WindowsBase.dll" "/r:$fx\WPF\PresentationCore.dll" "$PSScriptRoot\EncodePreviews.cs"
    if ($LASTEXITCODE -ne 0) { throw 'GIF encoder build failed' }
    $counts = [ordered]@{ portal = 500; chase = 500; 'chase-3d' = 500; laser = 280; fish = 120 }
    foreach ($mode in $counts.Keys) {
        if ($PortalOnly -and $mode -ne 'portal') { continue }
        $frames = $counts[$mode]
        $delayCentiseconds = if ($mode -like 'chase*' -or $mode -eq 'portal') { 2 } else { 3 }
        & "$work\EncodePreviews.exe" "$work\$mode" "$work\$mode.gif" $frames $delayCentiseconds
        if ($LASTEXITCODE -ne 0) { throw "GIF encoding failed for $mode" }
        Copy-Item -LiteralPath "$work\$mode.gif" -Destination "$repo\docs\$mode.gif" -Force
        Get-Item -LiteralPath "$repo\docs\$mode.gif" | Select-Object Name,Length
    }
} finally {
    $env:PATH = $pathBefore
    $env:CARGO_HOME = $cargoBefore
    $env:MOUSEFEAT_PREVIEW_DIR = $dirBefore
    $env:MOUSEFEAT_PREVIEW_PORTAL_ONLY = $portalBefore
    $env:CARGO_ENCODED_RUSTFLAGS = $flagsBefore
}
