import copy
import unittest

from match_events import enrich_report


def fixture():
    players = [{"participantId": i, "teamId": 100 if i <= 5 else 200,
                "puuid": f"p{i}", "championId": i,
                "stats": {"totalDamageDealtToChampions": 50000 if i == 6 else 10000,
                          "kills": 2 if i == 1 else 0, "deaths": 2 if i == 6 else 0}}
               for i in range(1, 11)]
    report = {"gameId": "12345", "gameDuration": 900, "players": players}
    timeline = {"frames": [{"events": [{"type": "CHAMPION_KILL", "killerId": 1, "victimId": 6,
                                        "timestamp": t} for t in (100000, 200000)]}]}
    eog = {"gameId": 12345, "teams": [{"players": [{"puuid": "p1", "championId": 1,
            "teamId": 100, "stats": {"nexusKills": 1, "nexusTakedowns": 1}}]}]}
    return report, timeline, eog


class MatchEventTests(unittest.TestCase):
    def test_revenge_consumes_one_prior_death_per_personal_kill(self):
        report, timeline, _ = fixture()
        events = []
        for killer, victim in [(6, 1), (1, 6), (1, 6), (6, 1), (6, 1), (1, 6), (1, 6)]:
            events.append({"type": "CHAMPION_KILL", "killerId": killer, "victimId": victim,
                           "timestamp": 10000 * (len(events) + 1)})
        timeline["frames"][0]["events"] = events
        for player in report["players"]:
            player["stats"]["kills"] = sum(e["killerId"] == player["participantId"] for e in events)
            player["stats"]["deaths"] = sum(e["victimId"] == player["participantId"] for e in events)
        enrich_report(report, timeline)
        self.assertEqual(report["players"][0]["stats"]["hexRevengeCount"], 3)
        report["players"][0]["stats"].pop("hexRevengeCount")
        timeline["frames"][0]["events"].pop()
        enrich_report(report, timeline)
        self.assertNotIn("hexRevengeCount", report["players"][0]["stats"])

    def test_remaining_gold_comes_from_latest_valid_frame(self):
        report, timeline, _ = fixture()
        timeline["frames"][0].update(
            timestamp=900000, participantFrames={
                "1": {"currentGold": 1800, "totalGold": 11000},
                "2": {"currentGold": 0},
                "3": {"currentGold": -1},
                "4": {"currentGold": True},
            })
        timeline["frames"].extend([
            {"timestamp": 840000, "events": [], "participantFrames": {"1": {"currentGold": 900}}},
            {"timestamp": 999999, "events": [], "participantFrames": {"1": {"currentGold": 5000}}},
        ])
        enrich_report(report, timeline)
        self.assertEqual(report["players"][0]["stats"]["remainingGold"], 1800)
        self.assertEqual(report["players"][1]["stats"]["remainingGold"], 0)
        self.assertNotIn("remainingGold", report["players"][2]["stats"])
        self.assertNotIn("remainingGold", report["players"][3]["stats"])
        self.assertEqual(report["players"][0]["stats"]["hexDamageLeaderKills"], 2)
        self.assertEqual(report["players"][0]["stats"]["hexKillsAgainst6"], 2)
        self.assertEqual(report["players"][0]["stats"]["hexKillBreakdownVerified"], 1)

    def test_exact_kill_pairs_and_nexus_owner_are_preserved(self):
        report, timeline, eog = fixture()
        enrich_report(report, timeline, eog)
        self.assertEqual(report["players"][0]["stats"]["hexDamageLeaderKills"], 2)
        self.assertEqual(report["players"][1]["stats"]["hexDamageLeaderKills"], 0)
        self.assertTrue(all(p["stats"]["hexTimelineVerified"] == 1 for p in report["players"]))
        self.assertEqual(report["players"][0]["stats"]["nexusKills"], 1)
        self.assertEqual(report["players"][0]["stats"]["hexLastKillAtMs"], 200000)
        self.assertNotIn("hexLastKillAtMs", report["players"][1]["stats"])

    def test_incomplete_duplicate_or_invalid_timeline_cannot_award_commander(self):
        for change in [lambda t: t["frames"][0]["events"].pop(),
                       lambda t: t["frames"][0]["events"].append(copy.deepcopy(t["frames"][0]["events"][-1])),
                       lambda t: t["frames"][0]["events"][0].update(killerId=2),
                       lambda t: t["frames"][0]["events"][0].update(victimId=99)]:
            report, timeline, eog = fixture()
            change(timeline)
            enrich_report(report, timeline, eog)
            self.assertNotIn("hexTimelineVerified", report["players"][0]["stats"])
            self.assertNotIn("hexFollowupKills10s", report["players"][0]["stats"])
            self.assertNotIn("hexDeathTriples60s", report["players"][0]["stats"])
            self.assertNotIn("hexLastKillAtMs", report["players"][0]["stats"])
            self.assertNotIn("hexKillBreakdownVerified", report["players"][0]["stats"])
            self.assertEqual(report["players"][0]["stats"]["nexusKills"], 1)

    def test_old_eog_wrong_identity_and_takedown_are_not_nexus_kills(self):
        for change in [lambda e: e.update(gameId=999),
                       lambda e: e["teams"][0]["players"][0].update(puuid="other"),
                       lambda e: e["teams"][0]["players"][0]["stats"].pop("nexusKills")]:
            report, timeline, eog = fixture()
            change(eog)
            enrich_report(report, timeline, eog)
            self.assertNotIn("nexusKills", report["players"][0]["stats"])
            self.assertEqual(report["players"][0]["stats"]["hexDamageLeaderKills"], 2)

    def test_tied_enemy_leaders_combine_without_counting_lower_damage_targets(self):
        report, timeline, _ = fixture()
        report["players"][6]["stats"]["totalDamageDealtToChampions"] = 50000
        report["players"][5]["stats"]["deaths"] = 1
        report["players"][6]["stats"]["deaths"] = 1
        timeline["frames"][0]["events"][1]["victimId"] = 7
        enrich_report(report, timeline)
        self.assertEqual(report["players"][0]["stats"]["hexDamageLeaderKills"], 2)
        self.assertNotIn("nexusKills", report["players"][0]["stats"])

    def test_quick_kills_count_followups_at_one_second_across_frames(self):
        report, timeline, _ = fixture()
        report["players"][0]["stats"]["kills"] = 4
        report["players"][5]["stats"]["deaths"] = 4
        first, second = timeline["frames"][0]["events"]
        first["timestamp"] = 100_800
        second["timestamp"] = 101_450
        third = dict(second, timestamp=102_450)
        fourth = dict(second, timestamp=103_451)
        timeline["frames"] = [{"events": [first]}, {"events": [second, third, fourth]}]
        enrich_report(report, timeline)
        self.assertEqual(report["players"][0]["stats"]["hexQuickKills"], 2)
        self.assertEqual(report["players"][1]["stats"]["hexQuickKills"], 0)

    def test_ten_second_followups_are_personal_and_refresh_after_each_kill(self):
        report, timeline, _ = fixture()
        events = [dict(timeline["frames"][0]["events"][0], timestamp=t, victimId=v, killerId=k)
                  for t, v, k in [(51_000, 6, 1), (59_000, 7, 2), (61_000, 8, 1),
                                  (70_000, 9, 1), (80_001, 10, 1)]]
        timeline["frames"] = [{"events": events[:2]}, {"events": events[2:]}]
        for player in report["players"]:
            player["stats"]["kills"] = sum(e["killerId"] == player["participantId"] for e in events)
            player["stats"]["deaths"] = sum(e["victimId"] == player["participantId"] for e in events)
        enrich_report(report, timeline)
        self.assertEqual(report["players"][0]["stats"]["hexFollowupKills10s"], 2)
        self.assertEqual(report["players"][0]["stats"]["hexQuickKills"], 0)
        self.assertEqual(report["players"][1]["stats"]["hexFollowupKills10s"], 0)

    def test_death_triples_roll_across_frames_without_reusing_deaths(self):
        for times, expected in [([51_000, 70_000], 0), ([51_000, 70_000, 111_000], 1),
                                ([51_000, 70_000, 111_001], 0), ([51_000, 70_000, 111_001, 130_000], 1),
                                *[([50_000 + i * 10_000 for i in range(n)], n // 3) for n in range(3, 7)]]:
            with self.subTest(times=times):
                report, timeline, _ = fixture()
                # Executions count as deaths even when no enemy receives the kill.
                events = [dict(timeline["frames"][0]["events"][0], timestamp=t, killerId=0) for t in times]
                report["players"][0]["stats"]["kills"] = 0
                report["players"][5]["stats"]["deaths"] = len(events)
                timeline["frames"] = [{"events": events[:1]}, {"events": events[1:]}]
                enrich_report(report, timeline)
                self.assertEqual(report["players"][5]["stats"]["hexDeathTriples60s"], expected)
                self.assertEqual(report["players"][0]["stats"]["hexDeathTriples60s"], 0)

    def test_missing_evidence_is_never_invented(self):
        report, _, _ = fixture()
        before = copy.deepcopy(report)
        enrich_report(report, {"frames": None}, {"gameId": 12345, "teams": None})
        self.assertEqual(report, before)


if __name__ == "__main__":
    unittest.main()
