"""Pair a local League client and resolve pending room identities."""
import argparse
import base64
import getpass
import json
import os
from pathlib import Path
import re
import ssl
import subprocess
import sys
from threading import Thread
import time
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlencode, urlsplit
from urllib.request import HTTPSHandler, HTTPRedirectHandler, ProxyHandler, Request, build_opener

from match_inspection import game_id_text, print_summary, recent_match_id, summarize_match
from local_pairing import LocalPairing, PAIR_CODE, create_pair_server
from history_sync import HistoryResults, fetch_recent, pack_match
from room_results import RoomResults


class CollectorError(Exception):
    def __init__(self, message, status=None):
        super().__init__(message)
        self.status = status


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


WEB_OPENER = build_opener(NoRedirect())
LCU_OPENER = build_opener(NoRedirect(), ProxyHandler({}), HTTPSHandler(context=ssl._create_unverified_context()))
CONFIG = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "Tongzhuo" / "collector.json"
PORT_ARGUMENT = re.compile(r'''--app-port(?:=|\s+)["']?(\d+)(?=["'\s]|$)''')
TOKEN_ARGUMENT = re.compile(r'''--remoting-auth-token(?:=|\s+)["']?([A-Za-z0-9_.~+/=-]+)(?=["'\s]|$)''')


def fetch(opener, url, authorization=None, body=None):
    headers = {"Accept": "application/json"}
    if opener is WEB_OPENER and os.environ.get("HEXOFFFIELD_DESKTOP_VERSION"):
        headers["X-HexOffField-Client"] = "desktop"
        headers["X-HexOffField-Version"] = os.environ["HEXOFFFIELD_DESKTOP_VERSION"]
    if authorization:
        headers["Authorization"] = authorization
    data = None
    if body is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(body, ensure_ascii=False).encode("utf-8")
    try:
        with opener.open(Request(url, data=data, headers=headers), timeout=5) as response:
            return json.load(response) if response.status != 204 else None
    except HTTPError as error:
        try:
            message = json.load(error).get("message")
        except (ValueError, AttributeError):
            message = None
        raise CollectorError(message or f"请求失败（HTTP {error.code}）", error.code) from None
    except (URLError, OSError, ValueError):
        raise CollectorError("无法连接服务，或响应格式异常。") from None


def website_url(raw_url):
    url = urlsplit(raw_url)
    if (url.username or url.password or url.query or url.fragment or url.path not in ("", "/")
            or not url.hostname or (url.scheme != "https"
                and not (url.scheme == "http" and url.hostname in ("127.0.0.1", "localhost", "::1")))):
        raise CollectorError("请输入网站根地址。远程网站请使用 HTTPS。")
    return raw_url.rstrip("/")


def web_request(url, path, token=None, body=None):
    return fetch(WEB_OPENER, url + "/api" + path, f"Bearer {token}" if token else None, body)


def windows_clients():
    if os.name != "nt":
        return []
    command = ("[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new(); "
               "Get-CimInstance Win32_Process -Filter \"Name='LeagueClientUx.exe'\" | "
               "Select-Object ProcessId,ExecutablePath | ConvertTo-Json -Compress")
    try:
        process = subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command],
                                 capture_output=True, timeout=8, encoding="utf-8", errors="replace",
                                 creationflags=subprocess.CREATE_NO_WINDOW)
        value = json.loads(process.stdout or "[]")
    except (OSError, subprocess.SubprocessError, ValueError):
        return []
    return value if isinstance(value, list) else [value] if value else []


def read_lockfile(path, active_pids):
    try:
        _, pid, port, token, protocol = path.read_text(encoding="utf-8-sig").strip().split(":", 4)
        port = int(port)
        if active_pids and int(pid) not in active_pids:
            return None
        if protocol == "https" and token and 0 < port <= 65535:
            return port, token
    except (OSError, ValueError):
        pass
    return None


