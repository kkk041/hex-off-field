import unittest
from unittest.mock import Mock, patch

from collector import CollectorError, bind_once, identity_from, try_lookup


class IdentityLookupTests(unittest.TestCase):
    def test_alias_response_matches_teammate_without_a_second_lookup(self):
        payload = {"alias": {"gameName": "队友", "tagLine": "12345"}, "puuid": "player-id"}
        with patch("collector.lcu_request", return_value=payload) as request:
            self.assertEqual(try_lookup(None, "队友", "12345"), {
                "gameName": "队友", "tagLine": "12345", "puuid": "player-id",
            })
            self.assertEqual(request.call_count, 1)

    def test_incomplete_response_falls_back_to_another_route(self):
        valid = {"gameName": "队友", "tagLine": "12345", "puuid": "player-id"}
        with patch("collector.lcu_request", side_effect=[{"puuid": "player-id"}, valid]):
            self.assertEqual(try_lookup(None, "队友", "12345"), valid)

    def test_wrong_tag_is_never_bound_and_unsupported_route_is_skipped(self):
        wrong = {"alias": {"gameName": "队友", "tagLine": "99999"}, "puuid": "other-id"}
        with patch("collector.lcu_request", side_effect=[wrong, {}, CollectorError("unsupported", 422)]):
            self.assertIsNone(try_lookup(None, "队友", "12345"))

    def test_authentication_failure_is_not_treated_as_a_missing_account(self):
        with patch("collector.lcu_request", side_effect=CollectorError("expired", 401)):
            with self.assertRaises(CollectorError):
                try_lookup(None, "队友", "12345")

    def test_incomplete_alias_is_rejected(self):
        with self.assertRaises(CollectorError):
            identity_from({"alias": {"gameName": "队友"}, "puuid": "player-id"})

    def test_one_failed_teammate_does_not_block_others_or_result_collection(self):
        members = [
            {"userId": 2, "requestId": "first", "gameName": "甲", "tagLine": "1"},
            {"userId": 3, "requestId": "second", "gameName": "乙", "tagLine": "2"},
        ]
        identity = {"gameName": "乙", "tagLine": "2", "puuid": "second-id"}
        events = []

        def request(server, path, token, body=None):
            if path == "/collector/pending":
                return {"roomCode": "ABC123", "members": members}
            self.assertEqual(path, "/collector/identity")
            self.assertEqual(body["userId"], 3)
            self.assertEqual(body["identity"], identity)
            events.append("verified")

        results = Mock()
        results.poll.side_effect = lambda *args, **kwargs: events.append("report")
        with patch("collector.web_request", side_effect=request), \
                patch("collector.lookup", side_effect=[CollectorError("retry"), identity]):
            message = bind_once(None, {"server": "local", "token": "test", "puuid": "owner-id"}, results)
        self.assertIn("待重试", message)
        self.assertEqual(events, ["verified", "report"])


if __name__ == "__main__":
    unittest.main()
