#!/usr/bin/env python3
"""Create private, local-only credentials for the Mayyam tailnet deployment."""
import os
from pathlib import Path
import secrets
import subprocess

root = Path(__file__).resolve().parent.parent
state = root / '.mayyam-tailnet'
state.mkdir(mode=0o700, exist_ok=True)
credentials = state / 'credentials.txt'
if credentials.exists():
    required = ('config.yml', 'htpasswd', 'admin-bcrypt', 'database-password')
    if any(not (state / name).is_file() for name in required):
        raise SystemExit('Incomplete tailnet state; inspect .mayyam-tailnet before retrying.')
    raise SystemExit(0)
if any(state.iterdir()):
    raise SystemExit('Tailnet state already contains files; inspect it before retrying.')

password = secrets.token_urlsafe(24)
database_password = secrets.token_hex(24)
jwt = secrets.token_hex(32)
key = secrets.token_hex(16)

def password_file(*args):
    return subprocess.run(
        ['/usr/sbin/htpasswd', *args, 'admin'], input=password + '\n',
        text=True, capture_output=True, check=True,
    ).stdout.strip()

def private(name, content):
    path = state / name
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w') as handle:
        handle.write(content)

private('htpasswd', password_file('-ni') + '\n')
# nginx's unprivileged worker must read this file inside its read-only mount;
# the parent state directory remains private on the host.
os.chmod(state / 'htpasswd', 0o644)
private('admin-bcrypt', password_file('-niBC', '12').split(':', 1)[1] + '\n')
private('database-password', database_password + '\n')
private('config.yml', f'''database:
  postgres: []
  mysql: []
  redis: []
  opensearch: []
kafka:
  clusters: []
auth:
  jwt_secret: "{jwt}"
  jwt_expiration: 3600
  enable_local_auth: true
  enable_token_auth: true
  enable_saml: false
  saml_metadata_url: null
  encryption_key: "{key}"
security:
  encryption_key: "{key}"
kubernetes:
  clusters: []
cloud:
  aws: []
  azure: []
ai:
  provider: openai
  api_key: ""
  model: gpt-4
  endpoint: null
mysql_telemetry:
  enabled: false
''')
private('credentials.txt', f'Username: admin\nPassword: {password}\n')