def read_log(path):
    try:
        with path.open("rb") as handle:
            head = handle.read(1024 * 1024)
            size = handle.seek(0, 2)
            if size > len(head):
                handle.seek(max(len(head), size - 1024 * 1024))
                head += b"\n" + handle.read()
            text = head.decode("utf-8", errors="replace").replace("\x00", "")
    except OSError:
        return None
    for line in reversed(text.splitlines()):
        port = PORT_ARGUMENT.search(line)
        token = TOKEN_ARGUMENT.search(line)
        if port and token:
            port_number = int(port.group(1))
            if 0 < port_number <= 65535:
                return port_number, token.group(1)
    return None


def credential_candidates(args):
    clients = windows_clients()
    pids = {client["ProcessId"] for client in clients if isinstance(client.get("ProcessId"), int)}
    roots = {Path(client["ExecutablePath"]).parent for client in clients if client.get("ExecutablePath")}
    manifest = Path(os.environ.get("ProgramData", "C:/ProgramData")) / "Riot Games" / "RiotClientInstalls.json"
    try:
        associated = json.loads(manifest.read_text(encoding="utf-8-sig")).get("associated_client", {})
        roots.update(Path(path).resolve() for path in associated if "league" in path.lower())
    except (OSError, ValueError, AttributeError):
        pass
    if args.league_dir:
        roots.add(args.league_dir)
    lockfiles = [args.lockfile] if args.lockfile else []
    lockfiles.extend(root / "lockfile" for root in roots)
    for path in dict.fromkeys(lockfiles):
        credentials = read_lockfile(path, pids)
        if credentials:
            yield credentials
    paths = [args.log] if args.log else []
    for root in roots:
        paths.extend([root / "LeagueClientUx.log", root / "Logs" / "LeagueClientUx.log"])
        paths.extend(sorted(root.glob("*LeagueClientUx.log"), reverse=True)[:15])
        for directory in (root / "Logs" / "LeagueClient Logs", root / "Logs" / "LeagueClientUx Logs"):
            paths.extend(directory.glob("*LeagueClientUx.log"))
    for path in dict.fromkeys(paths):
        credentials = read_log(path)
        if credentials:
            yield credentials


def lcu_request(credentials, path):
    port, token = credentials
    secret = base64.b64encode(f"riot:{token}".encode()).decode("ascii")
    return fetch(LCU_OPENER, f"https://127.0.0.1:{port}{path}", f"Basic {secret}")


def identity_from(payload):
    if not isinstance(payload, dict):
        raise CollectorError("客户端返回的游戏身份格式异常。")
    name = payload.get("gameName")
    tag = payload.get("tagLine")
    alias = payload.get("alias")
    if isinstance(alias, dict):
        name = name or alias.get("gameName")
        tag = tag or alias.get("tagLine")
    for field in ("riotId", "displayName"):
        if name and tag:
            break
        value = payload.get(field)
        if isinstance(value, str) and value.count("#") == 1:
            name, tag = value.split("#", 1)
    identity = {"puuid": payload.get("puuid"), "gameName": name, "tagLine": tag}
    if not all(isinstance(value, str) and value.strip() for value in identity.values()):
        raise CollectorError("客户端未返回完整的 Riot ID 或 PUUID。")
    return identity


def connect_lcu(args):
    last_error = None
    for credentials in credential_candidates(args):
        try:
            return credentials, identity_from(lcu_request(credentials, "/lol-summoner/v1/current-summoner"))
        except CollectorError as error:
            last_error = error
    if last_error and last_error.status not in (401, 403, 404):
        raise last_error
    raise CollectorError("未检测到已登录的英雄联盟客户端。请打开客户端，或用 --league-dir / --log 指定位置。")


