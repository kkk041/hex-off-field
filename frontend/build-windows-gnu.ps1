# Windows GNU release, using the two prebuilt workers in src-tauri/binaries.
# Requires PowerShell 7, both Rust GNU targets, MinGW, NSIS, and npm ci.
param(
    [Parameter(Mandatory)][string]$ServerUrl,
    [Parameter(Mandatory)][string]$PublicKeyPath,
    [Parameter(Mandatory)][string]$PrivateKeyPath,
    [Parameter(Mandatory)][string]$NsisPath,
    [Parameter(Mandatory)][string]$Mingw32Bin,
    [Parameter(Mandatory)][string]$NotesPath,
    [string]$MinimumVersion = '0.1.0'
)
$ErrorActionPreference = 'Stop'
$origin = [uri]$ServerUrl
if ($origin.Scheme -ne 'https' -or $origin.PathAndQuery -ne '/' -or $origin.UserInfo -or $origin.Fragment) { throw "Supply an HTTPS origin" }
$nsis = (Resolve-Path -LiteralPath $NsisPath).Path
$privateKey = (Resolve-Path -LiteralPath $PrivateKeyPath).Path
$publicKey = (Get-Content -LiteralPath $PublicKeyPath -Raw).Trim()
$notes = (Get-Content -LiteralPath $NotesPath -Raw -Encoding UTF8).Trim()
$version = (Get-Content "$PSScriptRoot/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json).version
if ([version]$MinimumVersion -gt [version]$version) { throw "Invalid minimum version" }
$out = "$PSScriptRoot/src-tauri/target/desktop-release/$version"
$previousPath = $env:Path
$previousServer = $env:HEXOFFFIELD_SERVER_URL
$previousKey = $env:HEXOFFFIELD_UPDATER_PUBLIC_KEY
$session = [guid]::NewGuid().ToString('N')
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
  $env:HEXOFFFIELD_SERVER_URL = $origin.GetLeftPart([System.UriPartial]::Authority)
  $env:HEXOFFFIELD_UPDATER_PUBLIC_KEY = $publicKey
  New-Item -ItemType Directory -Force $out | Out-Null
  foreach ($mode in 'desktop','collector') {
    Push-Location frontend
    try { & node ./node_modules/vite/bin/vite.js build --mode $mode --outDir "dist-$mode" }
    finally { Pop-Location }
    if ($LASTEXITCODE) { throw "UI build failed for $mode" }
  }
  $platforms=@{}
  foreach ($arch in 'x64','x86','collector') {
    $target=if ($arch -eq 'x64') { 'x86_64' } else { 'i686' }
    $worker=(Resolve-Path "frontend\src-tauri\binaries\hex-collector-$target-pc-windows-gnu.exe").Path
    $dest="$env:TEMP\hof-$session-$arch"
    $ui=if($arch -eq 'collector'){'dist-collector'}else{'dist-desktop'}
    New-Item -ItemType Directory -Force "$dest\src-tauri","$dest\dist-desktop" | Out-Null
    Copy-Item frontend/src-tauri/src,frontend/src-tauri/icons,frontend/src-tauri/binaries,frontend/src-tauri/capabilities,frontend/src-tauri/build.rs,frontend/src-tauri/Cargo.*,frontend/src-tauri/tauri.conf.json "$dest\src-tauri" -Recurse -Force
    Copy-Item "frontend/$ui/*" "$dest/dist-desktop" -Recurse -Force
    if($arch -eq 'x64'){
      $dir="$env:TEMP\hex-release-target\release"
      cargo build --manifest-path "$dest/src-tauri/Cargo.toml" --features tauri/custom-protocol --release --target-dir "$env:TEMP\hex-release-target" --offline --locked -j 4
    }else{
      $env:Path="$Mingw32Bin;$previousPath"
      $dir="$env:TEMP\hex32-target\i686-pc-windows-gnu\release"
      $features=if($arch -eq 'collector'){'tauri/custom-protocol,collector-only'}else{'tauri/custom-protocol'}
      cargo build --manifest-path "$dest/src-tauri/Cargo.toml" --features $features --release --target-dir "$env:TEMP\hex32-target" --target i686-pc-windows-gnu --offline --locked -j 4
    }
    if($LASTEXITCODE){throw "Rust build failed $arch"}
    if($arch -eq 'collector'){
      & $nsis /V2 /INPUTCHARSET UTF8 "/DOUT=$out" "/DAPP=$dir\hexofffield.exe" "/DWORKER=$worker" "/DLOADER=$dir\WebView2Loader.dll" "frontend\collector.nsi"
      if($LASTEXITCODE){throw 'NSIS collector failed'}
      continue
    }
    $key=if ($arch -eq 'x64') { 'windows-x86_64' } else { 'windows-i686' }
    $installer="$out\HexOffField-Setup-$arch.exe"
    & $nsis /V2 /INPUTCHARSET UTF8 "/DOUT=$out" "/DARCH=$arch" "/DAPP=$dir\hexofffield.exe" "/DWORKER=$worker" "/DLOADER=$dir\WebView2Loader.dll" "frontend\installer.nsi"
    if($LASTEXITCODE){throw 'NSIS failed'}
    & frontend\node_modules\.bin\tauri.cmd signer sign -f "$privateKey" --app-version $version --password= $installer | Out-Null
    if($LASTEXITCODE){throw 'sign failed'}
    $platforms[$key]=@{url="$env:HEXOFFFIELD_SERVER_URL/downloads/HexOffField-Setup-$arch.exe"
      signature=(Get-Content -Raw "$installer.sig").Trim()}
  }
  $platforms['windows-x86']=$platforms['windows-i686']
  @{version=$version
  minimumVersion=$MinimumVersion
  notes=$notes
  pub_date=[DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms=$platforms} | ConvertTo-Json -Depth 6 | Set-Content "$out\desktop-release.json" -Encoding utf8NoBOM
  Get-ChildItem $out | Select-Object Name,Length
} finally {
  Pop-Location
  $env:Path = $previousPath
  $env:HEXOFFFIELD_SERVER_URL = $previousServer
  $env:HEXOFFFIELD_UPDATER_PUBLIC_KEY = $previousKey
}
