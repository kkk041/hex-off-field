import unittest
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

import collector


class PublicOriginTests(unittest.TestCase):
    def test_public_browser_origin_keeps_uploads_on_the_private_loopback_endpoint(self):
        local = 'http://127.0.0.1:8787'
        public = 'https://trial.trycloudflare.com'
        args = SimpleNamespace(server=local, site_origin=public)
        config = {'server': local, 'token': 'test-token', 'puuid': 'test-puuid'}
        with patch('collector.create_pair_server', return_value=MagicMock()) as create, \
                patch('collector.Thread'), patch('collector.run_monitor') as monitor:
            collector.watch(args, config)
        create.assert_called_once_with(public)
        self.assertEqual(monitor.call_args.args[2], local)
        self.assertIs(monitor.call_args.args[3], config)

    def test_remote_pairing_origin_requires_https(self):
        args = SimpleNamespace(server='http://127.0.0.1:8787', site_origin='http://trial.example.com')
        with self.assertRaises(collector.CollectorError), patch('collector.create_pair_server') as create:
            collector.watch(args, None)
        create.assert_not_called()