def inspect_match(args):
    credentials, identity = connect_lcu(args)
    match_id = args.game_id
    try:
        if match_id is None:
            history_base = "/lol-match-history/v1/products/lol/"
            query = "/matches?begIndex=0&endIndex=19"
            try:
                history = lcu_request(credentials, history_base + quote(identity["puuid"], safe="") + query)
            except CollectorError as error:
                if error.status not in (400, 404, 405):
                    raise
                history = lcu_request(credentials, history_base + "current-summoner" + query)
            match_id = recent_match_id(history, args.queue_id)
            if match_id is None:
                queue = f"队列 {args.queue_id} 的" if args.queue_id is not None else ""
                raise ValueError(f"最近战绩里未找到{queue}已结束对局。")
        detail = lcu_request(credentials, "/lol-match-history/v1/games/" + match_id)
        report = summarize_match(detail, match_id, identity["puuid"])
    except ValueError as error:
        raise CollectorError(str(error)) from None
    except CollectorError as error:
        status = f"（HTTP {error.status}）" if error.status else ""
        raise CollectorError(f"客户端战绩读取失败{status}。请确认客户端能打开这局的历史战绩。") from None

    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        print_summary(report)


def lookup(credentials, member):
    name, tag = member["gameName"], member["tagLine"]
    return lookup_exact(credentials, name, tag)


def lookup_endpoints(name, tag):
    base = "/lol-summoner/v1/"
    return (
        base + "alias/lookup?" + urlencode({"gameName": name, "tagLine": tag}),
        base + "summoners/?" + urlencode({"name": f"{name}#{tag}"}),
        base + "summoners/?" + urlencode({"name": name}),
    )


def try_lookup(credentials, name, tag):
    for path in lookup_endpoints(name, tag):
        try:
            payload = lcu_request(credentials, path)
        except CollectorError as error:
            if error.status not in (400, 404, 405, 422):
                raise
            continue
        if not payload:
            continue
        try:
            identity = identity_from(payload)
        except CollectorError:
            # Some client versions expose an incomplete lookup route. Try the
            # next route, but still require the full name and tag to match.
            continue
        if identity["gameName"].lower() == name.lower() and identity["tagLine"].lower() == tag.lower():
            return identity
    return None


def lookup_exact(credentials, name, tag):
    identity = try_lookup(credentials, name, tag)
    if identity:
        return identity
    # A missing route and a missing account can both return 404.
    own = identity_from(lcu_request(credentials, "/lol-summoner/v1/current-summoner"))
    if not try_lookup(credentials, own["gameName"], own["tagLine"]):
        raise CollectorError("当前客户端未提供可用的 Riot ID 查询接口。")
    return None


def load_config():
    try:
        return json.loads(CONFIG.read_text(encoding="utf-8"))
    except FileNotFoundError:
        return None
    except (OSError, ValueError):
        raise CollectorError("无法读取采集器配对配置，请使用 pair 重新配对。") from None


def save_config(config):
    CONFIG.parent.mkdir(parents=True, exist_ok=True)
    temporary = CONFIG.with_suffix(".tmp")
    temporary.write_text(json.dumps(config), encoding="utf-8")
    temporary.replace(CONFIG)


def pair(args):
    waiting = False
    while True:
        try:
            _, identity = connect_lcu(args)
            break
        except CollectorError:
            if not waiting:
                print("正在等待英雄联盟客户端登录，连接后会自动继续配对。", flush=True)
                waiting = True
            time.sleep(5)
    url = website_url(args.server or "http://127.0.0.1:5173")
    code = getpass.getpass("输入网页生成的采集器配对码：").strip().lower()
    result = web_request(url, "/collector/pair", body={"code": code, "identity": identity, "coordinated": True})
    config = {"server": url, "token": result["token"], "puuid": identity["puuid"]}
    save_config(config)
    print("已完成房主身份校验和采集器配对。", flush=True)
    return config


