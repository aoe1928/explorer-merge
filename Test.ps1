param([switch]$Integration, [switch]$Benchmark, [switch]$Legacy)
$ErrorActionPreference = 'Stop'
if (-not $Legacy) {
    Push-Location -LiteralPath $PSScriptRoot
    try {
        & cargo test --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed.' }
        if ($Integration) {
            & cargo test --release --locked live:: -- --ignored --skip live::benchmark --test-threads=1 --nocapture
            if ($LASTEXITCODE -ne 0) { throw 'Explorer tests failed.' }
        }
        if ($Benchmark) {
            & cargo test --release --locked live::benchmark -- --ignored --exact --nocapture
            if ($LASTEXITCODE -ne 0) { throw 'Explorer benchmark failed.' }
        }
    } finally { Pop-Location }
    return
}
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$outputDirectory = Join-Path $PSScriptRoot 'test-output'
New-Item -ItemType Directory -Force -Path $outputDirectory | Out-Null
$sources = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'src') -Filter '*.cs' | ForEach-Object FullName)
$sources += Join-Path $PSScriptRoot 'tests\Tests.cs'
& $compiler /nologo /target:exe /main:Tests /define:TESTING /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /reference:Microsoft.CSharp.dll /reference:System.Xml.Linq.dll "/out:$outputDirectory\Tests.exe" @sources
if ($LASTEXITCODE -ne 0) { throw 'Test build failed.' }
$testArguments = @()
if ($Integration) { $testArguments += '--integration' }
if ($Benchmark) { $testArguments += '--benchmark' }
& "$outputDirectory\Tests.exe" @testArguments
if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
