"""Translate completed LCU matches into the site's official history records."""
from datetime import datetime
import time
from urllib.parse import quote

from match_inspection import game_id_text


def fetch_recent(request, puuid):
    base = "/lol-match-history/v1/products/lol/"
    # LCU can share the first requested range with the client's history UI.
    # Match the UI's recent-20 range instead of warming a different-sized cache.
    query = "/matches?begIndex=0&endIndex=19"
    try:
        payload = request(base + quote(puuid, safe="") + query)
    except Exception as error:
        if getattr(error, "status", None) not in (400, 404, 405):
            raise
        payload = request(base + "current-summoner" + query)
    games = payload.get("games") if isinstance(payload, dict) else None
    if isinstance(games, dict):
        games = games.get("games")
    if not isinstance(games, list):
        raise ValueError("客户端战绩列表格式异常。")
    return [row for row in games if isinstance(row, dict) and game_id_text(row.get("gameId"))]


def pack_match(detail, summary):
    game_id = game_id_text(summary.get("gameId"))
    if not isinstance(detail, dict) or ("gameId" in detail and game_id_text(detail["gameId"]) != game_id):
        raise ValueError("客户端对局详情与请求不一致。")
    participant_list = detail.get("participants") or []
    identity_list = detail.get("participantIdentities") or []
    identities = {row["participantId"]: row.get("player") or {} for row in identity_list
                  if isinstance(row, dict) and type(row.get("participantId")) is int}
    identity_by_position = (not identities and len(participant_list) == len(identity_list)
                            and all(row.get("participantId") == index + 1 for index, row in enumerate(participant_list)))
    out = []
    for index, row in enumerate(participant_list):
        player = identities.get(row.get("participantId"), {})
        if identity_by_position:
            player = identity_list[index].get("player") or {}
        stats = row.get("stats") or {}
        name = player.get("gameName") or player.get("summonerName") or ""
        tag = player.get("tagLine")
        out.append({
            "participantId": row["participantId"], "teamId": row.get("teamId", 0),
            "puuid": player.get("puuid") or "", "riotId": f"{name}#{tag}" if name and tag else name,
            "championId": row.get("championId") or 0,
            "spells": [value for key in ("spell1Id", "spell2Id") if type(value := row.get(key)) is int and value > 0],
            "win": stats.get("win") if type(stats.get("win")) is bool else None,
            "stats": {key: value for key, value in stats.items() if type(value) is int},
        })
    started = detail.get("gameCreation") or summary.get("gameCreation")
    if not started:
        date = detail.get("gameCreationDate") or summary.get("gameCreationDate")
        started = int(datetime.fromisoformat(date.replace("Z", "+00:00")).timestamp() * 1000) if date else 0
    return {
        "platformId": str(detail.get("platformId") or summary.get("platformId") or "").upper(),
        "gameId": game_id,
        "startedAt": started,
        "duration": detail.get("gameDuration") or summary.get("gameDuration") or 0,
        "queueId": detail.get("queueId") or summary.get("queueId") or 0,
        "gameMode": detail.get("gameMode") or summary.get("gameMode") or "",
        "players": out,
    }


class HistoryResults:
    """Sync observed completed games by ID without querying the history list."""

    def __init__(self):
        self.puuid = None
        self.active = None
        self.pending = {}
        self.finished = set()
        self.cached = {}
        self.retry_at = {}

    def poll(self, read, send, session, puuid, request_error, allow_upload=True, retry_interval=0):
        if self.puuid != puuid:
            self.__init__()
            self.puuid = puuid
        if not isinstance(session, dict):
            session = {}
        phase = session.get("phase")
        data = session.get("gameData")
        game_id = game_id_text(data.get("gameId")) if isinstance(data, dict) else None
        if game_id and phase in {"InProgress", "InGame", "Reconnect"}:
            self.active = game_id
        if phase in {"WaitingForStats", "PreEndOfGame", "EndOfGame", "Lobby", "None"}:
            ended = game_id or self.active if phase in {"WaitingForStats", "PreEndOfGame", "EndOfGame"} else self.active
            if ended and ended not in self.finished:
                self.pending.setdefault(ended, time.monotonic() + 300)
            self.active = None
        for ended, deadline in list(self.pending.items()):
            if time.monotonic() > deadline:
                del self.pending[ended]
                self.cached.pop(ended, None)
                self.retry_at.pop(ended, None)
                continue
            try:
                record = self.cached.get(ended)
                if record is None:
                    detail = read("/lol-match-history/v1/games/" + ended)
                    record = pack_match(detail, {"gameId": ended})
                    if (record["duration"] <= 0 or not 1 <= len(record["players"]) <= 32
                            or detail.get("endOfGameResult") not in (None, "GameComplete")
                            or not any(player["win"] is True for player in record["players"])
                            or sum(player["puuid"] == puuid for player in record["players"]) != 1):
                        continue
                    self.cached[ended] = record
                    self.pending[ended] = time.monotonic() + 86400
                if not allow_upload or time.monotonic() < self.retry_at.get(ended, 0):
                    continue
                self.retry_at[ended] = time.monotonic() + retry_interval
                send(record)
            except (ValueError, TypeError, KeyError, AttributeError):
                continue
            except request_error as error:
                if error.status == 401:
                    raise
                continue
            self.finished.add(ended)
            del self.pending[ended]
            self.cached.pop(ended, None)
            self.retry_at.pop(ended, None)
            print("本局战绩已同步到真实战绩。", flush=True)

