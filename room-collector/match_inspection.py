"""Summarize the fields available in a completed LCU match."""

from collections import Counter


METRICS = {
    "totalDamageDealtToChampions": "对英雄伤害",
    "totalDamageTaken": "承伤",
    "damageSelfMitigated": "自身减免",
    "totalHeal": "总治疗",
    "totalHealsOnTeammates": "对队友治疗",
    "totalDamageShieldedOnTeammates": "给队友的护盾吸收量",
    "totalUnitsHealed": "获得治疗的单位数",
    "totalTimeCrowdControlDealt": "施加控制时长",
    "timeCCingOthers": "控制他人时长",
    "damageDealtToTurrets": "对防御塔伤害",
    "damageDealtToObjectives": "对目标伤害",
    "kills": "击杀",
    "deaths": "死亡",
    "assists": "助攻",
    "goldEarned": "金币",
    "totalMinionsKilled": "线上补刀",
    "neutralMinionsKilled": "野怪补刀",
}


def game_id_text(value):
    if type(value) not in (int, str):
        return None
    text = str(value)
    if 1 <= len(text) <= 20 and text.isascii() and text.isdecimal() and text[0] != "0":
        return text
    return None


def recent_match_id(payload, queue_id):
    if not isinstance(payload, dict):
        raise ValueError("客户端战绩列表格式异常。")
    games = payload.get("games")
    if isinstance(games, dict):
        games = games.get("games")
    if not isinstance(games, list):
        raise ValueError("客户端战绩列表格式异常。")
    for game in games:
        if not isinstance(game, dict):
            continue
        if queue_id is not None and str(game.get("queueId")) != str(queue_id):
            continue
        match_id = game_id_text(game.get("gameId"))
        if match_id:
            return match_id
    return None


def summarize_match(detail, game_id, own_puuid):
    if not isinstance(detail, dict):
        raise ValueError("客户端对局详情格式异常。")
    if "gameId" in detail and game_id_text(detail["gameId"]) != game_id:
        raise ValueError("客户端返回了不同的局号，请重新读取。")
    participants = detail.get("participants")
    if not isinstance(participants, list) or not participants or not all(isinstance(p, dict) for p in participants):
        raise ValueError("客户端详情未返回有效玩家列表。")

    raw_identities = detail.get("participantIdentities")
    identities = [value for value in raw_identities if isinstance(value, dict)] if isinstance(raw_identities, list) else []
    identity_players = [identity["player"] for identity in identities if isinstance(identity.get("player"), dict)]
    stats = [p["stats"] for p in participants if isinstance(p.get("stats"), dict)]
    fields = Counter(key for row in stats for key, value in row.items() if value is not None)
    table = {}
    for key, label in METRICS.items():
        values = [row[key] for row in stats if type(row.get(key)) in (int, float)]
        table[key] = {"label": label, "numericCount": len(values), "zeroCount": values.count(0)}
        if values:
            table[key].update(min=min(values), max=max(values))

    teams = Counter(player["teamId"] for player in participants if type(player.get("teamId")) is int)
    match_ids = {entry.get("participantId") for entry in participants if type(entry.get("participantId")) is int}
    identity_ids = [entry["participantId"] for entry in identities if type(entry.get("participantId")) is int]
    puuids = [entry["puuid"] for entry in identity_players if isinstance(entry.get("puuid"), str) and entry["puuid"].strip()]
    return {
        "gameId": game_id,
        "queueId": detail.get("queueId"),
        "gameMode": detail.get("gameMode"),
        "mapId": detail.get("mapId"),
        "gameDuration": detail.get("gameDuration"),
        "players": len(participants),
        "teamCounts": dict(sorted(teams.items())),
        "statsRows": len(stats),
        "identityRows": len(identities),
        "identityRowsWithParticipantId": len(identity_ids),
        "allParticipantIdsMap": len(match_ids) == len(participants) == len(identity_ids) and match_ids == set(identity_ids),
        "identityRowsWithPuuid": len(puuids),
        "ownPuuidFound": own_puuid in puuids,
        "metrics": table,
        "allStatsFields": dict(sorted(fields.items())),
    }


def print_summary(report):
    players = report["players"]
    teams = "，".join(f"队伍 {team} 有 {count} 人" for team, count in report["teamCounts"].items())
    print(f"对局 {report['gameId']} · 队列 {report['queueId']} · {report['gameMode']} · 地图 {report['mapId']}")
    print(f"玩家 {players} 人，含统计 {report['statsRows']} 人。{teams}")
    print(f"身份 {report['identityRows']} 条，带 participantId {report['identityRowsWithParticipantId']} 条，"
          f"带 PUUID {report['identityRowsWithPuuid']} 条，本人匹配 {'成功' if report['ownPuuidFound'] else '未找到'}。")
    print("字段覆盖和数值范围")
    for key, metric in report["metrics"].items():
        count = metric["numericCount"]
        spread = f"，范围 {metric['min']:,}–{metric['max']:,}，零值 {metric['zeroCount']}" if count else "，未返回数值"
        print(f"  {metric['label']} ({key})  {count}/{players}{spread}")
    print("完整统计字段及有值人数")
    for key, count in report["allStatsFields"].items():
        print(f"  {key}  {count}/{players}")
