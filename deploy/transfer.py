"""Encrypted, consistent SQLite handoff. Requires: pip install cryptography.

Keep the key file outside the Git repository. Restore never replaces a database.
"""
import argparse
import base64
from contextlib import closing
from datetime import datetime, timezone
import hashlib
import io
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import zipfile

from cryptography.hazmat.primitives.ciphers.aead import AESGCM

MAGIC = b'HEX-TRANSFER-1\n'
TABLES = ['users', 'rooms', 'hex_hands', 'room_match', 'official_history', 'hex_pick_events']


def inspect(database):
    with closing(sqlite3.connect(database.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        if db.execute('PRAGMA integrity_check').fetchone()[0] != 'ok':
            raise ValueError('Database integrity check failed')
        tables = {r[0] for r in db.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        return {table: db.execute('SELECT count(*) FROM ' + table).fetchone()[0] for table in TABLES if table in tables}


def verify_migrations(database):
    migrations = Path(__file__).resolve().parents[1] / 'backend/migrations'
    with closing(sqlite3.connect(database.resolve().as_uri() + '?mode=ro', uri=True)) as db:
        if not db.execute("SELECT 1 FROM sqlite_master WHERE name='_sqlx_migrations'").fetchone():
            return
        for version, expected in db.execute('SELECT version,checksum FROM _sqlx_migrations WHERE success=1'):
            paths = list(migrations.glob(str(version) + '_*.sql'))
            if len(paths) != 1 or hashlib.sha384(paths[0].read_bytes()).digest() != expected:
                raise ValueError(f'Migration {version} does not match this checkout. Use the matching Git revision and preserve migration line endings.')


def export(database, output, key_file):
    database = database.resolve(strict=True)
    output, key_file = output.resolve(), key_file.resolve()
    repo = Path(__file__).resolve().parents[1]
    if key_file.is_relative_to(repo):
        raise ValueError('The key must be stored outside the Git repository')
    if output.exists() or key_file.exists():
        raise FileExistsError('Output or key already exists; choose new paths')
    output.parent.mkdir(parents=True, exist_ok=True)
    key_file.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        snapshot = Path(folder) / 'rooms.sqlite'
        with closing(sqlite3.connect(database.as_uri() + '?mode=ro', uri=True)) as src:
            with closing(sqlite3.connect(snapshot)) as dst:
                src.backup(dst)
        counts = inspect(snapshot)
        content = snapshot.read_bytes()
        manifest = {'format': 1, 'createdAt': datetime.now(timezone.utc).isoformat(),
                    'counts': counts, 'databaseSha256': hashlib.sha256(content).hexdigest()}
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as bundle:
            bundle.writestr('rooms.sqlite', content)
            bundle.writestr('manifest.json', json.dumps(manifest, ensure_ascii=False, indent=2))
        key, nonce = AESGCM.generate_key(bit_length=256), os.urandom(12)
        encrypted = MAGIC + nonce + AESGCM(key).encrypt(nonce, archive.getvalue(), MAGIC)
        # Save the independent key before publishing its encrypted archive.
        with key_file.open('x', encoding='ascii') as dest:
            dest.write(base64.urlsafe_b64encode(key).decode('ascii') + '\n')
        os.chmod(key_file, 0o600)
        with output.open('xb') as dest:
            dest.write(encrypted)
        output.with_suffix(output.suffix + '.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding='utf-8')
        return manifest


def restore(archive, key_file, database):
    database = database.resolve()
    if database.exists():
        raise FileExistsError('Destination already exists; restore to a new path')
    blob = archive.read_bytes()
    if not blob.startswith(MAGIC):
        raise ValueError('Not a supported transfer archive')
    key = base64.urlsafe_b64decode(key_file.read_text(encoding='ascii').strip())
    nonce, ciphertext = blob[len(MAGIC):len(MAGIC) + 12], blob[len(MAGIC) + 12:]
    plaintext = AESGCM(key).decrypt(nonce, ciphertext, MAGIC)
    with zipfile.ZipFile(io.BytesIO(plaintext)) as bundle:
        content = bundle.read('rooms.sqlite')
        manifest = json.loads(bundle.read('manifest.json'))
    if hashlib.sha256(content).hexdigest() != manifest['databaseSha256']:
        raise ValueError('Archive database checksum mismatch')
    database.parent.mkdir(parents=True, exist_ok=True)
    # Validate and remove old device authorizations in a private temporary file.
    with tempfile.TemporaryDirectory(dir=database.parent) as folder:
        temporary = Path(folder) / 'restored.sqlite'
        temporary.write_bytes(content)
        if inspect(temporary) != manifest['counts']:
            raise ValueError('Restored record counts do not match')
        verify_migrations(temporary)
        with closing(sqlite3.connect(temporary)) as db:
            for table in ['sessions', 'collector_pairings', 'collectors']:
                db.execute('DELETE FROM ' + table)
            db.commit()
        inspect(temporary)
        # Exclusive destination creation also protects against concurrent restore.
        with database.open('xb') as dest:
            dest.write(temporary.read_bytes())
    return {'restored': True, 'counts': inspect(database), 'deviceAuthorizationsReset': True}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['export', 'restore'])
    parser.add_argument('--database', type=Path, required=True)
    parser.add_argument('--archive', type=Path, required=True)
    parser.add_argument('--key-file', type=Path, required=True)
    args = parser.parse_args()
    result = export(args.database, args.archive, args.key_file) if args.action == 'export' else restore(args.archive, args.key_file, args.database)
    print(json.dumps(result, ensure_ascii=False))
