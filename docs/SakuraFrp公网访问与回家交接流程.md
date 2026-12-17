# HexOffField · SakuraFrp 公网访问与回家交接流程

更新日期为 2026-12-17。本文按办公电脑本次成功验证的 Windows 测试环境编写，供回家后恢复服务使用。

## 1. 回家后要完成什么

在家里的电脑启动网站前后端，再运行 SakuraFrp 的现有隧道，朋友就可以通过公网地址访问。家里的电脑负责保存账号、房间和战绩，需要一直开机并保持联网。

```text
朋友浏览器
    ↓ HTTPS 公网地址，端口 19747
SakuraFrp 节点与家里的启动器
    ↓ HTTP 本地转发
家里电脑 127.0.0.1:4173，提供网页和采集器下载
    ↓ /api 请求由前端预览服务代理
家里电脑 127.0.0.1:8787，Rust 后端
    ↓
家里项目的 backend/data/rooms.sqlite
```

采集器运行在玩 LOL 的电脑上，通过同一个公网地址上报。全员使用网页时，由房主运行采集器。网站服务电脑和房主的游戏电脑可以是两台电脑。

## 2. 本次已验证的配置

| 配置项 | 本次值 |
| --- | --- |
| 隧道名称 | `kkk` |
| 隧道类型 | TCP |
| 本地地址 | `127.0.0.1` |
| 本地端口 | `4173` |
| 远程端口 | `19747` |
| 公网域名 | `www.h547670b3.nyat.app` |
| 完整访问地址 | `https://www.h547670b3.nyat.app:19747` |
| HTTPS | 沿用现有隧道的自动 HTTPS 与证书配置，办公电脑日志已显示从服务器加载证书 |
| 本地前端 | `http://127.0.0.1:4173` |
| 本地后端 | `http://127.0.0.1:8787` |
| 数据库 | 家里项目的 `backend/data/rooms.sqlite` |
| 采集器下载位置 | `frontend/data/downloads/HexOffField-Collector.cmd` |

**公网链接中的 `https://`、`www` 和 `:19747` 都要保留。** 本次普通 HTTP 访问返回过 501。隧道节点名称和编号以后台 `kkk` 的实际配置为准，本次记录没有确认具体节点编号。

原隧道配置未变化时，回家继续使用上述地址。重建隧道、更换端口或域名后，以后台新地址为准，后续命令里的地址也要一起修改。

## 3. 离开办公电脑前

1. 确认家里能访问 Git 仓库，本次配置修复为提交 `0ae9001`，数据库恢复记录为 `550a9f2`，本文随之后的提交同步。
2. 在办公电脑 SakuraFrp 启动器里停止 `kkk`，回家再启动同一条隧道，避免两台电脑争用。
3. 公网运行依赖的 `.env`、SQLite、采集器下载包、编译产物均不随 Git 同步。家中电脑需按本文重新配置。
4. 家里已有原始数据库时继续使用家里的数据。办公电脑当前数据库不代表家里最新战绩，不要直接覆盖。

本文的编写和代码提交不会停止当前隧道，离开前需要实际操作第 2 步。

## 4. 家里首次准备

需要可用的 Node.js 22.13+、Rust Windows 编译环境、Python，以及 SakuraFrp Windows 启动器。家里之前能构建项目时，通常已有开发环境。

在家里项目根目录打开 PowerShell。下文所说“项目根目录”，就是同时包含 `frontend`、`backend` 和 `room-collector` 的文件夹。新开终端后要回到这个目录。

```powershell
git status --short
git pull --ff-only origin main
node --version
cargo --version
python --version
```

家里有尚未提交的代码时，先保留并合并家里的开发内容。`git pull --ff-only` 提示冲突或分支分叉时，停在这里处理合并，不要执行强制重置。

### 确认原数据库并备份

```powershell
Get-Item -LiteralPath backend/data/rooms.sqlite
```

找不到文件时，先定位家里的原数据库或恢复交接数据。不要先启动后端创建一个空库。这次管理员登录失败，就是前一轮测试后仍连接了临时库，临时库里没有 `admin`。

以下命令使用 Node 自带 SQLite 生成一致备份，文件保存在 `backend/data/backups`。可以在原服务仍运行时执行，包含已经写入 WAL 的数据。

