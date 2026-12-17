"""Report completed games observed by the room participant's League client."""
import time

from history_sync import pack_match
from match_inspection import game_id_text
from match_events import enrich_report


def pack_room_game(detail, game_id, room_code):
    record = pack_match(detail, {"gameId": game_id})
    if len(record["players"]) != 10:
        return None
    teams = {team["teamId"]: team for team in detail.get("teams", [])}
    winners = [side for side in (100, 200) if teams.get(side, {}).get("win") in (True, "Win")]
    if not winners:
        winners = sorted({player["teamId"] for player in record["players"] if player["win"] is True})
    if len(winners) != 1 or detail.get("endOfGameResult") not in (None, "GameComplete"):
        return None
    by_id = {player["participantId"]: player for player in detail["participants"]}
    players = []
    for player in record["players"]:
        source = by_id[player["participantId"]].get("stats") or {}
        stats = {key: value for key, value in player["stats"].items() if value >= 0}
        stats.update({key: int(value) for key, value in source.items() if type(value) is bool})
        players.append({
            "participantId": player["participantId"], "puuid": player["puuid"],
            "gameName": player["riotId"], "championId": player["championId"],
            "teamId": player["teamId"], "stats": stats,
        })
    towers = [teams.get(side, {}).get("towerKills") for side in (100, 200)]
    return {
        "roomCode": room_code, "platformId": record["platformId"], "gameId": game_id,
        "startedAt": record["startedAt"], "gameDuration": record["duration"],
        "gameMode": record["gameMode"], "mapId": detail.get("mapId"),
        "queueId": record["queueId"], "winningTeamId": winners[0], "players": players,
        "teamTowers": towers if all(type(value) is int for value in towers) else None,
    }


class RoomResults:
    def __init__(self):
        self.room_code = None
        self.active = None
        self.pending = {}
        self.finished = set()
        self.cached = {}
        self.retry_at = {}

    def poll(self, read, send, room_code, puuid, request_error, session=None, allow_upload=True, retry_interval=0):
        if room_code != self.room_code:
            self.__init__()
            self.room_code = room_code
        if session is None:
            session = read("/lol-gameflow/v1/session")
        if not isinstance(session, dict):
            session = {}
        phase = session.get("phase")
        game_data = session.get("gameData") or {}
        game_id = game_id_text(game_data.get("gameId"))
        if game_id and phase in ("InProgress", "InGame", "Reconnect"):
            self.active = game_id
        if phase in ("WaitingForStats", "PreEndOfGame", "EndOfGame", "Lobby", "None"):
            ended = (game_id or self.active) if phase in ("WaitingForStats", "PreEndOfGame", "EndOfGame") else self.active
            if ended and ended not in self.finished:
                self.pending.setdefault(ended, time.monotonic() + 300)
            self.active = None

        for ended, expires in list(self.pending.items()):
            if time.monotonic() > expires:
                del self.pending[ended]
                self.cached.pop(ended, None)
                self.retry_at.pop(ended, None)
                continue
            try:
                report = self.cached.get(ended)
                if report is None:
                    detail = read("/lol-match-history/v1/games/" + ended)
                    report = pack_room_game(detail, ended, room_code)
                    if report is None or not any(player["puuid"] == puuid for player in report["players"]):
                        continue
                    evidence = []
                    for path in ("/lol-match-history/v1/game-timelines/" + ended,
                                 "/lol-end-of-game/v1/eog-stats-block"):
                        try:
                            evidence.append(read(path))
                        except request_error:
                            evidence.append(None)
                    enrich_report(report, *evidence)
                    self.cached[ended] = report
                    self.pending[ended] = time.monotonic() + 86400
                if not allow_upload or time.monotonic() < self.retry_at.get(ended, 0):
                    continue
                self.retry_at[ended] = time.monotonic() + retry_interval
                send(report)
            except (ValueError, TypeError, KeyError, AttributeError):
                continue
            except request_error as error:
                if error.status not in (400, 403, 404, 422, 503):
                    raise
                continue
            self.finished.add(ended)
            del self.pending[ended]
            self.cached.pop(ended, None)
            self.retry_at.pop(ended, None)
            print("本局战绩已分享到房间。", flush=True)