def resolve_pending(credentials, config, queue=None):
    if queue is None:
        queue = web_request(config["server"], "/collector/pending", config["token"])
    retry_message = None
    for member in queue["members"]:
        try:
            resolved = lookup(credentials, member)
        except CollectorError as error:
            retry_message = f"已连接客户端，成员身份校验待重试。{error}"
            continue
        result = {"userId": member["userId"], "requestId": member["requestId"], "identity": resolved}
        try:
            web_request(config["server"], "/collector/identity", config["token"], result)
        except CollectorError as error:
            if error.status != 409:
                raise
            continue
        print("已校验一位房间成员。" if resolved else "有一位成员的 Riot ID 查询不到。", flush=True)
    return queue, retry_message


def bind_once(credentials, config, results, session=None, read=None, queue=None, allow_upload=True, resolve=True):
    if read is None:
        read = lambda path: lcu_request(credentials, path)
    retry_message = None
    if resolve:
        queue, retry_message = resolve_pending(credentials, config, queue)
    if not queue["roomCode"]:
        return retry_message or "已连接当前游戏账号。"
    # Resolve identities before posting a result: a newly joined teammate must
    # already be matched when the backend snapshots the settlement roster.
    try:
        results.poll(
            read,
            lambda report: web_request(config["server"], "/match/report", config["token"], report),
            queue["roomCode"], config["puuid"], CollectorError,
            session=session,
            allow_upload=allow_upload, retry_interval=15 if "role" in queue else 0,
        )
    except CollectorError as error:
        if error.status == 401:
            raise
    return retry_message or f"已连接客户端，房间 {queue['roomCode']}。"


def probe_lcu(args, credentials):
    identity = None
    if credentials:
        try:
            identity = identity_from(lcu_request(credentials, "/lol-summoner/v1/current-summoner"))
        except CollectorError:
            credentials = None
    if credentials is None:
        try:
            credentials, identity = connect_lcu(args)
        except CollectorError:
            pass

    return credentials, identity


def champion_roster(rows):
    if not isinstance(rows, list):
        return {}
    return {row["puuid"]: row["championId"] for row in rows
            if isinstance(row, dict) and isinstance(row.get("puuid"), str)
            and 1 <= len(row["puuid"]) <= 128 and row["puuid"].strip() == row["puuid"]
            and type(row.get("championId")) is int and 0 < row["championId"] < 10000}


def gameflow_from_session(session):
    if not isinstance(session, dict) or not isinstance(session.get("phase"), str):
        return None
    phase = session["phase"]
    game_phases = {"GameStart", "InProgress", "InGame", "Reconnect", "WaitingForStats", "PreEndOfGame", "EndOfGame"}
    data = session.get("gameData")
    game_id = game_id_text(data.get("gameId")) if isinstance(data, dict) and phase in game_phases else None
    flow = {"phase": phase, "gameId": game_id}
    # During selection only the current myTeam snapshot can confirm a pick or trade.
    if phase != "ChampSelect" and isinstance(data, dict):
        champions = {}
        for team in (data.get("teamOne"), data.get("teamTwo")):
            champions.update(champion_roster(team))
        if champions:
            flow["champions"] = champions
    return flow


PARTY_PHASES = {"Lobby", "Matchmaking", "ReadyCheck", "ChampSelect"}
FAST_POLL_PHASES = {"Matchmaking", "ReadyCheck", "ChampSelect"}


def monitor_delay(config, gameflow):
    if not config:
        return 5
    phase = gameflow.get("phase") if isinstance(gameflow, dict) else None
    if phase in FAST_POLL_PHASES:
        return 1
    if phase == "Lobby":
        return 2
    return 5


