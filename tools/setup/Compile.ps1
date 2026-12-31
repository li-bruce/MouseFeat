# PowerShell 7 ships Roslyn. Keep source paths out of the assembly, target .NET Framework
# just like the application, and make the wrapper repeatable for identical input bytes.
param(
    [string]$Framework,
    [string]$OutputPath,
    [string[]]$SourcePaths,
    [string[]]$Names,
    [string]$IconPath
)
$ErrorActionPreference = 'Stop'
$options = [Microsoft.CodeAnalysis.CSharp.CSharpCompilationOptions]::new([Microsoft.CodeAnalysis.OutputKind]::WindowsApplication)
$options = $options.WithOptimizationLevel([Microsoft.CodeAnalysis.OptimizationLevel]::Release).WithPlatform([Microsoft.CodeAnalysis.Platform]::X64).WithDeterministic($true).WithConcurrentBuild($false)
$trees = foreach ($path in $SourcePaths) {
    [Microsoft.CodeAnalysis.CSharp.CSharpSyntaxTree]::ParseText([IO.File]::ReadAllText($path))
}
$references = foreach ($lib in 'mscorlib','System','System.Core','System.Drawing','System.Windows.Forms') {
    [Microsoft.CodeAnalysis.MetadataReference]::CreateFromFile((Join-Path $Framework "$lib.dll"))
}
$assembly = [Microsoft.CodeAnalysis.CSharp.CSharpCompilation]::Create(
    [IO.Path]::GetFileNameWithoutExtension($OutputPath),
    [Microsoft.CodeAnalysis.SyntaxTree[]]$trees,
    [Microsoft.CodeAnalysis.MetadataReference[]]$references,
    $options)
$files = foreach ($name in $Names) {
    $source = Join-Path ([IO.Path]::GetDirectoryName($OutputPath)) $name
    $read = { [IO.File]::OpenRead($source) }.GetNewClosure()
    [Microsoft.CodeAnalysis.ResourceDescription]::new($name, [Func[IO.Stream]]$read, $true)
}
$streams = [Collections.Generic.List[IO.Stream]]::new()
try {
    $streams.Add([IO.File]::OpenRead((Join-Path $PSScriptRoot 'Package.manifest')))
    $streams.Add([IO.File]::OpenRead($IconPath))
    $streams.Add($assembly.CreateDefaultWin32Resources($true, $false, $streams[0], $streams[1]))
    $streams.Add([IO.File]::Open($OutputPath, [IO.FileMode]::CreateNew))
    $result = $assembly.Emit($streams[3], $null, $null, $streams[2], [Microsoft.CodeAnalysis.ResourceDescription[]]$files)
    if (!$result.Success) { throw ($result.Diagnostics -join [Environment]::NewLine) }
} finally {
    foreach ($stream in $streams) { $stream.Dispose() }
}