```powershell
$env:HEX_BACKUP_SOURCE = (Resolve-Path backend/data/rooms.sqlite).Path
$env:HEX_BACKUP_FOLDER = Join-Path (Get-Location).Path 'backend/data/backups'
@'
const { DatabaseSync, backup } = require('node:sqlite');
const { mkdirSync } = require('node:fs');
const { join } = require('node:path');
(async () => {
  mkdirSync(process.env.HEX_BACKUP_FOLDER, { recursive: true });
  const source = new DatabaseSync(process.env.HEX_BACKUP_SOURCE, { readOnly: true });
  const stamp = new Date().toISOString().replace(/[:.]/g, '-');
  const destination = join(process.env.HEX_BACKUP_FOLDER, 'before-sakurafrp-' + stamp + '.sqlite');
  await backup(source, destination);
  source.close();
  console.log(destination);
})().catch(error => { console.error(error); process.exitCode = 1; });
'@ | node.exe -
```

本次旧 Python 3.9 的 SQLite 曾因不支持 `STRICT` 表报错，上述备份使用项目要求的 Node 版本，避免该问题。运行中的 SQLite 不要只复制一个 `.sqlite` 文件作为完整备份。

## 5. 启动后端

先检查项目端口。如有旧项目终端，按 Ctrl+C 正常退出后再重启。

```powershell
Get-NetTCPConnection -State Listen -LocalPort 4173,8787 -ErrorAction SilentlyContinue |
  Select-Object LocalAddress,LocalPort,OwningProcess
```

从项目根目录，在**终端 A**执行以下命令，然后保持终端运行。

```powershell
$env:ROOM_WEB_DB = (Resolve-Path backend/data/rooms.sqlite).Path
$env:ROOM_WEB_HOST = '127.0.0.1'
$env:ROOM_WEB_PORT = '8787'
$env:ROOM_WEB_PUBLIC_ORIGIN = 'https://www.h547670b3.nyat.app:19747'
$env:ROOM_WEB_SECURE_COOKIE = '1'
$env:ROOM_WEB_TRUST_PROXY = '0'
Set-Location backend
cargo run --locked
```

等待后端开始监听 `127.0.0.1:8787`。第一次编译时间可能较长。请求到达这里后，Rust 处理登录、房间权限和结算，再读写明确指定的 SQLite。

**按用户最新要求，本流程启用邀请码注册。** `ROOM_WEB_SECURE_COOKIE=1` 在现有后端中会同时启用安全 Cookie、注册邀请码校验并关闭模拟入口。配置中指定了本次公网 Origin，浏览器登录和写入操作请统一通过公网地址。

已有最新后端编译产物时，也可从根目录执行 `powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\启动公网后端.ps1`。该脚本检查原数据库，核对并关闭本项目占用 8787 的旧后端，然后使用邀请码模式启动。保持该窗口运行。地址变化时追加 `-PublicOrigin '新的完整HTTPS地址'`，前端和采集器仍需同步更新。

办公电脑本次自动重启被工具审批拒绝，因此编写本文时仍运行旧的无邀请码模式。需由用户执行上述脚本后，以 `/api/state` 返回 `registrationRequiresInvite: true`、`simulationEnabled: false` 为生效依据。

## 6. 启动前端

从项目根目录，在**终端 B**执行，然后保持终端运行。

```powershell
$env:ROOM_WEB_PUBLIC_ORIGIN = 'https://www.h547670b3.nyat.app:19747'
$env:ROOM_WEB_API_TARGET = 'http://127.0.0.1:8787'
Set-Location frontend
npm.cmd ci
if ($LASTEXITCODE -ne 0) { throw '前端依赖安装失败' }
npm.cmd run build
if ($LASTEXITCODE -ne 0) { throw '前端构建失败' }
npm.cmd run preview
```

本次修复让 Vite 从 `ROOM_WEB_PUBLIC_ORIGIN` 提取域名，允许该域名访问，并通过 `/api` 代理到 8787。终端环境变量优先于前端 `.env`，这样可以覆盖家里遗留的旧隧道地址。

终端应显示监听 `127.0.0.1:4173`。该入口才与隧道一致。源码改动后需重新构建并重启预览，日常调试的 5173 端口与本流程不同。

## 7. 准备网站里的采集器下载

从项目根目录，在另一个 PowerShell 终端执行。官网下载的嵌入式 Python ZIP 保存在临时目录，打包脚本会校验固定版本的 SHA-256。