class PartyRoster:
    def __init__(self):
        self.recent = None
        self.attempt = None
        self.champions = {}

    def observe(self, gameflow, read, owner_puuid, selection_team=None):
        phase = gameflow and gameflow["phase"]
        attempt = gameflow.get("champSelectId") if phase == "ChampSelect" else None
        if self.attempt and (phase != "ChampSelect" or (attempt and self.attempt != attempt)):
            self.recent = None
            self.attempt = None
        if attempt:
            self.attempt = attempt

        # The LCU session can drop teamOne/teamTwo as soon as the match starts.
        # Carry the confirmed champion roster across that short transition so
        # the room can keep showing the matching guide during the game.
        if phase == "ChampSelect":
            current = gameflow.get("champions")
            if isinstance(current, dict) and current:
                self.champions = dict(current)
        elif phase in {"GameStart", "InProgress", "InGame", "Reconnect"}:
            if self.champions and "champions" not in gameflow:
                gameflow["champions"] = dict(self.champions)
        else:
            self.champions = {}

        if phase not in PARTY_PHASES:
            self.recent = None
            return

        try:
            members = read("/lol-lobby/v2/lobby/members")
        except CollectorError:
            members = None
        puuids = [row.get("puuid") if isinstance(row, dict) else None for row in members] if isinstance(members, list) else []
        if (1 <= len(puuids) <= 5 and all(isinstance(puuid, str) and 1 <= len(puuid) <= 128 and puuid == puuid.strip() for puuid in puuids)
                and len(puuids) == len(set(puuids)) and owner_puuid in puuids):
            gameflow["partyPuuids"] = sorted(puuids)
            self.recent = (time.monotonic(), gameflow["partyPuuids"])
        elif phase != "ChampSelect" and isinstance(members, list) and owner_puuid not in puuids:
            # The client explicitly stopped reporting the room owner in this party.
            self.recent = None
        elif phase == "ChampSelect" and self.recent and owner_puuid in self.recent[1]:
            # Extend a confirmed party only while the same selection still accounts for it.
            timestamp, party = self.recent
            now = time.monotonic()
            if now - timestamp <= 30:
                gameflow["partyPuuids"] = party
                if attempt and selection_team and set(party).issubset(selection_team):
                    self.recent = (now, party)


class AccountChanged(CollectorError):
    """The local game identity changed; discard the previous pairing and caches."""


