import importlib.util
from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('transfer', Path(__file__).with_name('transfer.py'))
transfer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(transfer)


class TransferTests(unittest.TestCase):
    def test_encryption_round_trip_resets_devices_and_refuses_overwrite(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, archive, key, target = [root / n for n in ['source.sqlite', 'snapshot.hexbackup', 'key.txt', 'target.sqlite']]
            with closing(sqlite3.connect(source)) as db:
                db.executescript("CREATE TABLE users(id INTEGER,nickname TEXT); INSERT INTO users VALUES(1,'保留用户'); CREATE TABLE sessions(secret TEXT); INSERT INTO sessions VALUES('device-secret'); CREATE TABLE collectors(secret TEXT); INSERT INTO collectors VALUES('collector-secret'); CREATE TABLE collector_pairings(secret TEXT);")
            transfer.export(source, archive, key)
            self.assertNotIn('保留用户'.encode(), archive.read_bytes())
            self.assertNotIn(b'device-secret', archive.read_bytes())
            result = transfer.restore(archive, key, target)
            self.assertEqual(result['counts']['users'], 1)
            with closing(sqlite3.connect(target)) as db:
                self.assertEqual(db.execute('SELECT nickname FROM users').fetchone()[0], '保留用户')
                self.assertEqual(db.execute('SELECT count(*) FROM sessions').fetchone()[0], 0)
                self.assertEqual(db.execute('SELECT count(*) FROM collectors').fetchone()[0], 0)
            with self.assertRaises(FileExistsError):
                transfer.restore(archive, key, target)

    def test_tampered_archive_is_rejected_without_creating_database(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, archive, key, target = [root / n for n in ['source.sqlite', 'snapshot.hexbackup', 'key.txt', 'target.sqlite']]
            with closing(sqlite3.connect(source)) as db:
                db.execute('CREATE TABLE users(id INTEGER)')
            transfer.export(source, archive, key)
            blob = bytearray(archive.read_bytes()); blob[-1] ^= 1; archive.write_bytes(blob)
            with self.assertRaises(Exception):
                transfer.restore(archive, key, target)
            self.assertFalse(target.exists())


if __name__ == '__main__':
    unittest.main()