```powershell
$collectorOrigin = 'https://www.h547670b3.nyat.app:19747'
$collectorRuntime = Join-Path $env:TEMP 'python-3.14.11-embed-amd64.zip'
curl.exe -fL --retry 2 --output $collectorRuntime 'https://www.python.org/ftp/python/3.14.11/python-3.14.11-embed-amd64.zip'
if ($LASTEXITCODE -ne 0) { throw '采集器运行时下载失败' }
python room-collector/build_download.py --origin $collectorOrigin --python-zip $collectorRuntime --output frontend/data/downloads
if ($LASTEXITCODE -ne 0) { throw '采集器打包失败' }
Get-Item -LiteralPath frontend/data/downloads/HexOffField-Collector.cmd
```

当前 `npm run preview` 使用项目下载插件读取 `frontend/data/downloads`，因此本流程使用这个输出目录。已有正确版本 ZIP 时可跳过下载，直接打包。此次要求的运行时为 **Python 3.14.11 Windows x64 embeddable ZIP**，任意替换版本会被打包脚本拒绝。

生成后的采集器已内置公网地址，朋友下载后双击即可。更换域名、端口或采集器源码后重新打包，让朋友下载新文件。

## 8. 家里启动 SakuraFrp 隧道

1. 在家里安装并打开 SakuraFrp Windows 启动器。
2. 登录自己的 SakuraFrp 控制台，在账户页面查看访问密钥，将密钥填入家里启动器。访问密钥用于启动器登录，朋友访问网站只需公网链接。
3. 同步隧道列表，找到已有的 `kkk`。优先复用现有隧道及域名证书配置。
4. 核对 TCP、本地地址 `127.0.0.1`、本地端口 `4173`、远程端口 `19747`。
5. 保留当前自动 HTTPS 与证书设置，启动隧道。查看日志，确认隧道启动成功且证书加载成功。
6. 用完整 HTTPS 地址打开网站并测试。

这里的“本机”指**运行 SakuraFrp 启动器的电脑**。在家里启动后，`127.0.0.1:4173` 就指向家里的电脑，网站前后端也应运行在那台电脑。

如果已有隧道不见了，先检查登录的 SakuraFrp 账号和隧道同步情况。确需重建时，使用平台允许的节点和分配的端口，启用适合本地 HTTP 网页的自动 HTTPS，并完成该域名的证书配置。新地址需同步到终端 A、终端 B 和采集器打包参数，重启服务并重新验收。

启动器与自动 HTTPS 的操作依据为 SakuraFrp 官方文档，核对日期为 2026-12-17。

```text
https://doc.natfrp.com/launcher/usage.html
https://doc.natfrp.com/frpc/auto-https.html
https://doc.natfrp.com/frpc/ssl.html
```

## 9. 发给朋友前验收

从任意 PowerShell 执行。第一项确认本地服务，后两项确认公网链路。

```powershell
curl.exe -fSs --max-time 10 http://127.0.0.1:4173/api/state
curl.exe -fSs --max-time 20 -o NUL -w '公网首页 HTTP %{http_code}\n' https://www.h547670b3.nyat.app:19747/
curl.exe -fSs --max-time 20 https://www.h547670b3.nyat.app:19747/api/state
```

首页应返回 200，API 应返回 JSON，且 `registrationRequiresInvite` 为 `true`、`simulationEnabled` 为 `false`。接着在浏览器完成以下检查。

- 用原来的管理员账号登录，并打开后台管理，确认连接的是预期数据库。
- 注册页应出现邀请码输入框，不填或填无效码不能注册。后台普通生成的邀请码默认只有 5 分钟有效期，本次额外生成的三个长期码另见文末说明。
- 查看原有账号和战绩是否符合家里的数据。
- 建房，让一名朋友凭房间码加入，确认双方能看到成员变化。
- 在个人中心实际下载采集器，在玩 LOL 的电脑上运行。
- 同一台游戏电脑登录网站和 LOL，进入房间，确认客户端状态同步。
- 自动配对失败时，在个人中心生成配对码，在采集器窗口按 P 输入。
- 完成一局后确认真实战绩和局外海克斯结算正常。

