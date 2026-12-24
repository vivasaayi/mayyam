import json, os, subprocess, tempfile, unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

class Environments(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.state = Path(tmp.name)
        self.env = dict(os.environ, WORK_ENV_STATE_ROOT=tmp.name)

    def launch(self, *args, ok=True):
        p = subprocess.run(['bash','scripts/env',*args], cwd=ROOT, env=self.env,
                           capture_output=True, text=True)
        self.assertEqual(p.returncode == 0, ok, p.stderr[:300])
        return json.loads(p.stdout) if ok else None

    def test_adapters(self):
        for name, port in [('worktree',0),('integration',20180),('staging',20180),('production',30180)]:
            plan = self.launch(name,'plan')
            self.assertFalse(Path(plan['state']).exists())
            env = dict(self.env, APP_IMAGE='test:local', BIND_ADDRESS='127.0.0.1',
                       PUBLISHED_PORT=str(port), APP_PORT='8080', PRODUCT_SOURCE=str(ROOT),
                       MAYYAM_STATE=plan['state'])
            conf = json.loads(subprocess.check_output(['docker','compose','-p',plan['project'],
                '--project-directory',str(ROOT),'-f',plan['compose'],'config','--format','json'],env=env))
            services = conf['services']
            app = services['app']
            self.assertEqual('build' in app, name=='worktree')
            self.assertEqual(app['ports'][0]['host_ip'],'127.0.0.1')
            self.assertEqual(int(app['ports'][0]['published']),port)
            self.assertEqual(app['environment']['MAYYAM_DEPLOYMENT'], name)
            self.assertTrue(app['read_only'])
            self.assertIn('ALL',app['cap_drop'])
            self.assertNotIn(app['user'],['0','root'])
            self.assertFalse(any(s.get('ports') for k,s in services.items() if k!='app'))
            self.assertNotIn('docker.sock',str(conf))
            mounts = {m['target']: m for m in app['volumes']}
            self.assertTrue(mounts['/run/private']['read_only'])
            self.assertEqual('/run/identity' in mounts, name in ('production','staging'))
            if name in ('production','staging'):
                self.assertTrue(mounts['/run/postgres-inventory']['read_only'])
                self.assertEqual(mounts['/run/postgres-inventory']['source'], '/var/lib/mayyam-pg-'+name+'/view')
                self.assertTrue(mounts['/run/linux-inventory']['read_only'])
                self.assertEqual(mounts['/run/linux-inventory']['source'], '/var/lib/mayyam-linux/'+name)
                self.assertTrue(mounts['/run/identity']['read_only'])
                self.assertEqual(mounts['/run/identity']['source'], plan['state']+'/identity')
                self.assertNotIn('db',services)
                self.assertEqual(conf['networks']['database']['name'],f'vps-postgres-{name}-private')

    def test_stable_refusals(self):
        for name in ('integration','staging','production'):
            for action in ('up','deploy','destroy'):
                self.launch(name,action,ok=False)
            self.launch(name,'deploy','--image','mayyam:latest',ok=False)
        self.assertEqual(list(self.state.iterdir()),[])

if __name__ == '__main__':
    unittest.main()
