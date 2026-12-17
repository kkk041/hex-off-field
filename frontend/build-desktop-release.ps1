param(
    [Parameter(Mandatory)][string]$ServerUrl,
    [Parameter(Mandatory)][string]$PublicKeyPath,
    [Parameter(Mandatory)][string]$PrivateKeyPath,
    [Parameter(Mandatory)][string]$DownloadBaseUrl,
    [Parameter(Mandatory)][string]$MinimumVersion,
    [Parameter(Mandatory)][string]$NotesPath
)
$ErrorActionPreference = 'Stop'
$origin = [uri]$ServerUrl
$download = [uri]$DownloadBaseUrl
if ($origin.Scheme -ne 'https' -or $origin.AbsolutePath -ne '/' -or $origin.Query -or $origin.Fragment -or $origin.UserInfo) {
    throw 'ServerUrl must be an HTTPS origin without a path or credentials.'
}
if ($download.Scheme -ne 'https' -or $download.Query -or $download.Fragment -or $download.UserInfo) {
    throw 'DownloadBaseUrl must be an HTTPS directory URL.'
}
$config = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
$version = [string]$config.version
if ($version -notmatch '^\d+\.\d+\.\d+$' -or $MinimumVersion -notmatch '^\d+\.\d+\.\d+$' -or [version]$MinimumVersion -gt [version]$version) {
    throw 'Use stable x.y.z versions. MinimumVersion must not exceed the release version.'
}
$cargo = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'src-tauri/Cargo.toml') -Raw
if ($cargo -notmatch ('(?m)^version = "' + [regex]::Escape($version) + '"')) {
    throw 'Cargo.toml and tauri.conf.json versions must match.'
}
$publicKey = (Get-Content -LiteralPath $PublicKeyPath -Raw).Trim()
if (-not $publicKey) { throw 'Public key is empty.' }
$privateKey = (Resolve-Path -LiteralPath $PrivateKeyPath).Path
$notes = Get-Content -LiteralPath $NotesPath -Raw
$output = Join-Path $PSScriptRoot "src-tauri/target/desktop-release/$version"
New-Item -ItemType Directory -Path $output -Force | Out-Null
$override = Join-Path $output 'tauri-release.json'
$overrideJson = @{ bundle = @{ createUpdaterArtifacts = $true }; plugins = @{ updater = @{ pubkey = $publicKey } } } | ConvertTo-Json -Depth 6
[IO.File]::WriteAllText($override, $overrideJson, [Text.UTF8Encoding]::new($false))
$previous = @{}
foreach ($name in @('HEXOFFFIELD_SERVER_URL', 'HEXOFFFIELD_UPDATER_PUBLIC_KEY', 'TAURI_SIGNING_PRIVATE_KEY')) {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
Push-Location $PSScriptRoot
try {
    $env:HEXOFFFIELD_SERVER_URL = $origin.GetLeftPart([System.UriPartial]::Authority)
    $env:HEXOFFFIELD_UPDATER_PUBLIC_KEY = $publicKey
    $env:TAURI_SIGNING_PRIVATE_KEY = $privateKey
    & ./src-tauri/build-collector.ps1
    if ($LASTEXITCODE -ne 0) { throw 'Collector build failed.' }
    & npx tauri build --config $override
    if ($LASTEXITCODE -ne 0) { throw 'Desktop build failed.' }
    $installers = @(Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'src-tauri/target/release/bundle/nsis') -Filter "*_${version}_x64-setup.exe" -File)
    if ($installers.Count -ne 1) { throw 'Expected one Windows x64 installer.' }
    $installer = $installers[0]
    $signature = (Get-Content -LiteralPath ($installer.FullName + '.sig') -Raw).Trim()
    if (-not $signature) { throw 'Installer signature is missing.' }
    $manifest = @{
        version = $version
        minimumVersion = $MinimumVersion
        notes = $notes
        pub_date = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{ 'windows-x86_64' = @{
            url = $DownloadBaseUrl.TrimEnd('/') + '/' + [uri]::EscapeDataString($installer.Name)
            signature = $signature
        } }
    }
    Copy-Item -LiteralPath $installer.FullName -Destination $output
    Copy-Item -LiteralPath ($installer.FullName + '.sig') -Destination $output
    [IO.File]::WriteAllText((Join-Path $output 'desktop-release.json'), ($manifest | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    Write-Output "Release files prepared in $output"
} finally {
    Pop-Location
    foreach ($name in $previous.Keys) { [Environment]::SetEnvironmentVariable($name, $previous[$name], 'Process') }
}
