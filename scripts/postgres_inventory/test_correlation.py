import unittest
from unittest.mock import patch

from correlation import correlate, cpu_percent, read_host
from insights import investigate


class Correlation(unittest.TestCase):
    def test_linux_counters(self):
        # Guest ticks are already included in user/nice. Exclude them.
        proc = {
            'stat': 'cpu 60 0 10 20 10 0 0 0 5 0\nbtime 100\n',
            'meminfo': 'MemTotal: 1000 kB\nMemAvailable: 150 kB\n',
        }
        with patch('correlation.proc', side_effect=proc.__getitem__), \
                patch('os.getloadavg', return_value=(4, 1, 1)), patch('os.cpu_count', return_value=2):
            ticks, host = read_host()
        self.assertEqual(ticks, [100, 70, 20, 10])
        self.assertEqual(host['memory'], 85)
        self.assertEqual(host['load'], 2)
        self.assertEqual(cpu_percent(ticks, [100, 10, 10, 5]), (80, 6.67))
        for bad in (None, [], [99, 10, 10, 5], [100, 75, 10, 5], ticks):
            self.assertEqual(cpu_percent(ticks, bad), (None, None))

    def test_gaps_fail_independently_and_history_is_bounded(self):
        with patch('correlation.proc', side_effect=OSError), patch('os.getloadavg', side_effect=OSError):
            ticks, host = read_host()
        self.assertIsNone(ticks)
        self.assertIsNone(host['memory'])
        self.assertIsNone(host['load'])
        self.assertIsNotNone(host['disk'])
        old = {}
        for i in range(90):
            old = snapshot(i, 10, 90, old)
        self.assertEqual(len(old['diagnostics']['host']), 72)
        for now, site in [(91,'production'), (100,'staging')]:
            current = snapshot(now, 20, 90, old, site)
            self.assertIsNone(current['diagnostics']['host'][-1]['cpu'])
            self.assertEqual(len(current['diagnostics']['host']), 1)

    def test_repeated_rises_and_falls(self):
        sample = {}
        for i, cpu in enumerate([10, 20, 90, 30, 85, 95, 20, 80, 10, 90]):
            sample = snapshot(i, cpu, cpu, sample)
        reports = [r for r in sample['diagnostics']['reports'] if 'Spearman' in r['evidence']]
        self.assertEqual(len(reports), 1)
        self.assertIn('CPU', reports[0]['evidence'])
        self.assertIn('9 matched', reports[0]['evidence'])
        self.assertIn('3456789', reports[0]['title'])
        self.assertEqual(reports[0]['source'], 'PG12')
        self.assertEqual(reports[0]['score'], 0)  # Not a novelty distance

    def test_no_attribution_for_single_spike_or_unrelated_activity(self):
        for latency in ([10]*9 + [80], [20,10,20,10,25,20,30,25,30,10]):
            sample = {}
            for i, cpu in enumerate([10, 20, 90, 30, 85, 95, 20, 80, 10, 90]):
                sample = snapshot(i, latency[i], cpu, sample)
            self.assertFalse(any('Spearman' in r['evidence'] for r in sample['diagnostics']['reports']))

    def test_mysql_digests_with_repeated_io_wait(self):
        previous = {}
        for i, wait in enumerate([0, 2, 15, 6, 18, 17, 3, 6, 40]):
            now = 100000 + 300*i
            before = previous.get('diagnostics', {})
            elapsed = float(before['checks'][0]['rows'][0]['total_s']) if before else 0
            my = dict(schema_name='app', digest='abc', first_seen='today', count_star=str(10*(i+1)),
                      total_s=str(elapsed+wait/100))
            checks = [dict(id='MY05', rows=[my])]
            last = before.get('ticks', [100, 0, 0, 0])
            ticks = [100, last[1]+10, last[2]+90-wait, last[3]+wait]
            sample = dict(captured=now, site='staging', diagnostics=investigate(checks, previous, 'staging', now))
            with patch('correlation.read_host', return_value=(ticks, dict(memory=None, disk=None, load=None))):
                correlate(sample, previous)
            previous = sample
        reports = [r for r in sample['diagnostics']['reports'] if 'Spearman' in r['evidence']]
        self.assertEqual(len(reports), 1)
        self.assertEqual(reports[0]['source'], 'MY05')
        self.assertIn('I/O wait', reports[0]['evidence'])
        self.assertIn('abc', reports[0]['title'])

    def test_lock_waits(self):
        old = snapshot(1, 10, 10, {})
        current = snapshot(2, 10, 95, old, wait=True)
        reports = current['diagnostics']['reports']
        self.assertTrue(any('CPU' in r['evidence'] and 'lock' in r['title'].lower() for r in reports))
        self.assertTrue(any(r['severity']=='critical' for r in reports))


def snapshot(index, latency, cpu, old, site='staging', wait=False):
    now = 100000 + 300*index
    before = old.get('diagnostics') or {}
    ticks = before.get('ticks', [42, 0, 0, 0])
    ticks = [42, ticks[1]+cpu, ticks[2]+100-cpu, 0]
    elapsed = float(before['checks'][0]['rows'][0]['exec_ms']) if before else 0
    pg = dict(dbid='3', userid='1', toplevel='true', fingerprint='3456789',
              stats_since='today', calls=str((index+1)*10), exec_ms=str(elapsed+latency*10))
    checks = [dict(id='PG12', rows=[pg]), dict(id='PG03', rows=[dict(waiter=2, blocker=3)] if wait else [])]
    result = dict(captured=now, site=site, diagnostics=investigate(checks, old, site, now))
    with patch('correlation.read_host', return_value=(ticks, dict(memory=85, disk=42, load=0.2))):
        correlate(result, old)
    return result
