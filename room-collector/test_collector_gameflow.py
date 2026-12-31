import unittest
from unittest.mock import Mock, patch

import collector
from room_results import RoomResults


class GameflowTests(unittest.TestCase):
    def test_selection_follows_trades_and_never_reuses_game_data(self):
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        session = {"phase": "ChampSelect", "gameData": {"teamOne": [{"puuid": "host", "championId": 81}]}}
        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.bind_once"), patch("collector.web_request") as web, \
                patch("collector.lcu_request") as read:
            for host, guest in [(53, 22), (22, 53), (0, 53)]:
                team = [{"puuid": "host", "championId": host, "championPickIntent": 81},
                        {"puuid": "guest", "championId": guest}]
                read.side_effect = [session, {"gameId": 123, "myTeam": team}]
                collector.monitor_once(None, config, None, Mock())
                expected = {"guest": guest}
                if host:
                    expected["host"] = host
                self.assertEqual(web.call_args.args[3]["gameflow"]["champions"], expected)
            for selection in [collector.CollectorError("cancelled"), {"gameId": 456, "myTeam": []}]:
                read.side_effect = [session, selection]
                collector.monitor_once(None, config, None, Mock())
                self.assertNotIn("champions", web.call_args.args[3]["gameflow"])

    def test_confirmed_party_can_survive_long_selection_but_not_a_new_attempt(self):
        roster = collector.PartyRoster()
        read = Mock(return_value=[{"puuid": "host"}, {"puuid": "guest"}])
        with patch("collector.time.monotonic", side_effect=[0, 20, 40, 60]):
            roster.observe({"phase": "ReadyCheck"}, read, "host")
            read.side_effect = collector.CollectorError("not available")
            for picks in [{"host": 22}, {"host": 22, "guest": 53}, {"host": 53, "guest": 22}]:
                flow = {"phase": "ChampSelect", "champSelectId": "123", "champions": picks}
                roster.observe(flow, read, "host", {"host", "guest", "other"})
                self.assertEqual(flow["partyPuuids"], ["guest", "host"])
            new_flow = {"phase": "ChampSelect", "champSelectId": "456"}
            roster.observe(new_flow, read, "host")
            self.assertNotIn("partyPuuids", new_flow)

    def test_champion_roster_survives_selection_to_game_transition(self):
        roster = collector.PartyRoster()
        read = Mock(side_effect=collector.CollectorError("not available"))
        selected = {"phase": "ChampSelect", "champSelectId": "123", "champions": {"host": 72}}
        roster.observe(selected, read, "host")
        self.assertEqual(roster.champions, {"host": 72})

        playing = {"phase": "InProgress", "gameId": "456"}
        roster.observe(playing, read, "host")
        self.assertEqual(playing["champions"], {"host": 72})

        roster.observe({"phase": "Lobby"}, read, "host")
        next_game = {"phase": "InProgress", "gameId": "789"}
        roster.observe(next_game, read, "host")
        self.assertNotIn("champions", next_game)

    def test_champion_roster_carries_only_valid_identity_and_hero_pairs(self):
        rows = [{"puuid": "player-1", "championId": 22}, {"puuid": "player-2", "championId": 16},
                {"puuid": "", "championId": 1}, {"puuid": "player-3", "championId": True},
                {"puuid": "player-4", "championId": 0}, None]
        self.assertEqual(collector.champion_roster(rows), {"player-1": 22, "player-2": 16})
        flow = collector.gameflow_from_session({"phase": "InProgress", "gameData": {"gameId": 123, "teamOne": rows}})
        self.assertEqual(flow["champions"], {"player-1": 22, "player-2": 16})

    def test_queue_and_champion_select_are_polled_quickly(self):
        config = {"puuid": "host"}
        for phase in ["Matchmaking", "ReadyCheck", "ChampSelect"]:
            with self.subTest(phase=phase):
                self.assertEqual(collector.monitor_delay(config, {"phase": phase}), 1)
        self.assertEqual(collector.monitor_delay(config, {"phase": "Lobby"}), 2)
        self.assertEqual(collector.monitor_delay(config, {"phase": "InProgress"}), 5)
        self.assertEqual(collector.monitor_delay(config, None), 5)
        self.assertEqual(collector.monitor_delay(None, {"phase": "ChampSelect"}), 5)

    def test_party_is_refreshed_before_play_and_only_cached_across_queue_transition(self):
        roster = collector.PartyRoster()
        read = Mock(return_value=[{"puuid": "host"}, {"puuid": "guest"}])

        def observe(phase):
            flow = {"phase": phase}
            roster.observe(flow, read, "host")
            return flow.get("partyPuuids")

        self.assertEqual(observe("Lobby"), ["guest", "host"])
        read.side_effect = collector.CollectorError("not available")
        self.assertEqual(observe("ChampSelect"), ["guest", "host"])
        read.side_effect = None
        read.return_value = []
        self.assertEqual(observe("ChampSelect"), ["guest", "host"])
        read.return_value = [{"puuid": "host"}]
        self.assertEqual(observe("ReadyCheck"), ["host"])
        read.side_effect = collector.CollectorError("not available")
        self.assertEqual(observe("ChampSelect"), ["host"])
        self.assertIsNone(observe("InProgress"))
        self.assertIsNone(observe("ChampSelect"))

        read.side_effect = None
        read.return_value = [{"puuid": "host"}]
        with patch("collector.time.monotonic", side_effect=[100, 131]):
            self.assertEqual(observe("Lobby"), ["host"])
            read.side_effect = collector.CollectorError("not available")
            self.assertIsNone(observe("ChampSelect"))

        read.side_effect = None
        self.assertEqual(observe("Lobby"), ["host"])
        read.return_value = [{"puuid": "another"}]
        self.assertIsNone(observe("ReadyCheck"))
        read.side_effect = collector.CollectorError("not available")
        self.assertIsNone(observe("ChampSelect"))

    def test_game_identity_is_not_carried_into_the_next_lobby(self):
        session = {"phase": "InProgress", "gameData": {"gameId": 9114340644}}
        self.assertEqual(collector.gameflow_from_session(session), {"phase": "InProgress", "gameId": "9114340644"})
        session["phase"] = "Lobby"
        self.assertEqual(collector.gameflow_from_session(session), {"phase": "Lobby", "gameId": None})
        for value in [None, {}, {"phase": None}]:
            self.assertIsNone(collector.gameflow_from_session(value))
        self.assertIsNone(collector.gameflow_from_session({"phase": "InProgress", "gameData": {"gameId": True}})["gameId"])

    def test_heartbeat_reports_selection_identity_and_requeue_when_session_is_unavailable(self):
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.bind_once"), patch("collector.web_request") as web, \
                patch("collector.lcu_request") as read:
            read.side_effect = [{"phase": "ChampSelect"}, {"gameId": 12345}]
            collector.monitor_once(None, config, None, Mock())
            self.assertEqual(web.call_args.args[3]["gameflow"], {
                "phase": "ChampSelect", "gameId": None, "champSelectId": "12345",
            })
            read.side_effect = [collector.CollectorError("unavailable", 404), "Matchmaking"]
            collector.monitor_once(None, config, None, Mock())
            self.assertEqual(web.call_args.args[3]["gameflow"], {
                "phase": "Matchmaking", "gameId": None,
            })

    def test_one_observation_drives_heartbeat_and_result_tracking(self):
        session = {"phase": "InProgress", "gameData": {"gameId": 12345}}
        results = RoomResults()
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", return_value=session) as read, \
                patch("collector.web_request", return_value={"roomCode": "ABC234", "members": []}) as web:
            collector.monitor_once(None, config, None, results)
        read.assert_called_once_with((1, "test"), "/lol-gameflow/v1/session")
        self.assertEqual(web.call_args_list[0].args[3], {
            "status": "ready", "gameflow": {"phase": "InProgress", "gameId": "12345"}, "identity": {"puuid": "host"},
        })
        self.assertEqual(results.active, "12345")

    def test_unavailable_session_still_reports_actual_account(self):
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", side_effect=collector.CollectorError("unavailable")), \
                patch("collector.bind_once", return_value="connected"), patch("collector.web_request") as web:
            collector.monitor_once(None, config, None, Mock())
            self.assertEqual(web.call_args.args[3], {"status": "ready", "gameflow": None, "identity": {"puuid": "host"}})


if __name__ == "__main__":
    unittest.main()
