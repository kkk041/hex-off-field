"""Create a consistent SQLite backup; safe to run while the API is running."""
import argparse
from datetime import datetime, timezone
import os
from pathlib import Path
import sqlite3

parser = argparse.ArgumentParser()
parser.add_argument('--database', default='data/rooms.sqlite')
parser.add_argument('--output', default='backups')
args = parser.parse_args()
source = Path(args.database).resolve(strict=True)
folder = Path(args.output).resolve()
folder.mkdir(parents=True, exist_ok=True)
stamp = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
target = folder / f'rooms-{stamp}.sqlite'
with sqlite3.connect(source.as_uri() + '?mode=ro', uri=True) as src:
    with sqlite3.connect(target) as dst:
        src.backup(dst)
        if dst.execute('PRAGMA integrity_check').fetchone()[0] != 'ok':
            raise RuntimeError('Backup integrity check failed')
os.chmod(target, 0o600)
print(target)
