import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

import collector


class AccountSwitchTests(unittest.TestCase):
    def test_rejected_identity_never_reports_matches_or_replaces_confirmed_identity(self):
        for error in [collector.CollectorError("select account", 409), collector.CollectorError("offline")]:
            config = {"server": "http://127.0.0.1:5173", "puuid": "A", "token": "same-user-token"}
            with self.subTest(error=error), \
                    patch("collector.probe_lcu", return_value=((1, "local"), {"puuid": "B"})), \
                    patch("collector.web_request", side_effect=error), patch("collector.resolve_pending") as pending, \
                    patch("collector.lcu_request", return_value={}), patch("collector.bind_once") as report:
                with self.assertRaises(collector.CollectorError):
                    collector.monitor_once(None, config, None, Mock())
                report.assert_not_called()
                self.assertEqual(config["puuid"], "A")
                self.assertEqual(pending.call_count, int(error.status == 409))

    def test_confirmed_switch_resets_caches_and_uses_new_identity(self):
        config = {"server": "http://127.0.0.1:5173", "puuid": "A", "token": "same-user-token"}
        from room_results import RoomResults
        from history_sync import HistoryResults
        results, history, party = RoomResults(), HistoryResults(), collector.PartyRoster()
        results.active = "123"
        party.recent = (0, ["A"])
        with patch("collector.probe_lcu", return_value=((1, "local"), {"puuid": "B"})), \
                patch("collector.web_request"), patch("collector.lcu_request", return_value={}), \
                patch("collector.bind_once", return_value="connected") as report, \
                patch.object(history, "poll"):
            collector.monitor_once(None, config, None, results, history, party)
        self.assertEqual(config["puuid"], "B")
        self.assertIsNone(results.active)
        self.assertIsNone(party.recent)
        self.assertEqual(report.call_args.args[1]["puuid"], "B")

    def test_a_to_b_to_a_recreates_caches_and_saves_only_current_pairing(self):
        old = {"server": "http://127.0.0.1:5173", "puuid": "A", "token": "old-token"}
        pairing = Mock()
        pairing.take_code.side_effect = ["code-b", "code-a"]
        args = SimpleNamespace(interactive=False)
        with tempfile.TemporaryDirectory() as directory, \
                patch("collector.CONFIG", Path(directory) / "collector.json"), \
                patch("collector.monitor_once", side_effect=[collector.AccountChanged("changed"), collector.AccountChanged("changed"), ((1, "local"), "ready", None)]) as monitor, \
                patch("collector.probe_lcu", side_effect=[((1, "local"), {"puuid": "B"}), ((2, "local"), {"puuid": "A"})]), \
                patch("collector.web_request", side_effect=[{"token": "b-token"}, {"token": "a-new-token"}]), \
                patch("collector.time.sleep", side_effect=[None, None, None, None, KeyboardInterrupt]):
            collector.save_config(old)
            with self.assertRaises(KeyboardInterrupt):
                collector.run_monitor(args, pairing, old["server"], old)
            calls = monitor.call_args_list
            self.assertEqual([call.args[1]["puuid"] for call in calls], ["A", "B", "A"])
            for index in [3, 4, 5]:
                self.assertIsNot(calls[0].args[index], calls[1].args[index])
                self.assertIsNot(calls[1].args[index], calls[2].args[index])
            self.assertEqual(collector.load_config()["token"], "a-new-token")


if __name__ == "__main__":
    unittest.main()
