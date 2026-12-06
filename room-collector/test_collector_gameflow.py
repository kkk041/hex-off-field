import unittest
from unittest.mock import Mock, patch

import collector
from room_results import RoomResults


class GameflowTests(unittest.TestCase):
    def test_game_identity_is_not_carried_into_the_next_lobby(self):
        session = {"phase": "InProgress", "gameData": {"gameId": 9114340644}}
        self.assertEqual(collector.gameflow_from_session(session), {"phase": "InProgress", "gameId": "9114340644"})
        session["phase"] = "Lobby"
        self.assertEqual(collector.gameflow_from_session(session), {"phase": "Lobby", "gameId": None})
        for value in [None, {}, {"phase": None}]:
            self.assertIsNone(collector.gameflow_from_session(value))
        self.assertIsNone(collector.gameflow_from_session({"phase": "InProgress", "gameData": {"gameId": True}})["gameId"])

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
            "status": "ready", "gameflow": {"phase": "InProgress", "gameId": "12345"},
        })
        self.assertEqual(results.active, "12345")

    def test_unavailable_session_and_account_mismatch_clear_state(self):
        config = {"puuid": "host", "server": "http://127.0.0.1:5173", "token": "test-token"}
        for puuid, status in [("host", "ready"), ("other", "accountMismatch")]:
            with self.subTest(status=status), \
                    patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": puuid})), \
                    patch("collector.lcu_request", side_effect=collector.CollectorError("unavailable")), \
                    patch("collector.bind_once", return_value="connected"), \
                    patch("collector.web_request") as web:
                collector.monitor_once(None, config, None, Mock())
                self.assertEqual(web.call_args.args[3], {"status": status, "gameflow": None})


if __name__ == "__main__":
    unittest.main()
