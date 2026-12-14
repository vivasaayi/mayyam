"""Mayyam-specific bootstrap and promotion checks for the shared launcher."""
import argparse
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import sys

root = Path.cwd()
org = Path(os.getenv('ORG_DEV_ROOT', Path.home()/'work/.org'))
launcher = [sys.executable, str(org/'bin/product-env.py'), '--repo', str(root)]


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def provision(state):
    app = state/'app'
    if state.exists() and state.stat().st_mode & 0o077:
        sys.exit('Private state must have mode 0700.')
    if app.exists():
        for name in ('db-password', 'admin-hash', 'config.yml', 'encryption-key', '../root-password', '../init-db.sh'):
            if not (app/name).is_file():
                sys.exit('Incomplete private configuration. Restore the environment state.')
        return
    if (state/'root-password').exists():
        sys.exit('Restore the existing private state before restarting.')
    state.mkdir(mode=0o700, parents=True, exist_ok=True)
    state.chmod(0o700)
    admin = secrets.token_urlsafe(30)
    hashed = subprocess.run(['htpasswd','-niBC','12','admin'], input=admin+'\n',
                            text=True, capture_output=True, check=True).stdout.split(':',1)[1].strip()
    app.mkdir(mode=0o700)
    app.chmod(0o755)
    # Only the specific child files are readable by container UIDs.
    # Their enclosing host directory is accessible only to the operator.
    def write(path, value, mode=0o444):
        with path.open('x') as f:
            f.write(value+'\n')
        path.chmod(mode)
    write(state/'admin-password', admin, 0o600)
    write(state/'root-password', secrets.token_hex(24))
    write(app/'admin-hash', hashed)
    write(app/'db-password', secrets.token_hex(24))
    key = secrets.token_hex(16)
    write(app/'encryption-key', key)
    write(app/'config.yml', json.dumps({
        'database': dict(postgres=[], mysql=[], redis=[], opensearch=[]),
        'kafka': {'clusters': []}, 'kubernetes': {'clusters': []},
        'cloud': dict(aws=[], azure=[]),
        'auth': dict(jwt_secret=secrets.token_hex(32), jwt_expiration=1800,
                     enable_local_auth=True, enable_token_auth=True, enable_saml=False,
                     encryption_key=key),
        'security': dict(encryption_key=key),
        'ai': dict(provider='openai', api_key='', model='gpt-4'),
        'mysql_telemetry': {'enabled': False}
    }))
    shutil.copyfile('deploy/init-db.sh', state/'init-db.sh')
    (state/'init-db.sh').chmod(0o555)


def main():
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument('profile', choices=['worktree','integration','staging','production'])
    parser.add_argument('action')
    parser.add_argument('--image')
    parser.add_argument('--dry-run', action='store_true')
    args = parser.parse_args()
    profile, action = args.profile, args.action
    plan = json.loads(output(*launcher,profile,'plan'))
    state = Path(plan['state'])
    if state == root or root in state.parents:
        sys.exit('Keep environment state outside the source tree.')
    os.environ['MAYYAM_STATE'] = str(state)
    if action == 'plan':
        print(json.dumps(plan, indent=2))
        return
    if profile != 'worktree' and action in ('destroy','up','seed','migrate'):
        sys.exit('Use explicit stable deploy with a tested image. Stable destruction is disabled.')
    if profile in ('staging','production') and action not in ('config','build'):
        sys.exit('VPS mutations require the infra Ansible deployment and acceptance record.')
    if profile == 'integration' and action == 'deploy':
        if not re.fullmatch(r'[a-z0-9][a-z0-9./:_-]*@sha256:[0-9a-f]{64}', args.image or ''):
            sys.exit('Stable deployment requires a registry digest.')
        if not args.dry_run:
            revision = output('git','rev-parse','HEAD')
            if output('git','status','--porcelain') or revision != output('git','rev-parse','origin/main'):
                sys.exit('Review and merge the candidate before deployment.')
            label = output('docker','image','inspect','--format',
                           '{{index .Config.Labels "org.opencontainers.image.revision"}}',args.image)
            if label != revision:
                sys.exit('Preload the reviewed image for the selected main revision.')
            subprocess.run(['bash','scripts/test','security'],check=True)
    if args.image and action not in ('build','deploy'):
        sys.exit('Image overrides are valid only for build and deploy.')
    if profile in ('staging','production') and action != 'build':
        # External infra networks are intentionally prohibited by the generic launcher.
        env = dict(os.environ, APP_IMAGE=plan['image'], PUBLISHED_PORT=str(
            json.loads(Path('deploy/product.json').read_text())[profile+'_port']))
        subprocess.run(['docker','compose','--project-directory',str(root),'-p',plan['project'],
                        '-f',plan['compose'],'config','-q'],env=env,check=True)
        print(json.dumps(plan,indent=2))
        return
    if not args.dry_run and action in ('build','up','deploy'):
        if action=='build' or profile=='worktree':
            revision = output('git','rev-parse','HEAD')
            if profile != 'worktree':
                if output('git','status','--porcelain') or revision != output('git','rev-parse','origin/main') or revision != output('git','rev-parse','main'):
                    sys.exit('Stable build requires clean, synchronized main.')
                os.environ['MAYYAM_REVISION'] = revision
            subprocess.run(['bash','scripts/prepare-image'],check=True)
        if profile=='worktree' or action=='deploy':
            provision(state)
    if action == 'deploy' and not args.dry_run:
        subprocess.run(launcher + sys.argv[1:], check=True)
        subprocess.run(['bash','scripts/test','acceptance',profile], check=True)
        return
    os.execv(sys.executable, launcher + sys.argv[1:])


if __name__ == '__main__':
    os.umask(0o077)
    main()
