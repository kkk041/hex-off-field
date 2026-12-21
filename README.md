# HexOffField

五人开黑房间，支持网页版和 Windows 桌面版。两端共用账号、房间码、海克斯选择和战绩。

换电脑开发及加密测试数据恢复见 [交接步骤](docs/换电脑开发.md)。个人中心和后台新增选牌排行、类别偏好与每日图表，统计口径见 [选牌统计说明](docs/选牌统计说明.md)。

## 本地启动

需要 Node.js 22.13 或更高版本、稳定版 Rust 工具链。采集器需要 Python 3.9+。在项目目录打开 PowerShell。

```powershell
cd frontend
npm.cmd ci
npm.cmd run dev
```

打开 [本地网页](http://127.0.0.1:5173)。保存前端样式会即时更新，保存脚本会自动重载页面。修改 Rust、牌库配置或迁移时，开发服务会自动编译，后端就绪后刷新浏览器。编译失败时会保留运行中的版本，并提示查看终端。

默认由开发服务启动后端。如果已在单独运行后端，可设置 `ROOM_WEB_API_TARGET` 指向它。首次使用 `npm.cmd ci` 安装依赖，日常启动用 `npm.cmd run dev`。已有网站账号和房间会随 SQLite 迁移保留，曾通过 Account-V1 绑定的游戏身份会进入待校验状态。

### Windows 桌面版

先启动 Axum，再在 `frontend` 目录运行 `npm.cmd run desktop:dev`。桌面版复用 React 页面，Rust 请求 API、管理本次运行的登录会话并启动内置采集器。填写游戏昵称后，应用会在同一台电脑上自动检测并核对国服 LOL 登录账号。

- 全员桌面版或两端混用时，参赛队友的桌面版可以同步队伍状态和赛后战绩，房主可以使用网页。
- 全员使用网页时，由房主运行独立采集器。
- 多个队友同时同步时，房间选用其中一位的对局状态。收到重复战绩时，服务器只结算一次。

在 `frontend` 目录运行 `npm.cmd run desktop:build` 生成 Windows 安装包。构建需要 Windows MSVC 工具链、WebView2 和 Python。Python 运行时随内置采集器打包，用户只需安装 HexOffField。默认连本机 `http://127.0.0.1:8787`。正式发布时，在构建终端把 `HEXOFFFIELD_SERVER_URL` 设为提供 `/api` 的 HTTPS 根地址，再重新打包。

### 网页房主自动连接

在玩 LOL 的电脑双击 `room-collector/后台启动采集器.cmd`。用同一台电脑打开HexOffField的房间，登录国服 LOL 后，网页会自动连接本机采集器。队友可在房间填写 Riot ID，由采集器通过 LCU 校验。

本地开发时，请使用 `http://127.0.0.1:5173`。部署到 HTTPS 域名后，可用 `python room-collector/collector.py watch --server https://你的站点` 指定允许连接的网站。
公网用户在「个人设置 → 下载采集器」下载 Windows x64 的独立 `.cmd`。准备当房主的人在同一台电脑登录网站和国服 LOL，双击运行后打开自己的房间。网页未自动连上时，在设置生成配对码，到采集器窗口按 P 输入。游戏结束前保持采集器窗口开启。

发布下载文件时，使用官方 Python 3.14.11 Windows x64 embeddable ZIP 生成采集器。前端构建后将下载文件放到前端静态目录的 `downloads/` 下。公网域名变化时，用新的域名重新生成。

```powershell
python room-collector/build_download.py --origin https://你的站点 --python-zip path/to/python-3.14.11-embed-amd64.zip --output frontend/dist/downloads
```

本地开发可将上面命令的 `--origin` 改为 `http://127.0.0.1:5173`，`--output` 改为 `frontend/data/downloads`。启动开发服务器后，可在个人中心下载这个本地专用版本。

采集器约每隔 5 秒检查客户端并把状态发给 Axum。房间页面沿用 2 秒轮询。采集器离线、LOL 未登录或登录账号不匹配时才提示房主。30 秒没收到状态更新会判为离线。

房间左侧标题下方向全体成员显示当前采集端的 LOL 对局状态，包括匹配、选人、加载、对局中、等待重连和等待结算。状态通过采集器心跳更新，对应的对局编号以字符串保存。采集器离线、账号不匹配或客户端状态读取失败时，房间会停止展示旧状态；游戏结束后继续自动上报伤害与海克斯结算。

采集器优先读取客户端目录的 `lockfile`，为空时从 `LeagueClientUx.log` 提取本地连接参数。可用 `python room-collector/collector.py check --league-dir "英雄联盟客户端目录"` 检查连接，也可以通过 `--log` 传入日志路径。房主在网页游戏身份设置可解除配对。

## 请求与入库

- 浏览器通过 `/api/state` 查看登录、房间及绑定状态。提交 Riot ID 调用 `POST /api/profile/riot-id`，由 Rust 记录待校验申请。
- 房主网页与本机采集器自动交换有效期 30 秒的一次性授权。Axum 在签发和兑换时检查房主权限。采集器读取 LCU 的 `current-summoner` 确定房主游戏账号，校验成员用 `alias/lookup`，并尝试 `summoners/?name=…` 作为兼容路线。
- 本项目的玩家匹配以 **LCU PUUID** 为准，各对局与身份字段使用同一口径。此前的 Riot Account-V1 PUUID 需要重新校验。
- `POST /api/match/report` 接受已配对的当前房主或桌面版房间成员上报。上报者的 LCU PUUID 必须出现在完整 10 人数据中，非房主还需与至少一位开局前已进房的成员同队。对局按 `platformId + gameId` 去重，玩家按 `platformId + gameId + puuid` 去重。同一对局重复上报返回 `duplicate: true`。
- `match` 保存时间、模式和胜方，`match_player` 保存玩家与统计，`room_match` 保存房间关联和提交时匹配到的上报者同队成员快照。成员换绑或离房后，已有记录继续使用原快照。

上报采用以下字段。完整 10 人数据通过接口校验后一次写入 SQLite。

| 层级 | 字段 |
| --- | --- |
| 对局 | `roomCode`、`platformId`、字符串 `gameId`、Unix 毫秒 `startedAt`、秒数 `gameDuration`、`gameMode`、`mapId`、可选 `queueId`、可选 `winningTeamId` |
| 玩家 | `participantId`、`puuid`、`gameName`、`championId`、`teamId`、`stats` |
| 统计 | `totalDamageDealtToChampions` 必填。其余非负整数统计按 LCU 字段保留，例如 `totalHeal`、`totalDamageTaken`、`damageDealtToTurrets`、`damageDealtToObjectives`、`goldEarned`、`kills/deaths/assists`、`totalMinionsKilled` 和 `neutralMinionsKilled`。 |

## 查询真实战绩

登录HexOffField后打开 [真实战绩](http://127.0.0.1:5173/#history)。采集器会核对网页填写的 Riot ID 与当前客户端账号，在新对局结束后按本局编号读取详情并更新 SQLite，房间与个人战绩共用这次读取。已同步的对局可以直接从网页查询。

网页额外展示双方阵容、英雄、局内海克斯、装备、KDA、金币、补刀、推塔伤害，以及输出、承伤和治疗的队内占比。英雄、局内海克斯和装备图标使用 CommunityDragon 公共资源。

采集器仅通过 GET 读取 LOL 本地接口，不拦截客户端响应，也不删除或修改客户端战绩。默认不查询或轮询客户端历史列表，以避开共享列表缓存异常。房间赛后伤害与个人新战绩均按本局编号直接读取，不依赖客户端历史列表刷新。

需要补同步启动采集器之前的对局时，先回到 LOL 客户端大厅，再手动执行 `python room-collector/collector.py sync-history`。此命令只补同步最近 20 局，不会开启后台列表轮询；需先在网页完成采集器配对。

## 选择局外海克斯

2026-12-06 更新：当前启用默认牌库59张（已下架「目标打卡」）。低额固定增伤与10%增伤牌各上调1～3个百分点，转换系数各上调5～10个百分点，增幅只在本次调整时抽取一次并写入新卡面。新增全房唯一的「我是弱者」，结算固定加8000伤害；离开房间入口移至页面顶部。完整数值见[本次调整表](docs/balance-2026-12-06.md)，此更新优先于下文较早的版本说明。

房主在房间点击「开始选牌」。每位在场成员会收到三张增伤牌和一张趣味牌。三个增伤牌位各可刷新一次，趣味牌位固定。每人选一张。一分钟结束时，系统从无需指定目标的当前候选中随机补选，并将结果保存到 SQLite。中途加入的成员从下一轮开始参与。

浏览器通过 `/api/state` 同步当前牌面和锁定人数。手动操作使用 `/api/rooms/draft/start`、`/api/rooms/draft/refresh` 和 `/api/rooms/draft/pick`。房主在本轮所有人锁定后可以开始下一轮。

### 本地模拟对局

用上面的本地启动方式运行项目。房主建房并发牌，所有真人锁定后，选择要补几名模拟队友，点击「模拟打完一局」。一个人建房时可以补四人。模拟队友会自动选牌，和真人一起参与结算。

Rust 每次随机生成十人数据，套用当前锁定的牌效，再把原始数据和结算结果一起存到房间战绩。赛果标有「模拟」，可以重复使用同一轮选牌，房间里的其他人也能查看数据表和图表。这个入口适用于本机开发，整个流程只需要网页和本地后端。

## 房间赛后战绩

房主电脑上的采集器会在对局结束后将十人数据交给 `POST /api/match/report`。Rust 用大区和局号去重，把原始赛果以及赛前已锁定的牌效结算一起存进 SQLite。一轮选牌只结算一局。
房间页左侧放队伍、对局状态与已选牌，右侧展示赛果。房主的采集器检测到英雄选择阶段时，服务端会自动发牌；已为下一局准备好的未消耗牌面会复用，重复心跳不重发。未锁定的成员会自动看到选牌弹窗，手动提前选牌与收起后重新打开均保留。锁定后自动回到赛果区。顶部「房间历史」保留独立列表与详情。

原始数据表与图表优先展示我方，原伤最低者使用金色标记和独立提示卡，避免与红方颜色混淆。海克斯结算默认优先显示，最低者置顶、本人随后，其余按最终伤害排列，至少两人时标出结算最低者；并列同时标出，缺少统计不猜测最低。牌名与真实卡牌徽章显示为独立标签，悬停或聚焦可查看卡牌详情，默认展示“原始伤害＋海克斯净变化＝最终伤害”，计算详情可展开查看触发条件、实际统计、参团率及平均值、转换上限、随机结果和好友互动。图表参照 LOL 客户端，提供分组多选指标、英雄头像、双方配色、共用横轴刻度和放大查看；悬停或聚焦某条指标会显示对应数值。客户端未提供的字段不会被当作零，无法选择的指标会标注「未提供」。

基础库50张，另新增“强者的余温”“榜首威压”“两极反转”“斩帅夺旗”“擂台邀约”“尾数通缉”，再加入“战神”“自爆”“俯冲轰炸”，当前共59张。两张赛后互动牌各自全房唯一，按最终伤害判定奖惩资格，不修改伤害；详见[赛后互动牌](docs/赛后互动牌.md)。本次17张默认牌的平衡调整见[调整说明](docs/balance-2026-12.md)；斩帅夺旗完成一项加6%，两项加15%，采用本局时间线与客户端水晶击杀归属判定。转换系数和直接增伤比例按卡面定义，计算后无额外百分比或固定点数封顶；“战神”每击杀加1%无上限，“两极反转”新版在互动后将伤害倒序并计入排名，这两张按卡面规则例外处理。“自爆”“俯冲轰炸”按原伤扣分，随机结果随对局固定；基础牌只影响持牌者；新版取消原伤比例及固定伤害点数封顶，盲盒全额转换、凑整全额补齐；转化按来源数据×卡面系数全额结算，余温全额赠出原伤8%且无受赠比例限制；互动按原伤冻结目标，不连锁重排。旧轮次与赛果保留原规则。完整牌表与补充规则见[海克斯库设计](docs/海克斯库设计.md)。

顶部「海克斯牌库」可搜索和分类查看当前启用卡牌，卡面使用新的独立矢量徽章。真实战绩支持服务端分页、全记录模式筛选及每页10/20/50条，后续战绩不再按50条截断删除。

管理员可从顶部进入「管理后台」，管理账号状态、发布卡牌版本和查看详细对局与操作日志。首次部署可执行 `tongzhuo-backend --grant-admin 登录账号` 初始化唯一超级管理员；后续后台权限只能由超级管理员在账号详情授予或撤销。管理接口始终校验权限。

## 检查海克斯大乱斗赛后字段

启动并登录国服客户端后，在项目根目录运行以下命令。它读取最近一场队列 `2400` 的已结束对局，账号已有这类战绩时可直接检查。

```powershell
python room-collector/collector.py inspect-match --queue-id 2400
```

用 `--game-id` 可以指定一局已结束的对局，用 `--json` 可以输出机器可读的字段清单。检查只读取本机 LCU，输出字段覆盖、范围和零值人数，玩家身份只显示匹配结果。无需启动网站或配对采集器。

## Rank-Analysis 参考

- 用 `/lol-end-of-game/v1/eog-stats-block` 识别结算局的 `gameId`，调用 `/lol-match-history/v1/games/{gameId}` 拉完整详情。兼容实现应核对当前结算事件与局号，参考项目记录过结算端点返回上一局的情况。战绩列表若参与读取，按明确的本局 ID 查找。上游记录了国服战绩列表首拉范围可能被客户端整包缓存的问题。 [结算端点](https://github.com/wnzzer/rank-analysis/blob/360fd343199ee199b14f280b59adc92e002787a8/rank-analysis-app/src-tauri/src/lcu/api/eog_stats.rs) [历史列表](https://github.com/wnzzer/rank-analysis/blob/360fd343199ee199b14f280b59adc92e002787a8/rank-analysis-app/src-tauri/src/lcu/api/match_history.rs)
- 完整详情中 `participants` 保存英雄、队伍、统计，`participantIdentities[].player` 保存身份。参考项目的详情组件用 `participantId - 1` 查找身份数组。我们的采集器应优先使用客户端提供的 `participantId` 显式关联，并用实际结算样本验证身份数组的顺序。治疗量取 `totalHeal`，补刀可分别保留线上兵与野怪计数。 [数据模型](https://github.com/wnzzer/rank-analysis/blob/360fd343199ee199b14f280b59adc92e002787a8/rank-analysis-app/src-tauri/src/lcu/api/model.rs) [详情组件](https://github.com/wnzzer/rank-analysis/blob/360fd343199ee199b14f280b59adc92e002787a8/rank-analysis-app/src/composables/useMatchDetailPlayers.ts#L204)
- 战绩列表使用独立的胜负、模式、时长和数据概览。详情按双方分区，每行放选手与 KDA、金币、补刀，伤害、承伤、治疗分别用小条显示。我们的详情以开黑队友为重点，条形长度按该选手占本队该项总量计算，展示实际分母与数值。 [列表样图](https://github.com/wnzzer/rank-analysis/blob/main/public/1.png) [详情样图](https://github.com/wnzzer/rank-analysis/blob/main/public/5.png)

## 独立部署

第一次购买阿里云、注册域名、备案、解析、开启 HTTPS 与连接本机采集器，见[从零上线指南](docs/上线指南.md)。`deploy/` 提供双容器 Docker Compose、Caddy 自动证书、持久化数据库及在线备份脚本。

自行部署时执行 `npm run build` 和 `cargo build --release --locked`，同域名将 `/api` 反代至 Rust。公网设置 `ROOM_WEB_SECURE_COOKIE=1` 与 `ROOM_WEB_PUBLIC_ORIGIN=https://你的域名`。网页和桌面端注册时均可选填邀请码，填写后须通过校验。超级管理员可在「后台管理 → 账号管理」生成 6 位注册邀请码，5 分钟内可使用一次。启用安全模式后，接口按来源 IP 限流并验证浏览器 POST Origin。只有后端端口完全隔离、由可信反向代理接入时才设置 `ROOM_WEB_TRUST_PROXY=1`。`ROOM_WEB_DB` 指向持久化 SQLite，默认监听 `127.0.0.1:8787`。