def monitor_once(args, config, credentials, results, history_results=None, party_roster=None, coordination=None):
    credentials, identity = probe_lcu(args, credentials)
    if identity is None:
        state, message = "waitingForLol", "采集器在运行，正在等待英雄联盟客户端登录。"
    else:
        state, message = "ready", "已连接客户端，等待此账号创建或接管房间。"

    session = None
    responses = {}

    def read(path):
        if path not in responses:
            responses[path] = lcu_request(credentials, path)
        return responses[path]

    if state == "ready":
        try:
            session = read("/lol-gameflow/v1/session")
        except CollectorError:
            pass
    gameflow = gameflow_from_session(session)
    if state == "ready" and gameflow is None:
        try:
            phase = read("/lol-gameflow/v1/gameflow-phase")
            gameflow = gameflow_from_session({"phase": phase})
        except CollectorError:
            pass
    selection_team = set()
    if gameflow and gameflow["phase"] == "ChampSelect":
        try:
            selection = read("/lol-champ-select/v1/session")
        except CollectorError:
            selection = None
        attempt = game_id_text(selection.get("gameId")) if isinstance(selection, dict) else None
        if attempt:
            gameflow["champSelectId"] = attempt
        if isinstance(selection, dict) and isinstance(selection.get("myTeam"), list):
            team = selection["myTeam"]
            # A teammate can be in the selection session before choosing a champion.
            selection_team = {row["puuid"] for row in team
                              if isinstance(row, dict) and isinstance(row.get("puuid"), str)}
            champions = champion_roster(team)
            if champions:
                gameflow["champions"] = champions
    if party_roster is not None:
        party_roster.observe(gameflow, read, identity["puuid"] if identity else config["puuid"], selection_team)
    heartbeat = {"status": state, "gameflow": gameflow}
    if identity is not None:
        heartbeat["identity"] = identity
    queue = None
    sync_error = None
    try:
        if coordination is None:
            web_request(config["server"], "/collector/heartbeat", config["token"], heartbeat)
        else:
            queue = coordination.sync(heartbeat, lambda payload: web_request(
                config["server"], "/collector/sync", config["token"], payload))
    except CollectorError as error:
        if error.status == 409 and (coordination is None or coordination.did_sync):
            # Keep the website pairing. The user can add/select this account while
            # the worker continues to check the actual logged-in client.
            try:
                resolve_pending(credentials, config)
            except CollectorError:
                pass
        if coordination is None or error.status in (401, 409):
            raise
        sync_error = error
        queue = coordination.queue
    if sync_error is None and identity is not None and identity["puuid"] != config["puuid"]:
        config["puuid"] = identity["puuid"]
        results.__init__()
        if history_results is not None:
            history_results.__init__()
        if party_roster is not None:
            party_roster.__init__()

    if coordination is not None:
        # Never associate a changed, unconfirmed local account with the old account.
        can_observe = identity is None or identity["puuid"] == config["puuid"]
        if can_observe:
            queue = queue or {"roomCode": results.room_code or "", "members": []}
            healthy = sync_error is None
            if state == "ready" and healthy and coordination.did_sync:
                try:
                    queue, retry_message = resolve_pending(credentials, config, queue)
                    message = retry_message or message
                except CollectorError as error:
                    if error.status == 401:
                        raise
                    message = str(error)
            if queue["roomCode"]:
                message = bind_once(credentials, config, results, session or {}, read,
                                    queue, healthy and queue.get("uploadRoom", queue.get("role") == "primary"), False)
            if history_results is not None:
                history_results.poll(read,
                    lambda record: web_request(config["server"], "/collector/history", config["token"], record),
                    session or {}, config["puuid"], CollectorError,
                    allow_upload=healthy and queue.get("syncHistory", False), retry_interval=15)
        if sync_error is not None:
            raise sync_error
    elif state == "ready":
        try:
            message = bind_once(credentials, config, results, session, read)
        except CollectorError as error:
            if error.status != 403:
                raise
        if history_results is not None:
            history_results.poll(
                read,
                lambda record: web_request(config["server"], "/collector/history", config["token"], record),
                session, config["puuid"], CollectorError,
            )
    return credentials, message, gameflow


def watch(args, config):
    url = website_url(args.server or (config and config["server"]) or "http://127.0.0.1:5173")
    if config and config["server"] != url:
        config = None
    site_origin = website_url(getattr(args, "site_origin", None) or url)
    with create_pair_server(site_origin) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            run_monitor(args, server.pairing, url, config)
        finally:
            server.shutdown()


def sync_history(credentials, config):
    def read(path):
        return lcu_request(credentials, path)

    history = fetch_recent(read, config["puuid"])
    saved = web_request(config["server"], "/collector/history", config["token"])
    known = {(record["platformId"], record["gameId"]) for record in saved}
    for entry in history[:20]:
        game_id = game_id_text(entry.get("gameId"))
        if (str(entry.get("platformId", "")).upper(), game_id) in known:
            continue
        try:
            detail = read("/lol-match-history/v1/games/" + game_id)
            record = pack_match(detail, entry)
        except (CollectorError, ValueError, TypeError, KeyError):
            continue
        if sum(player["puuid"] == config["puuid"] for player in record["players"]) != 1:
            continue
        try:
            web_request(config["server"], "/collector/history", config["token"], record)
        except CollectorError as error:
            if error.status != 422:
                raise


class DesktopPairing(LocalPairing):
    def publish(self, status):
        super().publish(status)
        print("HEX_STATUS " + self.status, flush=True)

    def read_commands(self):
        for line in sys.stdin:
            code = line.strip()
            if re.fullmatch(r"[0-9a-f]{32}", code):
                self.accept(code)
        # stdin is owned by the desktop process. Exit if it closes unexpectedly.
        os._exit(0)


