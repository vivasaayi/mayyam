import json
import os
import subprocess
import unittest
from unittest.mock import patch

import diagnostics

PG = "vps-postgres-staging-postgres-1"


class DiagnosticsTests(unittest.TestCase):
    def test_reviewed_read_only_pack(self):
        queries = diagnostics.pack()
        ids = [f"PG{i:02}" for i in range(1, 14)] + [f"MY{i:02}" for i in range(1, 13)]
        self.assertCountEqual(ids, queries.keys())
        for title, sql in queries.values():
            self.assertTrue(title and sql.startswith('SELECT '))
            self.assertNotIn(';', sql)
            self.assertNotRegex(sql.lower(), r'\b(sql_text|digest_text|query|query_sample_text|password)\b')

    @patch.dict(os.environ, {"MAYYAM_MYSQL_MONITOR": "0"})
    def test_partial_failure_and_isolation(self):
        def query(container, db, sql):
            self.assertEqual(container, PG)
            self.assertNotIn('tenant-a', sql)
            if db == "tenant-a" or "pg_stat_io" in sql:
                raise subprocess.TimeoutExpired("SECRET", 4)
            if "pg_extension" in sql:
                return [{"installed": False, "preload": False}]
            return [{"bytes": 12, "last": None}]
        results = diagnostics.collect(PG, ["tenant-a", "other"], query)
        self.assertNotIn('SECRET', json.dumps(results))
        by_id = {(x['id'], x['scope']): x for x in results}
        self.assertEqual(by_id['PG07','other']['rows'], [{"bytes": "12", "last": "—"}])
        self.assertEqual(by_id['PG07','tenant-a']['status'], "unavailable")
        self.assertEqual(by_id['PG05','cluster']['status'], "unavailable")
        self.assertEqual(by_id['PG12','cluster']['status'], "unavailable")
        self.assertEqual(by_id['MY05','mysql']['status'], "unconfigured")

    @patch.dict(os.environ, {"MAYYAM_MYSQL_MONITOR": "0"})
    def test_disabled_query_tracking_is_not_empty_activity(self):
        def query(container, db, sql):
            if "pg_extension" in sql:
                return [{"installed": True, "preload": True, "query_ids": "off"}]
            self.assertNotIn("pg_stat_statements(false)", sql)
            return []
        by_id = {r['id']:r for r in diagnostics.collect(PG, ['postgres'], query)}
        self.assertEqual(by_id['PG12']['status'], 'unavailable')

    def test_unknown_site_rejected_before_io(self):
        with self.assertRaises(ValueError):
            diagnostics.collect('vps-postgres-untrusted-postgres-1', [], None)

    @patch.dict(os.environ, {"MAYYAM_MYSQL_MONITOR": "1"})
    @patch('subprocess.run')
    def test_uninstrumented_mysql(self, run):
        run.return_value.stdout = b"enabled\tcapacity\tdigest_enabled\n1\t100\tNO\n"
        results = diagnostics.collect(PG, ['postgres'], lambda *_: [])
        by_id = {x['id']:x for x in results}
        self.assertEqual(by_id['MY01']['rows'][0]['digest_enabled'], 'NO')
        self.assertEqual(by_id['MY05']['status'], 'unavailable')
        args = run.call_args.args[0]
        self.assertIn('vps-mysql-staging-mysql-1', args)
        self.assertIn('--defaults-extra-file=/run/secrets/mayyam-monitor.cnf', args)
        self.assertIn(b'START TRANSACTION READ ONLY',run.call_args.kwargs['input'])

    @patch.dict(os.environ, {"MAYYAM_MYSQL_MONITOR": "0"})
    def test_output_budget(self):
        def query(*_):
            return [{'name':'Z' * 300, 'value': 1} for _ in range(50)]
        snapshots = diagnostics.collect(PG, [f'db{n}' for n in range(24)], query)
        self.assertLess(len(json.dumps(snapshots)), 480 * 1024)
        self.assertTrue(any(x['status'] == 'unavailable' for x in snapshots))
