import subprocess
import unittest

import plans


class Plans(unittest.TestCase):
    def test_only_safe_paths_and_no_literal_or_expression_output(self):
        doc = [{"Plan":{"Node Type":"Seq Scan","Total Cost":12.3,"Plan Rows":1,
                       "Filter":"confidential",
                       "Plans":[{"Node Type":"Result","Output":["confidential"]}]}}]
        plan = plans.render(doc)
        self.assertNotIn('confidential', plan)
        self.assertIn('12.3', plan)
        self.assertIn('  Result', plan)
        for name in ('abc;', 'a"b', 'hello\n', 'a--', 'x.y', 'pg_temp', '42'):
            with self.assertRaises(ValueError):
                plans.explain_sql(['books', name, 'id', 'order_id'])

    def test_failed_lookups_do_not_expose_errors_or_break_inventory(self):
        def denied(*_):
            raise subprocess.CalledProcessError(1, 'confidential')
        self.assertEqual(plans.collect('container', ['postgres'], denied, []), [])

    def test_advisory_considers_existing_index(self):
        stats = dict(seq_scan=40, seq_tup_read=400000, indexed=True)
        self.assertNotIn('candidate', plans.advise(stats, 'id', 'Seq Scan'))
        stats['indexed'] = False
        self.assertIn('candidate', plans.advise(stats, 'id', 'Seq Scan'))
        self.assertNotIn('candidate', plans.advise(stats, 'id', 'Index Scan'))
