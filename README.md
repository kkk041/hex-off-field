# 桥头开黑

五人开黑房间网页版。登录后可直接建房或凭房间码入房。房主在玩 LOL 的电脑运行采集器，队友可在房间里填写国服 Riot ID。待校验状态随房间轮询更新。

## 本地启动

需要 Node.js 22.13 或更高版本、稳定版 Rust 工具链和 Python 3.9+。打开两个 PowerShell 终端。

```powershell
cd backend
cargo run --locked
```

```powershell
cd frontend
npm.cmd ci
npm.cmd run dev
```

打开 [本地网页](http://127.0.0.1:5173)。已有网站账号和房间会随 SQLite 迁移保留，曾通过 Account-V1 绑定的游戏身份会进入待校验状态。

### 房主自动连接

在玩 LOL 的电脑双击 `room-collector/后台启动采集器.cmd`。用同一台电脑打开桥头开黑的房间，登录国服 LOL 后，网页会自动连接本机采集器。队友可在房间填写 Riot ID，由采集器通过 LCU 校验。

本地开发时，请使用 `http://127.0.0.1:5173`。部署到 HTTPS 域名后，可用 `python room-collector/collector.py watch --server https://你的站点` 指定允许连接的网站。

采集器约每隔 5 秒检查客户端并把状态发给 Axum。房间页面沿用 2 秒轮询。采集器离线、LOL 未登录或登录账号不匹配时才提示房主。30 秒没收到状态更新会判为离线。

采集器优先读取客户端目录的 `lockfile`，为空时从 `LeagueClientUx.log` 提取本地连接参数。可用 `python room-collector/collector.py check --league-dir "英雄联盟客户端目录"` 检查连接，也可以通过 `--log` 传入日志路径。房主在网页游戏身份设置可解除配对。

## 请求与入库

- 浏览器通过 `/api/state` 查看登录、房间及绑定状态。提交 Riot ID 调用 `POST /api/profile/riot-id`，由 Rust 记录待校验申请。
- 房主网页与本机采集器自动交换有效期 30 秒的一次性授权。Axum 在签发和兑换时检查房主权限。采集器读取 LCU 的 `current-summoner` 确定房主游戏账号，校验成员用 `alias/lookup`，并尝试 `summoners/?name=…` 作为兼容路线。
- 本项目的玩家匹配以 **LCU PUUID** 为准，各对局与身份字段使用同一口径。此前的 Riot Account-V1 PUUID 需要重新校验。
- `POST /api/match/report` 接受持有采集器凭证的当前房主上报。房主的 LCU PUUID 必须出现在完整 10 人数据中。对局按 `platformId + gameId` 去重，玩家按 `platformId + gameId + puuid` 去重。同一对局重复上报返回 `duplicate: true`。
- `match` 保存时间、模式和胜方，`match_player` 保存玩家与统计，`room_match` 保存房间关联和提交时匹配到的房主同队成员快照。成员换绑或离房后，已有记录继续使用原快照。

上报采用以下字段。完整 10 人数据通过接口校验后一次写入 SQLite。

| 层级 | 字段 |
| --- | --- |
| 对局 | `roomCode`、`platformId`、字符串 `gameId`、Unix 毫秒 `startedAt`、秒数 `gameDuration`、`gameMode`、`mapId`、可选 `queueId`、可选 `winningTeamId` |
| 玩家 | `participantId`、`puuid`、`gameName`、`championId`、`teamId`、`stats` |
| 统计 | `totalDamageDealtToChampions` 必填。其余非负整数统计按 LCU 字段保留，例如 `totalHeal`、`totalDamageTaken`、`damageDealtToTurrets`、`damageDealtToObjectives`、`goldEarned`、`kills/deaths/assists`、`totalMinionsKilled` 和 `neutralMinionsKilled`。 |

## 查询真实战绩

登录桥头开黑后打开 [真实战绩](http://127.0.0.1:5173/#history)。首次同步在玩 LOL 的电脑上进行。采集器会核对网页填写的 Riot ID 与当前客户端账号，读取最近 20 局，按对局编号更新 SQLite。已同步的期数可以直接从网页查询。

网页额外展示双方阵容、英雄、局内海克斯、装备、KDA、金币、补刀、推塔伤害，以及输出、承伤和治疗的队内占比。英雄、局内海克斯和装备图标使用 CommunityDragon 公共资源。

## 选择局外海克斯

房主在房间点击「开始选牌」。每位在场成员会从随项目提供的 50 张牌中收到三张，每个牌位可以分别刷新一次。选中一张后即锁定。一分钟结束时，Axum 从每个未选成员当时的三张牌里随机补选，并将结果保存到 SQLite。中途加入的成员从下一轮开始参与。

浏览器通过 `/api/state` 同步当前牌面和锁定人数。手动操作使用 `/api/rooms/draft/start`、`/api/rooms/draft/refresh` 和 `/api/rooms/draft/pick`。房主在本轮所有人锁定后可以开始下一轮。

### 本地模拟对局

用上面的本地启动方式运行项目。房主建房并发牌，所有真人锁定后，选择要补几名模拟队友，点击「模拟打完一局」。一个人建房时可以补四人。模拟队友会自动选牌，和真人一起参与结算。

Rust 每次随机生成十人数据，套用当前锁定的牌效，再把原始数据和结算结果一起存到房间战绩。赛果标有「模拟」，可以重复使用同一轮选牌，房间里的其他人也能查看数据表和图表。这个入口适用于本机开发，整个流程只需要网页和本地后端。

## 房间赛后战绩

房主电脑上的采集器会在对局结束后将十人数据交给 `POST /api/match/report`。Rust 用大区和局号去重，把原始赛果以及赛前已锁定的牌效结算一起存进 SQLite。一轮选牌只结算一局。房间成员从「查看最新赛果」打开结算页，切换原始数据表或图表。

牌效以当前牌库对应的设计表为准。文档中死亡扣分的补充说明与卡面冲突时，「零命悬赏」和「玻璃大炮」按卡面计算。英雄标签来自 Data Dragon 16.23.1。转移类只在本局同队且能匹配到房间成员时生效。缺少牌效所需的数据时，玩家可在结算页查看原因。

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

在 `frontend/` 执行 `npm run build`，独立发布 `dist/`。在 `backend/` 执行 `cargo build --release --locked`，运行生成的 `tongzhuo-backend`，由同一域名将 `/api` 转发至 Axum。线上可设置 `ROOM_WEB_SECURE_COOKIE=1`，通过 `ROOM_WEB_DB` 指向持久化磁盘上的 SQLite 绝对路径。默认监听 `127.0.0.1:8787`，用 `ROOM_WEB_HOST` 和 `ROOM_WEB_PORT` 调整。

