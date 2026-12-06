"""Read-only health snapshot for the local/public play-test. Never starts services."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sqlite3
import time
from urllib.request import urlopen
from urllib.error import HTTPError, URLError


def check(url):
    start = time.monotonic()
    try:
        with urlopen(url, timeout=15) as response:
            status = response.status
    except HTTPError as error:
        status = error.code
    except (OSError, URLError):
        status = None
    return {'status': status, 'milliseconds': round((time.monotonic() - start) * 1000)}


def snapshot(runtime, database):
    session = runtime / 'session.json'
    config = json.loads(session.read_text(encoding='utf-8')) if session.exists() else {}
    active = config.get('active', False)
    result = {'time': int(time.time()), 'publicActive': active, 'checks': {}, 'issues': []}
    checks, issues = result['checks'], result['issues']
    for name, url, expected in [('api', 'http://127.0.0.1:8787/api/state', 200),
                                ('web', 'http://127.0.0.1:4173/', 200 if active else 503),
                                ('tunnel', 'http://127.0.0.1:20241/ready', 200)]:
        checks[name] = check(url)
        if checks[name]['status'] != expected:
            issues.append(f'{name}: expected HTTP {expected}, received {checks[name]["status"]}')
    origin = config.get('origin', '')
    if active and re.fullmatch(r'https://[a-z0-9-]+\.trycloudflare\.com', origin):
        checks['public'] = check(origin + '/api/state')
        if checks['public']['status'] != 200:
            issues.append(f'public: received {checks["public"]["status"]}')
    try:
        with sqlite3.connect(database.resolve().as_uri() + '?mode=ro', uri=True, timeout=2) as db:
            result['records'] = {name: db.execute('SELECT count(*) FROM ' + table).fetchone()[0]
                                 for name, table in [('roomGames', 'room_match'), ('personalGames', 'official_history')]}
            collector = db.execute("SELECT lcu_status,heartbeat_at,json_extract(gameflow,'$.phase') FROM collectors ORDER BY heartbeat_at DESC LIMIT 1").fetchone()
            if collector:
                result['collector'] = {'status': collector[0], 'heartbeatAgeSeconds': max(0, (int(time.time() * 1000) - collector[1]) // 1000), 'gamePhase': collector[2]}
                if result['collector']['heartbeatAgeSeconds'] > 45:
                    issues.append('Collector heartbeat is older than 45 seconds.')
    except (sqlite3.Error, OSError) as error:
        issues.append('Database read failed: ' + type(error).__name__)
    log = runtime / 'access.jsonl'
    codes = Counter()
    if log.exists():
        with log.open('rb') as source:
            source.seek(max(0, log.stat().st_size - 256000))
            for line in source.read().splitlines():
                try:
                    entry = json.loads(line)
                    if entry.get('ts', 0) >= time.time() - 300:
                        codes[entry.get('status')] += 1
                except (ValueError, TypeError):
                    pass
    result['httpStatusesLastFiveMinutes'] = dict(codes)
    failures = sum(count for code, count in codes.items() if isinstance(code, int) and code >= 500)
    if active and failures:
        issues.append(f'{failures} HTTP 5xx responses in the last five minutes.')
    if codes.get(429, 0) >= 10:
        issues.append('At least ten rate-limit responses in the last five minutes.')
    runtime.mkdir(parents=True, exist_ok=True)
    (runtime / 'health.json').write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding='utf-8')
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runtime', type=Path, default=Path('D:/codex/hex-public'))
    parser.add_argument('--database', type=Path, default=Path(__file__).resolve().parents[1] / 'backend/data/rooms.sqlite')
    args = parser.parse_args()
    print(json.dumps(snapshot(args.runtime, args.database), ensure_ascii=False))
