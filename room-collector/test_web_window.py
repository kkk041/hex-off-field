import json
from http.client import HTTPConnection
from threading import Thread
import unittest
from unittest.mock import patch

from collector import WebWindowPairing
from local_pairing import create_pair_server


class WebWindowTests(unittest.TestCase):
    def setUp(self):
        self.origin = "https://hexofffield.com"
        self.bridge = WebWindowPairing(self.origin)
        self.server = create_pair_server(self.origin, port=0, bridge=self.bridge)
        Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.channel = "a" * 32

    def request(self, path, data=None, origin=None):
        conn = HTTPConnection("127.0.0.1", self.server.server_port, timeout=3)
        headers = {"Origin": origin or self.origin, "Content-Type": "application/json"}
        conn.request("GET" if data is None else "POST", path, None if data is None else json.dumps(data), headers)
        response = conn.getresponse()
        result = response.status, json.loads(response.read() or b"null")
        conn.close()
        return result

    @patch("builtins.print")
    def test_pair_and_exchange_only_for_paired_browser(self, output):
        self.bridge.publish("available")
        self.assertEqual(self.request("/status", origin="https://elsewhere.example")[0], 403)
        self.assertEqual(self.request("/status", origin="https://www.hexofffield.com")[0], 200)
        self.assertEqual(self.request("/status")[1], {"status": "available", "draftBridge": True})
        data = {"code": "b" * 32, "channel": self.channel}
        self.assertEqual(self.request("/pair", data)[0], 202)
        self.assertEqual(self.request("/pair", data)[0], 409)
        self.assertEqual(self.bridge.take_code(), data["code"])
        view = {"roundId": 4}
        deal = {"channel": self.channel, "view": view}
        self.assertEqual(self.request("/draft", deal)[0], 403)
        self.bridge.publish("linked")
        self.assertEqual(self.request("/draft", deal, "https://www.hexofffield.com")[0], 403)
        self.assertEqual(self.request("/draft", dict(deal, channel="c" * 32))[0], 403)
        self.assertEqual(self.request("/draft", deal)[0], 200)
        output.assert_called_with('HEX_DRAFT {"roundId":4}', flush=True)
        self.bridge.pending_action = {"kind": "pick", "roundId": 4}
        self.assertEqual(self.request("/draft", deal)[1]["action"]["kind"], "pick")
        self.assertIsNone(self.request("/draft", deal)[1]["action"])
        self.bridge.pending_action = {"kind": "pick", "roundId": 4}
        self.assertIsNone(self.request("/draft", dict(deal, view={"roundId": 5}))[1]["action"])
        self.request("/draft", dict(deal, view=None))
        output.assert_called_with("HEX_DRAFT null", flush=True)
