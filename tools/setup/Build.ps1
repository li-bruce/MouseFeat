[CmdletBinding()]
param(
    [switch]$Test,
    [switch]$Portable,
    [string]$CertificateThumbprint,
    [string]$TimestampUrl,
    [string]$SignToolPath
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dist = Join-Path $root 'dist'
$dest = if ($Portable) { Join-Path $root 'build\portable' } else { Join-Path $root 'build\setup' }
$csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$runtime = @('MouseFeat.exe','MouseFeat.2D.exe','MouseFeat.3D.exe','MouseFeat.Studio.exe','mousefeat_preview.dll')
$names = $runtime + @('LICENSE','THIRD_PARTY_NOTICES.txt')
$manifest = Get-Content -LiteralPath (Join-Path $root 'native\Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version\s*=\s*"((\d+\.\d+\.\d+)(?:-[A-Za-z0-9.-]+)?)"\s*$') {
    throw 'Cannot determine the version.'
}
$version = $Matches[1]
$numeric = $Matches[2] + '.0'
$fileName = if ($Portable) { 'MouseFeat.exe' } else { 'MouseFeat-Setup-x64.exe' }
$sign = $PSBoundParameters.ContainsKey('CertificateThumbprint')
if ($sign) {
    if ($CertificateThumbprint -notmatch '^[0-9A-Fa-f]{40}$') { throw 'Provide the exact code signing certificate thumbprint.' }
    if (-not [Uri]::IsWellFormedUriString($TimestampUrl, [UriKind]::Absolute) -or
        ([Uri]$TimestampUrl).Scheme -ne 'https' -or ([Uri]$TimestampUrl).UserInfo) {
        throw 'Signing requires an HTTPS RFC 3161 timestamp URL without credentials.'
    }
    if (!$SignToolPath) { $SignToolPath = (Get-Command signtool.exe -CommandType Application).Source }
    $SignToolPath = (Get-Item -LiteralPath $SignToolPath).FullName
    $cert = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
    $usage = $cert.Extensions | Where-Object { $_ -is [Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension] } |
        ForEach-Object { $_.EnhancedKeyUsages } | ForEach-Object { $_.Value }
    if (!$cert.HasPrivateKey -or (Get-Date) -lt $cert.NotBefore -or (Get-Date) -gt $cert.NotAfter -or
        '1.3.6.1.5.5.7.3.3' -notin $usage) {
        throw 'A current code signing certificate with a private key is required.'
    }
} elseif ($PSBoundParameters.ContainsKey('TimestampUrl') -or $PSBoundParameters.ContainsKey('SignToolPath')) {
    throw 'Signing requires -CertificateThumbprint. Refusing an unsigned fallback.'
}

function Invoke-PackageSigning([string]$Path) {
    & $SignToolPath sign /q /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $Path
    if ($LASTEXITCODE) { throw 'Authenticode signing or timestamp failed.' }
    & $SignToolPath verify /q /pa /all /tw $Path
    if ($LASTEXITCODE) { throw 'SignTool verification failed.' }
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $CertificateThumbprint -or
        !$signature.TimeStamperCertificate) { throw 'Publisher or timestamp validation failed.' }
}

function Assert-PackagePath([string]$Path) {
    if ((Test-Path -LiteralPath $Path) -and ((Get-Item -Force -LiteralPath $Path).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Packaging paths must not be reparse points.'
    }
}

function Assert-RuntimeBinary([string]$Path) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw 'Missing Windows executable header.' }
        $reader.BaseStream.Position = 0x3C
        $reader.BaseStream.Position = $reader.ReadUInt32()
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664) {
            throw 'Expected an x64 Windows runtime binary.'
        }
    } finally { $reader.Dispose() }
}

