import unittest
from unittest.mock import Mock, patch

import collector
from coordination import Coordination
from room_results import RoomResults
from history_sync import HistoryResults
from test_history_sync import completed_game


class CoordinationTests(unittest.TestCase):
    def test_idle_polling_is_throttled_but_phase_and_identity_changes_are_immediate(self):
        state = Coordination()
        send = Mock(return_value={"heartbeatSeconds": 15, "role": "standby"})
        with patch("coordination.time.monotonic") as clock:
            for second in range(60):
                clock.return_value = second
                state.sync({"status": "ready", "identity": "A"}, send)
            self.assertEqual(send.call_count, 4)
            clock.return_value = 59
            state.sync({"status": "ready", "identity": "B"}, send)
            self.assertEqual(send.call_count, 5)
            state.sync({"status": "ready", "identity": "B", "phase": "EndOfGame"}, send)
            self.assertEqual(send.call_count, 6)

    def test_network_failures_back_off_even_when_local_phase_changes(self):
        state = Coordination()
        send = Mock(side_effect=collector.CollectorError("offline", 503))
        with patch("coordination.time.monotonic") as clock:
            for second in range(60):
                clock.return_value = second
                with self.assertRaises(collector.CollectorError):
                    state.sync({"phase": str(second)}, send)
            self.assertEqual(send.call_count, 4)
            clock.return_value = 76
            send.side_effect = None
            send.return_value = {"heartbeatSeconds": 10, "role": "primary"}
            self.assertEqual(state.sync({}, send)["role"], "primary")
            self.assertEqual(state.failures, 0)

    def test_standby_caches_room_and_personal_results_and_uploads_after_client_closes(self):
        room, history = RoomResults(), HistoryResults()
        session = {"phase": "EndOfGame", "gameData": {"gameId": 12345}}
        read = Mock(return_value=completed_game())
        room_send, history_send = Mock(), Mock()
        room.poll(read, room_send, "ABC234", "host", collector.CollectorError, session, allow_upload=False)
        history.poll(read, history_send, session, "host", collector.CollectorError, allow_upload=False)
        room_send.assert_not_called()
        history_send.assert_not_called()
        read.side_effect = AssertionError("LCU has closed, cached reports must suffice")
        room.poll(read, room_send, "ABC234", "host", collector.CollectorError, {})
        history.poll(read, history_send, {}, "host", collector.CollectorError)
        room_send.assert_called_once()
        history_send.assert_called_once()

    def test_failed_sync_does_not_skip_end_of_game_observation(self):
        state = Coordination()
        state.queue = {"roomCode": "ABC234", "members": [], "role": "primary", "syncHistory": True}
        config = {"puuid": "host", "server": "http://127.0.0.1:8787", "token": "test"}
        room, history = RoomResults(), HistoryResults()
        session = {"phase": "EndOfGame", "gameData": {"gameId": 12345}}
        def read(_credentials, path):
            return session if path == "/lol-gameflow/v1/session" else completed_game()
        with patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", side_effect=read), \
                patch("collector.web_request", side_effect=collector.CollectorError("offline", 503)) as web:
            with self.assertRaises(collector.CollectorError):
                collector.monitor_once(None, config, None, room, history, None, state)
        self.assertIn("12345", room.cached)
        self.assertIn("12345", history.cached)
        self.assertEqual(web.call_count, 1)

    def test_live_monitor_uses_combined_sync_without_repeated_pending_requests(self):
        state = Coordination()
        config = {"puuid": "host", "server": "http://127.0.0.1:8787", "token": "test"}
        room, history = RoomResults(), HistoryResults()
        session = {"phase": "InProgress", "gameData": {"gameId": 12345}}
        queue = {"roomCode": "ABC234", "members": [], "role": "standby", "syncHistory": False, "heartbeatSeconds": 15}
        with patch("coordination.time.monotonic", return_value=100), \
                patch("collector.probe_lcu", return_value=((1, "test"), {"puuid": "host"})), \
                patch("collector.lcu_request", return_value=session), patch("collector.web_request", return_value=queue) as web:
            for _ in range(3):
                collector.monitor_once(None, config, None, room, history, None, state)
        self.assertEqual(room.active, "12345")
        self.assertEqual(history.active, "12345")
        self.assertEqual(web.call_count, 1)
        self.assertEqual(web.call_args.args[1], "/collector/sync")
