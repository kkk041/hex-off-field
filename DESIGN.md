---
name: HexOffField
description: 五人组队、局外海克斯选牌与真实战绩
colors:
  accent: "#ebc889"
  bg: "#091019"
  paper: "#101b29"
  raised: "#19283a"
  line: "#354961"
  ink: "#f5eddc"
  muted: "#aebed1"
  stage: "#0d1826"
  danger: "#ffabb3"
rounded: {control: "8px", card: "12px", panel: "12px"}
---

## 画面与布局

登录和大厅以冰峡石桥为主画面。桌面房间顶栏放房间码，石桥场景中横排五个席位，下方是开选入口。选牌开始后，倒计时和三张海克斯移到席位上方。玩家锁定后，所选牌名在队伍里用金色突出。

桌面并排三张候选牌，手机纵向排列，刷新和选择紧贴对应牌面。翻牌尊重系统的减少动态效果设置。

战绩详情顶部并列显示本局胜负与模式、双方击杀数和个人数据，下方按蓝红分队。窄屏统计表可横向滚动并固定选手列。

## 素材

- `frontend/src/assets/frozen-bridge.webp` 由 OpenAI Image MCP 生成。画面为夜间冰峡上的原创古石桥，两侧有火盆，远处有城门。
- `frontend/src/assets/hex-emblems.webp` 来自同一工具生成的五枚原创徽记，按牌类别对应冰晶、骰纹铜印、交叉矛尖、翡翠盾和紫晶铃。
