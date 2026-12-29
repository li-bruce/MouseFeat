# Regenerate after changing native/Cargo.lock or the Windows GNU release toolchain.
# Run after the release build, with the same local Rust distribution and cache.
[CmdletBinding()]
param(
    [string]$RustRoot = (Join-Path $PSScriptRoot '..\build\rust'),
    [string]$CargoHome = (Join-Path $PSScriptRoot '..\build\cargo')
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = 'x86_64-pc-windows-gnu'
$doc = Join-Path $RustRoot 'share\doc'
$manifest = Join-Path $root 'native\Cargo.toml'
$syslib = Join-Path $RustRoot "lib\rustlib\$target\lib"
$sections = [System.Collections.Generic.List[string]]::new()

function Add-Notice([string]$Text) {
    if ([string]::IsNullOrWhiteSpace($Text)) { throw 'Missing notice text.' }
    $sections.Add(($Text -replace '\r\n?', "`n" -replace '(?m)[ \t]+$', '').Trim())
}
function Read-Notice([string]$Path) {
    return [IO.File]::ReadAllText($Path, [Text.Encoding]::UTF8)
}

# cargo metadata also lists unselected optional crates. Use the target's actual
# dependency tree, including build dependencies and proc macros, as our filter.
$oldPath = $env:PATH
$oldCargo = $env:CARGO_HOME
try {
    $env:PATH = "$(Join-Path $RustRoot 'bin');$oldPath"
    $env:CARGO_HOME = (Resolve-Path -LiteralPath $CargoHome).Path
    $rust = & "$RustRoot\bin\rustc.exe" --version
    if ($LASTEXITCODE) { throw 'Cannot read Rust version.' }
    $common = @('--manifest-path',$manifest,'--locked','--offline')
    $tree = & "$RustRoot\bin\cargo.exe" tree @common --target $target --prefix none --format '{p}' --edges normal,build --no-dedupe
    if ($LASTEXITCODE) { throw 'Cannot resolve the locked target dependency tree.' }
    $metadata = & "$RustRoot\bin\cargo.exe" metadata @common --filter-platform $target --format-version 1
    if ($LASTEXITCODE) { throw 'Cannot read cached Cargo manifests.' }
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargo
}
$resolved = ($metadata | ConvertFrom-Json).packages
$names = @($tree | ForEach-Object { $_ -replace ' \(.*$', '' } | Sort-Object -Unique)
$crates = @($resolved | Where-Object { $_.name -ne 'mousefeat' -and "$($_.name) v$($_.version)" -in $names })
if ($crates.Count -ne $names.Count - 1) { throw 'Cargo tree and manifests differ. Inspect dependency sources.' }

Add-Notice @"
MouseFeat | Third-party notices
===============================
Windows release target  $target
Rust toolchain          $rust

MouseFeat's own license is in LICENSE. The terms below apply to their
respective components. The dependency list includes build-time tools.
For multi-licensed crates offering MIT as an alternative, the MIT text is
included. Additional required notices are reproduced alongside it.

1. Cargo dependencies ($($crates.Count) packages)
-----------------------------------
"@
foreach ($crate in $crates) {
    $dir = Split-Path -Parent $crate.manifest_path
    $files = switch -Regex ($crate.license) {
        '^\(MIT OR Apache-2\.0\) AND Unicode-3\.0$' { 'LICENSE-MIT'; 'LICENSE-UNICODE'; break }
        '^(BSD-2-Clause|BSD-3-Clause|Zlib)$' { 'LICENSE'; break }
        '^(MIT|(?:[\w.\-]+ OR )*MIT(?: OR [\w.\-]+)*)$' {
            $file = Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^LICENSE-MIT(\.md)?$' | Select-Object -First 1
            if (!$file -and $crate.license -eq 'MIT') {
                $file = Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^LICENSE(\.md)?$' | Select-Object -First 1
            }
            if (!$file) { throw "Missing MIT text for $($crate.name)." }
            $file.Name
            break
        }
        default { throw "Review new license for $($crate.name) - $($crate.license)" }
    }
    $title = "$($crate.name) $($crate.version)  [$($crate.license)]`nhttps://crates.io/crates/$($crate.name)/$($crate.version)"
    if ($crate.authors.Count) { $title += "`n" + ($crate.authors -join ', ') }
    Add-Notice ("--- " + $title)
    # Some ports and vendored modules credit additional authors only in headers.
    $headers = foreach ($src in Get-ChildItem -LiteralPath (Join-Path $dir 'src') -Recurse -Filter '*.rs' -File) {
        foreach ($line in [regex]::Matches((Read-Notice $src.FullName), '(?im)^[ \t]*/[/!* ]+((?:copyright) [^\r\n]+)')) {
            $line.Groups[1].Value -replace ' See the COPYRIGHT$', ''
        }
    }
    if ($headers) { Add-Notice (($headers | Sort-Object -Unique) -join "`n") }
    foreach ($fileName in $files) { Add-Notice (Read-Notice (Join-Path $dir $fileName)) }
}

Add-Notice @"
2. Rust standard library and compiler support
---------------------------------------------
https://www.rust-lang.org/
Copyright (c) The Rust Project Contributors
https://thanks.rust-lang.org/

The following source notices come from the Rust distribution's
COPYRIGHT-library.html. They include platform-specific notices for
completeness.
"@
$library = Read-Notice (Join-Path $doc 'rust\COPYRIGHT-library.html')
$sourceNotices = ($library -split '<h2 id="out-of-tree-dependencies">')[0] -split '<h2 id="in-tree-files">'
if ($sourceNotices.Count -ne 2) { throw 'Review new Rust copyright format.' }
$inTree = [Net.WebUtility]::HtmlDecode(($sourceNotices[1] -replace '<[^>]+>', ''))
Add-Notice ((($inTree -split '\r?\n') | ForEach-Object { $_.Trim() } | Where-Object { $_ -and $_ -ne 'File/Directory:' }) -join "`n")
foreach ($name in 'MIT','Apache-2.0','LLVM-exception','BSD-2-Clause','Unicode-3.0') {
    $text = Read-Notice (Join-Path $doc "rust\licenses\$name.txt")
    $text = $text.Replace('<year> <copyright holders>', 'The Rust Project Contributors').Replace('<year> <owner>', '2016 The Fuchsia Authors')
    Add-Notice $text
}

# Match the build's actual sysroot crate versions. Full COPYRIGHT.html also
# lists crates omitted by some versions of COPYRIGHT-library.html.
$full = Read-Notice (Join-Path $doc 'rust\COPYRIGHT.html')
$crateDocs = @{}
foreach ($item in [regex]::Split($full, '<h3>[^<]*? ')) {
    if ($item -match '^([a-zA-Z0-9_.-]+)</h3>') { $crateDocs[$Matches[1]] = $item }
}
$stdNames = foreach ($file in Get-ChildItem -Path "$syslib\lib*-*.rmeta") {
    $libName = ($file.BaseName -split '-')[0].Substring(3) -replace '_','[-_]'
    $data = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($file.FullName))
    if ($data -match "$libName-\d+\.\d+\.\d+") { $Matches[0] }
    elseif ($libName -eq 'windows[-_]link') {
        $winlink = [regex]::Matches($library, '<h3>[^<]+ (windows-link-[0-9.]+)</h3>')
        if ($winlink.Count -ne 1) { throw 'Review windows-link version in the Rust sysroot.' }
        $winlink[0].Groups[1].Value
    }
}
if (!$stdNames -or !($stdNames -match '^hashbrown-')) { throw 'Cannot identify Rust sysroot versions.' }
Add-Notice "3. Additional notices for libraries in the Rust target distribution`n------------------------------------------------------------------"
foreach ($name in ($stdNames | Sort-Object -Unique)) {
    $html = $crateDocs[$name]
    $terms = [regex]::Match($html,'<b>License:</b> (.+?)</p>').Groups[1].Value
    $authors = [regex]::Match($html,'<b>Authors:</b> (.*?)</p>').Groups[1].Value
    $body = [regex]::Match($html,'(?is)<summary><code>license-mit(?:\.md)?</code></summary>\s*<pre>(.*?)</pre>').Groups[1].Value
    if (!$body -or $terms -notmatch 'MIT' -or $terms -match 'AND') { throw "Review Rust library terms for $name." }
    Add-Notice "--- $name  [$terms]`n$([Net.WebUtility]::HtmlDecode($authors))"
    Add-Notice ([Net.WebUtility]::HtmlDecode($body))
}
Add-Notice @"
4. Windows GNU runtime
----------------------
MinGW-w64  https://www.mingw-w64.org/
GCC runtime library  https://gcc.gnu.org/

The following README and license texts accompany Rust's Windows GNU
runtime files. The README refers to the upstream toolchain distribution.
MouseFeat ships the application only.
"@
foreach ($file in 'README.txt','COPYING.RUNTIME','COPYING3') {
    Add-Notice "--- $file"
    Add-Notice (Read-Notice (Join-Path $doc $file))
}
$output = Join-Path $root 'THIRD_PARTY_NOTICES.txt'
[IO.File]::WriteAllText($output, ($sections -join "`n`n") + "`n", [Text.UTF8Encoding]::new($false))
Write-Output "$output ($($crates.Count) Cargo packages, $($stdNames.Count) sysroot crates)"
