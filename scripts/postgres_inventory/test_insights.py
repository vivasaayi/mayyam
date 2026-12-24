import unittest
from insights import investigate


def sample(i, ms, previous, epoch='a', site='staging', checks=None):
    pg = dict(dbid='1', userid='2', toplevel='true', fingerprint='-1234567890123456789',
              stats_since=epoch, calls=str(i*20), exec_ms=str(ms))
    my = dict(schema_name='shop', digest='abc', first_seen=epoch, count_star=str(i*20), total_s=str(ms/1000))
    rows = [dict(id='PG12', rows=[pg]), dict(id='MY05', rows=[my])] + (checks or [])
    return dict(site=site, captured=i*300, diagnostics=investigate(rows, previous, site, i*300))


class Intelligence(unittest.TestCase):
    def test_regression_and_reset(self):
        old = {}
        for i in range(1, 10):
            old = sample(i, i*200, old)
        result = sample(10, 5800, old)
        for item in result['diagnostics']['fingerprints']:
            self.assertTrue(item['regression'])
            self.assertEqual(item['baseline'], 10)
            self.assertEqual(item['points'][-1], [3000,20,200,4000])
        self.assertEqual(len(result['diagnostics']['reports']), 2)
        for reset in (sample(11,6000,result,'b'), sample(11,1,result),
                      sample(11,6000,result,site='production'), sample(25,6000,result)):
            self.assertFalse(reset['diagnostics']['fingerprints'][0]['points'])

    def test_blocker_and_retry(self):
        locks = [dict(id='PG03', rows=[dict(waiter='42', blocker='51')])]
        old = sample(1,0,{},checks=locks)
        doc = sample(2,200,old,checks=locks)['diagnostics']
        self.assertEqual(len(doc['reports']), 1)
        self.assertIn('51',doc['reports'][0]['evidence'])

    def test_volume_shift_without_latency_regression(self):
        old = {}
        for i in range(1, 9):
            old = sample(i, i*200, old)
        check = dict(id='MY05',rows=[dict(schema_name='shop',digest='abc',first_seen='a',
                                           count_star='2160',total_s='21.6')])
        doc = investigate([check],old,'staging',2700)
        self.assertFalse(doc['fingerprints'][0]['regression'])
        self.assertGreater(doc['reports'][0]['score'], 4)
        self.assertIn('Unusual workload', doc['reports'][0]['title'])