class WebWindowPairing(DesktopPairing):
    """Keep the web session in the browser. Only the tab that paired can mirror a deal."""
    channel = None
    pending_action = None
    round_id = None

    def accept_web(self, code, origin, channel):
        with self.lock:
            if self.status != "available" or self.code is not None:
                return False
            self.channel = (origin, channel) if isinstance(channel, str) and PAIR_CODE.fullmatch(channel) else None
            self.code, self.status = code, "connecting"
            self.pending_action = self.round_id = None
        print("HEX_STATUS connecting", flush=True)
        return True

    def exchange(self, origin, data):
        with self.lock:
            if self.status != "linked" or self.channel != (origin, data.get("channel")):
                return 403, None
            view = data.get("view")
            if view is not None and not isinstance(view, dict):
                return 400, None
            self.round_id = view.get("roundId") if view else None
            action, self.pending_action = self.pending_action, None
            if action and action.get("roundId") != self.round_id:
                action = None
            print("HEX_DRAFT " + json.dumps(view, ensure_ascii=False, separators=(",", ":")), flush=True)
            return 200, {"action": action}

    def read_commands(self):
        for line in sys.stdin:
            try:
                action = json.loads(line)
                with self.lock:
                    if (self.status == "linked" and self.round_id is not None
                            and action.get("roundId") == self.round_id
                            and action.get("kind") in ("pick", "refresh", "binding")):
                        self.pending_action = action
            except (ValueError, AttributeError):
                continue
        os._exit(0)


def run_web_window(args, url):
    pairing = WebWindowPairing(url)
    Thread(target=pairing.read_commands, daemon=True).start()
    try:
        server = create_pair_server(url, bridge=pairing)
    except OSError:
        pairing.publish("portBusy")
        while True:
            time.sleep(3)
            try:
                server = create_pair_server(url, bridge=pairing)
                break
            except OSError:
                continue
    with server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            run_monitor(args, pairing, url, None)
        finally:
            server.shutdown()


def manual_console_code(args):
    if os.name != "nt" or not getattr(args, "interactive", False):
        return None
    import msvcrt
    if not msvcrt.kbhit() or msvcrt.getwch().lower() != "p":
        return None
    code = getpass.getpass("粘贴网页配对码，取消可直接回车：").strip().lower()
    if PAIR_CODE.fullmatch(code):
        return code
    if code:
        print("配对码格式有误，请重新复制。", flush=True)
    return None


def run_monitor(args, pairing, url, config):
    from coordination import Coordination
    previous_message = None
    credentials = None
    room_results = RoomResults()
    history_results = HistoryResults()
    party_roster = PartyRoster()
    coordination = Coordination()
    while True:
        gameflow = None
        if config:
            pairing.publish("linked")
            try:
                previous_puuid = config.get("puuid")
                credentials, message, gameflow = monitor_once(args, config, credentials, room_results, history_results, party_roster, coordination)
                if previous_puuid != config.get("puuid") and not isinstance(pairing, DesktopPairing):
                    save_config(config)
                if gameflow and gameflow["phase"] == "ChampSelect" and "partyPuuids" not in gameflow:
                    message = "已进入英雄选择，但客户端未返回组队名单，暂时无法发牌。"
            except CollectorError as error:
                if error.status == 401 or isinstance(error, AccountChanged):
                    if not isinstance(pairing, DesktopPairing) and load_config() == config:
                        CONFIG.unlink(missing_ok=True)
                    config = None
                    room_results = RoomResults()
                    history_results = HistoryResults()
                    party_roster = PartyRoster()
                    coordination = Coordination()
                    pairing.publish("checking")
                message = str(error)
        else:
            credentials, identity = probe_lcu(args, credentials)
            code = pairing.take_code()
            if identity and not code:
                code = manual_console_code(args)
            if not identity:
                pairing.publish("waitingForLol")
                message = "采集器正在等待英雄联盟客户端登录。"
            elif code:
                try:
                    result = web_request(url, "/collector/pair", body={"code": code, "identity": identity, "coordinated": True})
                    config = {"server": url, "token": result["token"], "puuid": identity["puuid"]}
                    if not isinstance(pairing, DesktopPairing):
                        save_config(config)
                    pairing.publish("linked")
                    message = "已自动连接同桌账号和英雄联盟客户端。"
                except CollectorError as error:
                    pairing.publish("identityConflict" if error.status == 409 else "available")
                    message = str(error)
            else:
                pairing.publish("available")
                message = "已检测到英雄联盟，正在等 HexOffField 网页完成配对。"
                if getattr(args, "interactive", False):
                    message += " 如果网页未连上，按 P 输入设置里生成的配对码。"
        if message != previous_message:
            print(message, flush=True)
            previous_message = message
        time.sleep(monitor_delay(config, gameflow))