办公电脑已验证公网首页、注册、登录、建房、进房、轮询以及采集器下载和启动。20 次状态请求中位耗时约 104 ms，最大约 286 ms，一次成员同步约 1.7 秒。17.35 MB 的采集器单次下载约 24.3 秒。这些结果来自办公电脑当时网络，家里和朋友的网络需实际复测。

**真实 LOL 配对与赛后上报尚未在本次办公电脑联调中验证。** 回家需要完成上面的最后几项。

## 10. 日常启动与关闭

首次准备完成后，每次按顺序启动后端、前端预览、SakuraFrp 隧道，再由房主启动采集器。同一个终端重新打开后，需重新设置环境变量。代码和依赖没变化时，前端可跳过安装、构建，直接运行预览。

结束时先等最后一局上报完成，再停止隧道，随后在前后端终端按 Ctrl+C。电脑休眠、断网、关机都会影响公网访问。

## 11. 常见问题

| 现象 | 检查与处理 |
| --- | --- |
| 黑底白字 `Blocked request / host is not allowed` | 更新到包含 `0ae9001` 的代码，将 `ROOM_WEB_PUBLIC_ORIGIN` 设为实际完整 HTTPS 地址，重启前端预览。不要把所有域名校验一并关闭。 |
| `admin` 提示账号或密码错误 | 先核对终端 A 的 `ROOM_WEB_DB`。本次已确认原库账号和权限正常，临时测试库里没有原管理员。 |
| 原账号能登录，但战绩数量不对 | 核对使用的是家里原库、办公快照还是其他旧库，Git 拉取不会同步数据库。 |
| 隧道在线但网站打不开 | 先请求本地 4173，检查是否只启动了 5173 开发服务，或前端构建失败。 |
| 页面打开了，但登录/API 出错 | 请求本地 4173 的 `/api/state`，再查 8787 后端是否启动，确认前端 API 目标和后端公网 Origin。 |
| 普通 HTTP 返回 501 | 改用本次完整 HTTPS 地址并保留远程端口。 |
| 证书错误 | 检查网址是否与证书域名一致，以及启动器证书加载日志，按现有域名证书配置修复。 |
| 采集器下载 404 | 检查 `frontend/data/downloads/HexOffField-Collector.cmd` 是否生成。Git 不包含此产物。 |
| 采集器仍连接旧网址或本机地址 | 使用新公网地址重新打包并重新下载，退出旧采集器后启动新文件。 |
| 提示未检测到 LOL | 采集器需要在已启动并登录 LOL 客户端的那台电脑运行。 |
| 隧道启动冲突 | 检查办公电脑是否仍在运行同一隧道，先停止旧实例。 |
| 公网返回 429 或连接不稳定 | 先区分响应来自网站还是 SakuraFrp，结合网站与启动器日志检查。平台额度、节点限制和服务状态以控制台为准。 |

## 12. 给下一位开发助手的交接说明

继续使用本仓库和家里原数据库，先核对分支及未提交改动。当前公网方式为 SakuraFrp TCP 隧道加自动 HTTPS，现有隧道名称为 `kkk`，本地前端端口 4173，后端 8787。完整公网地址见第 2 节，地址有变化时同时更新前后端环境变量及采集器下载包。

不要把 `%TEMP%/HexOffField-local-20261217/rooms.sqlite` 作为家里正式开黑数据。那是办公电脑的联调临时库。此前已因连接该库造成原超级管理员无法登录，切回 `backend/data/rooms.sqlite` 后已验证正常。

本流程没有携带数据库、登录密码、SakuraFrp 访问密钥、采集器成品或桌面安装包。家里使用现有数据和账户，采集器按第 7 节生成。桌面发布包若默认指向本机，需按 README 设置对应公网服务地址并重新构建。此次优先验收网页和独立采集器。

### 本次临时追加的邀请码

按用户要求，另在办公电脑原数据库生成了三个六位一次性邀请码，有效期设至 9999-12-31。已验证单个码首次核销成功、第二次不能核销，测试事务已回滚，三个码仍未使用。明文通过聊天交付，未写入 Git 文档。

用户随后要求强制邀请码注册，本文启动步骤已改为启用该限制。办公电脑自动重启被工具审批拒绝，当前仍需用户执行启动脚本才能启用校验。邀请码属于数据库数据，拉取代码不会带回家。若家里继续使用自己的原数据库，这三个码也不会自动存在于家里，不要误以为已迁移。需要在目标数据库另行生成，或经确认迁移对应邀请码记录。
