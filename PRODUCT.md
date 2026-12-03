# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Capabilities and Constraints

- 第一版在本地运行。用户注册登录后可以建房，通过房间码邀请其他用户。
- 每个房间最多五位成员，成员可以互相看到基础资料。
- 网站采用 React、Axum 和 SQLite。成员资料先显示昵称、房主身份和加入时间。
- 房主采集器通过国服 LCU 校验游戏身份。队友可凭码入房，再提交 Riot ID 等待校验，玩家匹配统一使用 LCU PUUID。
