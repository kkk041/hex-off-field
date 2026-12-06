import io
import unittest
from unittest.mock import MagicMock, Mock, patch

import collector
from history_sync import HistoryResults, fetch_recent
from room_results import RoomResults


def completed_game(game_id=12345):
    return {
        "gameId": game_id, "platformId": "HN10", "gameCreation": 1700000000000,
        "gameDuration": 900, "gameMode": "KIWI", "queueId": 2400, "mapId": 12,
        "endOfGameResult": "GameComplete", "teams": [{"teamId": 100, "win": "Win"}, {"teamId": 200, "win": "Fail"}],
        "participants": [{"participantId": index, "teamId": 100 if index <= 5 else 200,
                          "championId": index, "spell1Id": 4, "spell2Id": 32,
                          "stats": {"win": index <= 5, "totalDamageDealtToChampions": index * 1000}}
                         for index in range(1, 11)],
        "participantIdentities": [{"participantId": index, "player": {"puuid": "host" if index == 1 else f"player-{index}",
                                   "gameName": f"player-{index}", "tagLine": "CN1"}} for index in range(1, 11)],
    }


class HistorySyncTests(unittest.TestCase):
    def test_history_uses_the_same_recent_twenty_range_as_the_client(self):
        read = Mock(return_value={"games": {"games": [{"gameId": 12345}]}})
        self.assertEqual(fetch_recent(read, "test-puuid"), [{"gameId": 12345}])
        self.assertTrue(read.call_args.args[0].endswith("/matches?begIndex=0&endIndex=19"))

    def test_client_requests_are_gets_without_a_body(self):
        opener = MagicMock()
        response = io.BytesIO(b'{}')
        response.status = 200
        opener.open.return_value.__enter__.return_value = response
        with patch("collector.LCU_OPENER", opener):
            collector.lcu_request((12345, "fake-test-token"), "/lol-gameflow/v1/session")
        request = opener.open.call_args.args[0]
        self.assertEqual(request.get_method(), "GET")
        self.assertIsNone(request.data)

    def test_room_and_personal_history_share_one_exact_match_read(self):
        room, history = RoomResults(), HistoryResults()
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        session = {"phase": "InProgress", "gameData": {"gameId": 12345}}
        paths, uploads = [], []

        def read(_credentials, path):
            paths.append(path)
            if path == "/lol-gameflow/v1/session":
                return session
            if path in ("/lol-match-history/v1/game-timelines/12345", "/lol-end-of-game/v1/eog-stats-block"):
                raise collector.CollectorError("optional data not ready", 404)
            self.assertEqual(path, "/lol-match-history/v1/games/12345")
            return completed_game()

        def web(_server, path, _token, body=None):
            if path == "/collector/pending":
                return {"roomCode": "ABC234", "members": []}
            uploads.append((path, body))

        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", side_effect=read), patch("collector.web_request", side_effect=web):
            collector.monitor_once(None, config, None, room, history)
            session["phase"] = "EndOfGame"
            collector.monitor_once(None, config, None, room, history)
            collector.monitor_once(None, config, None, room, history)
        self.assertEqual(paths.count("/lol-match-history/v1/games/12345"), 1)
        self.assertEqual([path for path, _ in uploads].count("/match/report"), 1)
        self.assertEqual([path for path, _ in uploads].count("/collector/history"), 1)
        record = next(body for path, body in uploads if path == "/collector/history")
        self.assertEqual(record["players"][0]["spells"], [4, 32])
        self.assertEqual(record["players"][0]["stats"]["totalDamageDealtToChampions"], 1000)

    def test_previous_game_details_are_rejected_and_save_failure_is_retried(self):
        history, send = HistoryResults(), Mock(side_effect=[collector.CollectorError("retry", 503), None])
        read = Mock(side_effect=[completed_game(11111), completed_game(), completed_game()])
        session = {"phase": "EndOfGame", "gameData": {"gameId": 12345}}
        for _ in range(4):
            history.poll(read, send, session, "host", collector.CollectorError)
        self.assertEqual(send.call_count, 2)
        self.assertEqual(read.call_count, 3)
        self.assertEqual(history.finished, {"12345"})

    def test_personal_history_syncs_without_a_room(self):
        session = {"phase": "EndOfGame", "gameData": {"gameId": 12345}}
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}

        def web(_server, path, _token, body=None):
            if path == "/collector/pending":
                raise collector.CollectorError("no owned room", 403)

        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", side_effect=lambda _credentials, path: session if path == "/lol-gameflow/v1/session" else completed_game()), \
                patch("collector.web_request", side_effect=web) as requests:
            collector.monitor_once(None, config, None, RoomResults(), HistoryResults())
        self.assertIn("/collector/history", [call.args[1] for call in requests.call_args_list])

    def test_personal_history_keeps_support_for_smaller_completed_games(self):
        detail = completed_game()
        detail["participants"] = detail["participants"][:1]
        detail["participantIdentities"] = detail["participantIdentities"][:1]
        send = Mock()
        HistoryResults().poll(Mock(return_value=detail), send,
                              {"phase": "EndOfGame", "gameData": {"gameId": 12345}},
                              "host", collector.CollectorError)
        send.assert_called_once()

    def test_monitor_never_starts_a_background_list_sync(self):
        config = {"server": "http://127.0.0.1:5173"}
        for phase in ["Lobby", "ChampSelect", "InProgress", "EndOfGame"]:
            with self.subTest(phase=phase), \
                    patch("collector.monitor_once", return_value=((1, "test"), "已连接客户端", {"phase": phase})), \
                    patch("collector.sync_history") as sync, patch("collector.time.sleep", side_effect=KeyboardInterrupt):
                with self.assertRaises(KeyboardInterrupt):
                    collector.run_monitor(None, Mock(), config["server"], config)
                sync.assert_not_called()

    def test_manual_backfill_requires_the_client_lobby(self):
        config = {"puuid": "host"}
        for phase, expected in [("InProgress", 1), ("Lobby", 0)]:
            with self.subTest(phase=phase), patch("sys.argv", ["collector.py", "sync-history"]), \
                    patch("collector.load_config", return_value=config), \
                    patch("collector.connect_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                    patch("collector.lcu_request", return_value={"phase": phase}), patch("collector.sync_history") as sync:
                self.assertEqual(collector.main(), expected)
                self.assertEqual(sync.call_count, 1 if phase == "Lobby" else 0)


if __name__ == "__main__":
    unittest.main()
