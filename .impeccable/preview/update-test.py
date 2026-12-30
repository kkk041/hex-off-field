from pathlib import Path
p=Path('room-collector/test_collector_gameflow.py');s=p.read_text(encoding='utf-8').replace('                collector.monitor_once(None, config, None, Mock())\n                self.assertEqual', '''                if status == "accountMismatch":
                    with self.assertRaises(collector.AccountChanged):
                        collector.monitor_once(None, config, None, Mock())
                else:
                    collector.monitor_once(None, config, None, Mock())
                self.assertEqual''');p.write_text(s,encoding='utf-8')
