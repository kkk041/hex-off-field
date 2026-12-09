UPDATE hex_catalog SET enabled=0 WHERE current=1 AND family IN (
    'fun_001', 'role_001', 'role_009', 'v2_fun_08',
    'v2_tactic_02', 'v2_tactic_13', 'v2_tactic_11', 'v2_tactic_19'
);
