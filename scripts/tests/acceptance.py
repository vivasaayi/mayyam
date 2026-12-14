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

    def request(path, data=None, cookie=None, origin=base):
        headers = {'Content-Type':'application/json','Origin':origin}
        if cookie:
            headers['Cookie'] = cookie
        try:
            req = Request(base+path, json.dumps(data).encode() if data is not None else None, headers)
            with opener.open(req,timeout=10) as response:
                return response.status, response.read(), response.headers.get('Set-Cookie','')
        except HTTPError as e:
            return e.code, b'', ''

    assert request('/health')[0] == 200
    assert request('/api/databases')[0] in (401,403)
    assert request('/api/auth/register', {'username':'denied'})[0] == 403
    login = '/api/auth/login'
    assert request(login,dict(username='admin',password='admin123'))[0] == 401
    password = (Path(plan['state'])/'admin-password').read_text().strip()
    creds = dict(username='admin',password=password)
    status, body, header = request(login,creds)
    assert status == 200 and 'token' not in json.loads(body)
    assert 'HttpOnly' in header and 'SameSite=Strict' in header
    cookie = header.split(';')[0]
    assert request('/api/auth/profile',cookie=cookie)[0] == 200
    assert request('/api/databases',cookie=cookie)[0] == 200
    assert request('/api/auth/logout',{},cookie,'https://untrusted.invalid')[0] == 403
    assert request('/api/auth/logout',{},cookie)[0] == 204
    assert request('/api/auth/profile',cookie=cookie)[0] == 401
    if profile == 'worktree':
        def sql(statement):
            return output('docker','exec',project+'-db-1','psql','-U','mayyam','-d','mayyam','-v','ON_ERROR_STOP=1','-Atc',statement)
        assert sql("SELECT count(*) FROM _mayyam_migrations WHERE filename='013_insert_test_resources.sql'") == '0'
        def new_session():
            status, _, header = request(login,creds)
            assert status == 200 and header.startswith('mayyam_local=')
            session = header.split(';')[0]
            assert request('/api/databases',cookie=session)[0] == 200
            return session
        cookie = new_session()
        roles = sql("SELECT roles FROM users WHERE username='admin'")
        assert roles == 'admin,user'
        try:
            sql("UPDATE users SET roles='user' WHERE username='admin'")
            assert request('/api/databases',cookie=cookie)[0] == 401
            assert request(login,creds)[0] == 401
        finally:
            sql("UPDATE users SET roles='admin,user' WHERE username='admin'")
        assert request('/api/databases',cookie=cookie)[0] == 401
        cookie = new_session()
        try:
            sql("UPDATE users SET active=false WHERE username='admin'")
            assert request('/api/databases',cookie=cookie)[0] == 401
            assert request(login,creds)[0] == 401
        finally:
            sql("UPDATE users SET active=true WHERE username='admin'")
        assert request('/api/databases',cookie=cookie)[0] == 401
    print(project,base,'health, access control, cookie policy, CSRF and revocation passed')


if __name__ == '__main__':
    check(sys.argv[1])
