param([string]$Python = 'python', [string]$Target)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$collector = Join-Path $root 'room-collector/collector.py'
if (-not $Target) { $Target = (& rustc -vV | Select-String '^host: ').Line.Substring(6) }
if ($Target -notin @('x86_64-pc-windows-msvc', 'i686-pc-windows-msvc', 'aarch64-pc-windows-msvc')) {
    throw "Unsupported Windows target $Target"
}
$build = Join-Path $root 'target/desktop-collector'
$venv = Join-Path $build 'venv'
$runner = Join-Path $venv 'Scripts/python.exe'
if (-not (Test-Path -LiteralPath $runner)) {
    & $Python -m venv $venv
    if ($LASTEXITCODE -ne 0) { throw 'Could not create the collector build environment.' }
}
& $runner -m pip show pyinstaller | Out-Null
if ($LASTEXITCODE -ne 0) {
    & $runner -m pip install 'pyinstaller==6.16.0'
    if ($LASTEXITCODE -ne 0) { throw 'Could not install the collector bundler.' }
}
$platform = (& $runner -c 'import sysconfig; print(sysconfig.get_platform())')
$expected = @{ 'x86_64-pc-windows-msvc' = 'win-amd64'; 'i686-pc-windows-msvc' = 'win32'; 'aarch64-pc-windows-msvc' = 'win-arm64' }
if ($platform -ne $expected[$Target]) { throw "Python architecture $platform does not match $Target" }
& $runner -m PyInstaller --noconfirm --onefile --console --name "hex-collector-$Target" --distpath (Join-Path $PSScriptRoot 'binaries') --workpath (Join-Path $build 'work') --specpath $build $collector
if ($LASTEXITCODE -ne 0) { throw 'Could not build the embedded collector.' }
