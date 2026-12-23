"""Optional, read-only LCU evidence for event-based cards; never infer missing events."""
from collections import Counter, defaultdict, deque


def record_remaining_gold(report, frames):
    latest = max(
        (frame for frame in frames if isinstance(frame, dict)
         and type(frame.get("timestamp")) is int
         and 0 < frame["timestamp"] <= (report["gameDuration"] + 10) * 1000),
        key=lambda frame: frame["timestamp"],
        default=None,
    )
    snapshots = latest.get("participantFrames") if latest else None
    if not isinstance(snapshots, dict):
        return
    for player in report["players"]:
        snapshot = snapshots.get(str(player["participantId"]))
        gold = snapshot.get("currentGold") if isinstance(snapshot, dict) else None
        if type(gold) is int and gold >= 0:
            player["stats"]["remainingGold"] = gold


def enrich_report(report, timeline=None, eog=None):
    players = report["players"]
    by_id = {p["participantId"]: p for p in players}
    # Timeline has no game ID: callers must fetch the exact report.gameId route.
    frames = timeline.get("frames") if isinstance(timeline, dict) else None
    if isinstance(frames, list) and frames:
        record_remaining_gold(report, frames)
        # Reconcile every player's kills AND deaths before awarding kill-based effects.
        kills, deaths, pairs = Counter(), Counter(), Counter()
        last_kill = {}
        quick_kills = Counter()
        followup_kills = Counter()
        recent_deaths = defaultdict(deque)
        death_triples = Counter()
        revenge = Counter()
        unsettled_deaths = Counter()
        valid = True
        previous = -1
        for frame in frames:
            if not isinstance(frame, dict) or not isinstance(frame.get("events"), list):
                valid = False
                break
            for event in frame["events"]:
                if not isinstance(event, dict):
                    valid = False
                    break
                if event.get("type") != "CHAMPION_KILL":
                    continue
                killer, victim, timestamp = event.get("killerId"), event.get("victimId"), event.get("timestamp")
                if (type(killer) is not int or type(victim) is not int or victim not in by_id
                        or killer not in (0, *by_id) or type(timestamp) is not int
                        or timestamp < 0 or timestamp < previous or timestamp > (report["gameDuration"] + 10) * 1000
                        or (killer and by_id[killer]["teamId"] == by_id[victim]["teamId"])):
                    valid = False
                    break
                previous = timestamp
                deaths[victim] += 1
                window = recent_deaths[victim]
                while window and timestamp - window[0] > 60_000:
                    window.popleft()
                window.append(timestamp)
                if len(window) == 3:
                    death_triples[victim] += 1
                    window.clear()  # A death can only contribute to one penalty.
                if killer:
                    kills[killer] += 1
                    if killer in last_kill:
                        elapsed = timestamp - last_kill[killer]
                        if elapsed <= 1000:
                            quick_kills[killer] += 1
                        if elapsed <= 10_000:
                            followup_kills[killer] += 1
                    last_kill[killer] = timestamp
                    pairs[killer, victim] += 1
                    if unsettled_deaths[killer, victim] > 0:
                        revenge[killer] += 1
                        unsettled_deaths[killer, victim] -= 1
                    unsettled_deaths[victim, killer] += 1
        if valid and all(type(p["stats"].get("kills")) is int
                         and type(p["stats"].get("deaths")) is int
                         and kills[p["participantId"]] == p["stats"]["kills"]
                         and deaths[p["participantId"]] == p["stats"]["deaths"] for p in players):
            for p in players:
                enemies = [e for e in players if e["teamId"] != p["teamId"]]
                highest = max(e["stats"]["totalDamageDealtToChampions"] for e in enemies)
                targets = [e["participantId"] for e in enemies if e["stats"]["totalDamageDealtToChampions"] == highest]
                p["stats"]["hexTimelineVerified"] = 1
                p["stats"]["hexQuickKills"] = quick_kills[p["participantId"]]
                p["stats"]["hexFollowupKills10s"] = followup_kills[p["participantId"]]
                p["stats"]["hexDeathTriples60s"] = death_triples[p["participantId"]]
                if p["participantId"] in last_kill:
                    p["stats"]["hexLastKillAtMs"] = last_kill[p["participantId"]]
                p["stats"]["hexDamageLeaderKills"] = sum(pairs[p["participantId"], target] for target in targets)
                p["stats"]["hexKillBreakdownVerified"] = 1
                p["stats"]["hexRevengeCount"] = revenge[p["participantId"]]
                for enemy in enemies:
                    victim = enemy["participantId"]
                    count = pairs[p["participantId"], victim]
                    if count:
                        p["stats"][f"hexKillsAgainst{victim}"] = count

    # The EOG endpoint may still refer to the PREVIOUS match. Verify its game ID
    # and each player's PUUID/team/champion; nexusTakedowns is NOT nexusKills.
    if not isinstance(eog, dict) or str(eog.get("gameId")) != report["gameId"]:
        return report
    teams = eog.get("teams")
    if not isinstance(teams, list):
        return report
    for team in teams:
        sources = team.get("players") if isinstance(team, dict) else None
        if not isinstance(sources, list):
            continue
        for source in sources:
            if not isinstance(source, dict) or not isinstance(source.get("stats"), dict):
                continue
            matches = [p for p in players if p["puuid"] == source.get("puuid")
                       and p["teamId"] == source.get("teamId")
                       and p["championId"] == source.get("championId")]
            value = (source.get("stats") or {}).get("nexusKills")
            if len(matches) == 1 and type(value) is int and value in (0, 1):
                matches[0]["stats"]["nexusKills"] = value
    return report