foreach ($path in @((Join-Path $root 'build'),$dist,$dest)) { Assert-PackagePath $path }
$stage = Join-Path $dest ('work-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $stage
$hashes = @()
$resources = @()
$originals = @{}
foreach ($name in $names) {
    $base = if ($runtime -contains $name) { $dist } else { $root }
    $source = Join-Path $base $name
    Assert-PackagePath $source
    $copy = Join-Path $stage $name
    [IO.File]::Copy($source, $copy)
    $originals[$source] = (Get-FileHash -Algorithm SHA256 -LiteralPath $copy).Hash
    if ($runtime -contains $name) { Assert-RuntimeBinary $copy }
    if ($sign -and $runtime -contains $name) { Invoke-PackageSigning $copy }
    $hashes += (Get-FileHash -Algorithm SHA256 -LiteralPath $copy).Hash
    $resources += "/resource:$copy,$name"
}
$bundle = Join-Path $stage 'Bundle.cs'
@"
using System.Reflection;
[assembly: AssemblyTitle("MouseFeat")]
[assembly: AssemblyProduct("MouseFeat")]
[assembly: AssemblyFileVersion("$numeric")]
[assembly: AssemblyVersion("$numeric")]
[assembly: AssemblyInformationalVersion("$version")]
namespace MouseFeat.Package {
    internal static class Bundle {
        internal const string Version = "$version";
        internal static readonly string[] Names = { "$($names -join '","')" };
        internal static readonly string[] Hashes = { "$($hashes -join '","')" };
    }
}
"@ | Set-Content -LiteralPath $bundle -Encoding UTF8
# The input resident is already named MouseFeat.exe. Use a distinct assembly
# name until the outer EXE and its embedded runtime pass their checks.
$out = if ($Portable) { Join-Path $stage 'MouseFeat.Portable.exe' } else { Join-Path $stage $fileName }
$flags = @('/nologo','/optimize+','/codepage:65001','/platform:x64','/r:System.Core.dll')
$sources = @($bundle, "$PSScriptRoot\Installation.cs", "$PSScriptRoot\Package.cs")
$checks = "$PSScriptRoot\PackageChecks.cs"
if ($Portable) {
    $sources = @($bundle, "$root\tools\portable\Launcher.cs")
    $checks = "$root\tools\portable\Checks.cs"
}
if ($PSVersionTable.PSVersion.Major -ge 7) {
    & "$PSScriptRoot\Compile.ps1" -Framework (Split-Path -Parent $csc) -OutputPath $out -SourcePaths $sources -Names $names -IconPath "$root\src\app.ico"
} else {
    & $csc @flags /target:winexe /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$out" "/win32icon:$root\src\app.ico" "/win32manifest:$PSScriptRoot\Package.manifest" @resources @sources
    if ($LASTEXITCODE) { throw 'Package compilation failed.' }
}
if ($sign) { Invoke-PackageSigning $out }
if ($Test) {
    $check = Join-Path $stage 'PackageChecks.exe'
    & $csc @flags /target:exe "/out:$check" "/reference:$out" $checks
    if ($LASTEXITCODE) { throw 'Package test compilation failed.' }
    & $check
    if ($LASTEXITCODE) { throw 'Package tests failed.' }
}
foreach ($source in $originals.Keys) {
    if ((Get-FileHash -LiteralPath $source).Hash -ne $originals[$source]) {
        throw 'Inputs changed during packaging. Wait for the build to finish and retry.'
    }
}
$final = Join-Path $dest $fileName
$sidecar = "$final.sha256"
Assert-PackagePath $final
Assert-PackagePath $sidecar
if ((Test-Path -LiteralPath $final) -or (Test-Path -LiteralPath $sidecar)) {
    if (!(Test-Path -LiteralPath $final -PathType Leaf) -or !(Test-Path -LiteralPath $sidecar -PathType Leaf) -or
        (Get-Content -LiteralPath $sidecar -Raw).Trim() -cne ((Get-FileHash -LiteralPath $final).Hash + '  ' + $fileName) -or
        (Get-Item -LiteralPath $final).VersionInfo.ProductName -ne 'MouseFeat') {
        throw 'Output is not a matching earlier package. Move the existing file aside first.'
    }
    if (!$sign -and (Get-AuthenticodeSignature -LiteralPath $final).Status -ne 'NotSigned') {
        throw 'Refusing to replace a signed release with an unsigned build.'
    }
}
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash
[IO.File]::WriteAllText("$out.sha256", "$hash  $fileName" + [Environment]::NewLine, [Text.Encoding]::ASCII)
foreach ($path in @($final,$sidecar)) {
    $built = if ($path -eq $sidecar) { "$out.sha256" } else { $out }
    if ([IO.File]::Exists($path)) { [IO.File]::Replace($built, $path, "$built.old") }
    else { [IO.File]::Move($built, $path) }
}
if ((Get-FileHash -LiteralPath $final).Hash -ne $hash) { throw 'Output hash mismatch.' }
[pscustomobject]@{
    Package = $final
    Version = $version
    SHA256 = $hash
    Signature = (Get-AuthenticodeSignature -LiteralPath $final).Status.ToString()
    TestsPassed = [bool]$Test
}
