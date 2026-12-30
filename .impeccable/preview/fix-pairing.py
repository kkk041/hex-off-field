from pathlib import Path
p=Path('room-collector/collector.py');s=p.read_text(encoding='utf-8');s=s.replace('def monitor_once(args, config, credentials, results, history_results=None, party_roster=None):','class AccountChanged(CollectorError):\n    """The local game identity changed; discard the previous pairing and caches."""\n\n\ndef monitor_once(args, config, credentials, results, history_results=None, party_roster=None):')
s=s.replace('        state, message = "accountMismatch", "当前客户端登录了另一个账号，请切回已配对账号。"','''        try:
            web_request(config["server"], "/collector/heartbeat", config["token"], {
                "status": "accountMismatch", "gameflow": None,
            })
        finally:
            raise AccountChanged("检测到游戏账号已切换，正在等待对应的网站账号自动配对。")''')
s=s.replace('                if error.status == 401:\n                    config = None', '''                if error.status == 401 or isinstance(error, AccountChanged):
                    if not isinstance(pairing, DesktopPairing) and load_config() == config:
                        CONFIG.unlink(missing_ok=True)
                    config = None''')
p.write_text(s,encoding='utf-8')
p=Path('frontend/src/useCollectorConnection.js');s=p.read_text(encoding='utf-8').replace('serverStatus, history = false)', 'serverStatus, history = false, userId)').replace("serverStatus === 'offline')", "serverStatus === 'offline' || serverStatus === 'accountMismatch')").replace('setLocalStatus({ roomCode, status:', 'setLocalStatus({ roomCode, userId, status:').replace('[needsConnection, roomCode, history]', '[needsConnection, roomCode, history, userId]').replace("localStatus?.roomCode === roomCode ?", "localStatus?.roomCode === roomCode && localStatus?.userId === userId ?");p.write_text(s,encoding='utf-8')
p=Path('frontend/src/App.jsx');s=p.read_text(encoding='utf-8').replace('state?.collectorStatus, readsHistory)', 'state?.collectorStatus, readsHistory, user?.id)');p.write_text(s,encoding='utf-8')
p=Path('backend/src/collector.rs');s=p.read_text(encoding='utf-8').replace('AND heartbeat_at > ?)"', "AND heartbeat_at > ? AND lcu_status != 'accountMismatch')\"");p.write_text(s,encoding='utf-8')
