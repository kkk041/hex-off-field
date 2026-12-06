import argparse
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from collector import credential_candidates, read_log


class LogDiscoveryTests(unittest.TestCase):
    def test_connection_arguments_survive_large_log(self):
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "LeagueClientUx.log"
            log.write_bytes(b"--app-port=12345 --remoting-auth-token=test-token\n" + b"x\n" * 1100000)
            self.assertEqual(read_log(log), (12345, "test-token"))

    def test_latest_connection_arguments_take_precedence(self):
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "LeagueClientUx.log"
            log.write_bytes(b"--app-port=12345 --remoting-auth-token=old-token\n"
                            + b"x\n" * 1100000
                            + b"--app-port=12346 --remoting-auth-token=new-token\n")
            self.assertEqual(read_log(log), (12346, "new-token"))

    def test_helper_logs_do_not_displace_main_log(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "2026-12-04T19-45-06_LeagueClientUx.log").write_text(
                "--app-port=12345 --remoting-auth-token=test-token\n", encoding="utf-8")
            for index in range(20):
                (root / f"2026-12-04T20-{index:02d}_LeagueClientUxHelper-renderer.log").touch()
            args = argparse.Namespace(league_dir=root, lockfile=None, log=None)
            with patch("collector.windows_clients", return_value=[]), patch.dict(os.environ, {"ProgramData": directory}):
                self.assertEqual(list(credential_candidates(args)), [(12345, "test-token")])


if __name__ == "__main__":
    unittest.main()