def main():
    parser = argparse.ArgumentParser(description="同桌国服身份校验采集器")
    parser.add_argument("command", nargs="?", choices=("pair", "bind", "watch", "check", "inspect-match", "sync-history", "desktop", "web-window"), default="bind")
    parser.add_argument("--interactive", action="store_true", help="允许从 Windows 控制台手动输入配对码")
    parser.add_argument("--server", help="网站根地址，初次配对时使用")
    parser.add_argument("--site-origin", help="浏览器网站根地址；本机穿透部署可与仅本机访问的 --server 分开配置")
    parser.add_argument("--league-dir", type=Path, help="LeagueClientUx.exe 所在目录")
    parser.add_argument("--lockfile", type=Path, help="指定客户端 lockfile")
    parser.add_argument("--log", type=Path, help="指定 LeagueClientUx 日志")
    match_filter = parser.add_mutually_exclusive_group()
    match_filter.add_argument("--game-id", help="inspect-match 指定已结束对局的 ID")
    match_filter.add_argument("--queue-id", type=int, help="inspect-match 只查最近的指定队列")
    parser.add_argument("--json", action="store_true", help="inspect-match 输出 JSON 字段清单")
    args = parser.parse_args()
    if args.game_id is not None and game_id_text(args.game_id) is None:
        parser.error("--game-id 必须是有效的数字局号")
    try:
        if args.command == "check":
            connect_lcu(args)
            print("已连接英雄联盟客户端，可以读取当前游戏身份。")
        elif args.command == "pair":
            pair(args)
        elif args.command == "inspect-match":
            inspect_match(args)
        elif args.command == "sync-history":
            config = load_config()
            if not config:
                raise CollectorError("请先在网页完成采集器配对。")
            credentials, identity = connect_lcu(args)
            if identity["puuid"] != config["puuid"]:
                raise CollectorError("当前 LOL 账号和已配对账号不同。")
            session = lcu_request(credentials, "/lol-gameflow/v1/session")
            if not isinstance(session, dict) or session.get("phase") not in ("None", "Lobby"):
                raise CollectorError("请回到客户端大厅后，再手动补同步历史战绩。")
            sync_history(credentials, config)
            print("最近 20 局历史战绩已补同步。")
        elif args.command == "web-window":
            sys.stdout.reconfigure(encoding="utf-8")
            run_web_window(args, website_url(args.server or "http://127.0.0.1:8787"))
        elif args.command == "desktop":
            url = website_url(args.server or "http://127.0.0.1:8787")
            sys.stdout.reconfigure(encoding="utf-8")
            pairing = DesktopPairing(url)
            Thread(target=pairing.read_commands, daemon=True).start()
            run_monitor(args, pairing, url, None)
        else:
            watch(args, load_config())
    except KeyboardInterrupt:
        print("\n采集器已停止。")
    except (CollectorError, OSError) as error:
        print(error)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

