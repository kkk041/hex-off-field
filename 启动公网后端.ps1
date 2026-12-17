param(
    [string]$PublicOrigin = 'https://www.h547670b3.nyat.app:19747'
)

$ErrorActionPreference = 'Stop'
$backendDirectory = Join-Path $PSScriptRoot 'backend'
$databasePath = Join-Path $backendDirectory 'data/rooms.sqlite'
$binaryPath = Join-Path $backendDirectory 'target/debug/tongzhuo-backend.exe'

if (-not (Test-Path -LiteralPath $databasePath)) {
    throw '找不到 backend/data/rooms.sqlite，请先确认原数据库的位置。'
}
if (-not (Test-Path -LiteralPath $binaryPath)) {
    throw '尚未编译后端，请先在 backend 目录执行 cargo build --locked。'
}
$originUri = [Uri]$PublicOrigin
if (-not $originUri.IsAbsoluteUri -or $originUri.Scheme -ne 'https' -or
    $originUri.AbsolutePath -ne '/' -or $originUri.Query -or $originUri.Fragment -or $originUri.UserInfo) {
    throw '请填写完整 HTTPS 网站根地址，包含公网端口。'
}

$listeners = @(Get-NetTCPConnection -State Listen -LocalPort 8787 -ErrorAction SilentlyContinue)
foreach ($listener in $listeners) {
    $existing = Get-CimInstance Win32_Process -Filter "ProcessId=$($listener.OwningProcess)"
    if ($existing.ExecutablePath -ne $binaryPath) {
        throw '8787 被其他进程占用，请确认并关闭后重试。'
    }
}
foreach ($processId in ($listeners.OwningProcess | Sort-Object -Unique)) {
    Stop-Process -Id $processId
    Wait-Process -Id $processId -Timeout 10 -ErrorAction SilentlyContinue
}

$env:ROOM_WEB_DB = $databasePath
$env:ROOM_WEB_HOST = '127.0.0.1'
$env:ROOM_WEB_PORT = '8787'
$env:ROOM_WEB_PUBLIC_ORIGIN = $PublicOrigin.TrimEnd('/')
$env:ROOM_WEB_SECURE_COOKIE = '0'
$env:ROOM_WEB_TRUST_PROXY = '0'

Write-Host '正在启动公网测试后端，当前开放直接注册。请保持此窗口打开。'
Write-Host "数据库 $databasePath"
Push-Location $backendDirectory
try {
    & $binaryPath
    if ($LASTEXITCODE -ne 0) { throw "后端退出，退出码为 $LASTEXITCODE" }
} finally {
    Pop-Location
}
