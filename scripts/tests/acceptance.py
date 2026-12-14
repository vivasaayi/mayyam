"""Test the running Mayyam stack without printing tokens or response bodies."""
import json
import subprocess
import sys
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import build_opener, ProxyHandler, Request


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def check(profile):
    if profile not in ('worktree','integration'):
        raise SystemExit('Run acceptance on the local worktree or Mac integration host')
    plan = json.loads(output('bash', 'scripts/env', profile, 'plan'))
    project = plan['project']
    app = project + '-app-1'
    address = output('docker','port',app,'8080/tcp')
    assert address.startswith('127.0.0.1:') and '\n' not in address
    base = 'http://' + address
    opener = build_opener(ProxyHandler({}))

    def request(path, data=None, token=None):
        headers = {'Content-Type':'application/json'}
        if token:
            headers['Authorization'] = 'Bearer '+token
        try:
            req = Request(base+path, json.dumps(data).encode() if data else None, headers)
            with opener.open(req,timeout=10) as response:
                return response.status, response.read()
        except HTTPError as e:
            return e.code, b''

    assert request('/health')[0] == 200
    assert request('/api/databases')[0] in (401,403)
    assert request('/api/auth/register', {'username':'denied'})[0] == 403
    login = '/api/auth/login'
    assert request(login,dict(username='admin',password='admin123'))[0] != 200
    password = (Path(plan['state'])/'admin-password').read_text().strip()
    status, body = request(login,dict(username='admin',password=password))
    assert status == 200
    token = json.loads(body)['token']
    assert request('/api/auth/profile',token=token)[0] == 200
    assert request('/api/databases',token=token)[0] == 200
    print(project,base,'health, access denial, authenticated profile and database list passed')


if __name__ == '__main__':
    check(sys.argv[1])
