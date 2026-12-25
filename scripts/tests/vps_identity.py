import base64, json, subprocess, sys, time, uuid
from pathlib import Path

def b64(raw):
    return base64.urlsafe_b64encode(raw).decode().rstrip('=')

def assertion(**updates):
    now = int(time.time())
    claims = dict(sub='operator', aud='mayyam-staging', iss='https://issuer.invalid',
                  amr=['mfa','webauthn'], role='admin', auth_time=now, iat=now, exp=now+90)
    claims.update(updates)
    encoded = '.'.join(b64(json.dumps(part).encode()) for part in [{'alg':'RS256'}, claims])
    signature = subprocess.check_output(['openssl','dgst','-sha256','-sign',sys.argv[3]],input=encoded.encode())
    return encoded+'.'+b64(signature)

def request(path, status, identity=None, cookie=None, data=None, origin='https://staging.invalid', host='staging.invalid'):
    # Synthetic tokens stay off the process command line.
    config = ['header = "Content-Type: application/json"', f'header = "Host: {host}"',
              f'header = "Origin: {origin}"']
    if identity:
        config.append(f'header = "X-Mayyam-Identity: {identity}"')
    if cookie:
        config.append(f'header = "Cookie: {cookie}"')
    if data:
        config.append('data = '+json.dumps(json.dumps(data)))
    result = subprocess.check_output(['docker','exec','-i',sys.argv[2],'curl','-sS','--config','-',
        '-D','-','-o','/dev/null','http://127.0.0.1:8080'+path],input='\n'.join(config)+'\n',text=True)
    lines=result.splitlines()
    assert int(lines[0].split()[1]) == status, (path,status,lines[0])
    return [line.split(': ',1)[1] for line in lines if line.lower().startswith('set-cookie: ')]

login = dict(username="admin",password=Path(sys.argv[1]).read_text().strip())
if sys.argv[5:] == ['missing-policy']:
    request('/api/auth/login',403,assertion(),data=login)
    request('/api/auth/profile',403,assertion())
    print('Missing gateway policy denied login with a signed identity and valid owner password.')
    sys.exit(0)
for token in [None, 'invalid', assertion(sub='other'), assertion(iss='https://unexpected.invalid'),
              assertion(aud='mayyam-production'), assertion(amr=['pwd']), assertion(exp=1),
              assertion(amr=['mfa']), assertion(amr=['webauthn']), assertion(role='viewer'),
              assertion(auth_time=int(time.time())-28801), assertion(auth_time=int(time.time())+60)]:
    request('/api/auth/profile',403,token)
identity=assertion()
body, signature = identity.rsplit('.', 1)
modified = ('A' if signature[0] != 'A' else 'B') + signature[1:]
request('/api/auth/profile',403,body + '.' + modified)
request('/api/auth/profile',403,identity,host='other.invalid')
request('/api/auth/profile',403,assertion(iat=int(time.time())+30))
request('/api/auth/profile',403,assertion(exp=int(time.time())+300))
request('/api/auth/login',403,identity,data=login,origin='http://staging.invalid')
request('/api/auth/login',403,identity,data=login)
assert request('/api/auth/profile',200,identity) == []
cookie='__Host-mayyam=stale'
request('/api/auth/profile',403,None,cookie)
request('/api/auth/profile',403,assertion(sub='other'),cookie)
request('/api/auth/profile',200,identity,cookie)
request('/api/linux/inventory',403,None,cookie)
request('/api/linux/inventory',403,assertion(sub='other'))
request('/api/linux/inventory',403,identity,data={'action':'refresh'})
request('/api/linux/inventory',503,identity)
request('/api/postgres/inventory',403,None,cookie)
request('/api/postgres/inventory',403,assertion(sub='other'))
request('/api/postgres/inventory',403,identity,data={'action':'refresh'})
request('/api/postgres/inventory',503,identity)
pillars='/api/aws/inventory/data-services'
request(pillars,403,None,cookie)
request(pillars,403,assertion(sub='other'))
request(pillars,403,identity,data={'action':'refresh'})
request(pillars+'?after=invalid',400,identity)
request('/api/aws/inventory/s3/pillars',403,identity)

request('/api/databases',200,identity,cookie)
request('/api/cloud/resources?page_size=0',400,identity,cookie)
request('/api/cloud/resources?page_size=101',400,identity,cookie)
request('/api/cloud/resources?page_size=10',200,identity,cookie)
request('/api/databases/00000000-0000-0000-0000-000000000001',403,identity,cookie)
request('/api/graphql/playground',403,identity,cookie)
request('/api/databases',403,identity,cookie,data={'name':'denied'})
def sql(statement):
    subprocess.run(['docker','exec','-i',sys.argv[4],'psql','-Xq','-v','ON_ERROR_STOP=1',
                    '-U','mayyam','-d','mayyam'],input=statement,text=True,check=True)

def inventory(path):
    raw = subprocess.check_output(['docker','exec','-i',sys.argv[2],'curl','-fsS','--config','-',
        'http://127.0.0.1:8080'+path], input='\n'.join([
            'header = "Host: staging.invalid"', f'header = "X-Mayyam-Identity: {identity}"',
            f'header = "Cookie: {cookie}"'])+'\n', text=True)
    assert 'private-marker' not in raw
    return json.loads(raw)

other, own, hidden, resource = (str(uuid.uuid4()) for _ in range(4))
try:
    sql(f"""
    BEGIN;
    INSERT INTO users(id,username,email,password_hash,active,created_at,updated_at)
    VALUES ('{other}','{other}','{other}@example.invalid','disabled',false,now(),now());
    INSERT INTO database_connections(id,name,connection_type,host,port,username,password_encrypted,created_by,created_at,updated_at)
    VALUES ('{own}','{own}','postgres','example.invalid',5432,'private-marker','private-marker',
            '00000000-0000-0000-0000-000000000001',now(),now()),
           ('{hidden}','{hidden}','postgres','example.invalid',5432,NULL,NULL,'{other}',now(),now());
    INSERT INTO aws_resources(id,sync_id,account_id,region,resource_type,resource_id,arn,tags,resource_data,created_at,updated_at,last_refreshed)
    VALUES ('{resource}','{resource}','test','local','RdsInstance','{resource}','private-marker',
            '{{"tag":"private-marker"}}','{{"engine":"mysql","password":"private-marker","multi_az":false,"backup_retention_period":2}}',now(),now(),now());
    UPDATE aws_resources SET resource_data = resource_data || jsonb_build_object('metric_samples',
      jsonb_build_object('CPUUtilization', (SELECT jsonb_agg(jsonb_build_array(
        floor(extract(epoch from now())/300)::bigint*300 - i*300,
        CASE WHEN i<=3 THEN 94 ELSE 20 END) ORDER BY i DESC) FROM generate_series(1,24) AS i)))
      WHERE id='{resource}';
    INSERT INTO cloud_resources(id,sync_id,provider,account_id,region,resource_type,resource_id,tags,resource_data,created_at,updated_at,last_refreshed)
    VALUES ('{resource}','{resource}','fixture','test','local','fixture','{resource}',
            '{{"key":"private-marker"}}','{{"key":"private-marker"}}',now(),now(),now());
    COMMIT;
    """)
    ids = {row['id'] for row in inventory('/api/databases')}
    assert own in ids and hidden not in ids
    rows = inventory('/api/cloud/resources?sync_id='+resource)['resources']
    assert len(rows)==1 and rows[0]['id']==resource
    report = inventory(pillars)
    assert len(report['services']) == 9 and all(len(s['checks']) == 6 for s in report['services'])
    mysql = next(row for row in report['resources'] if row['id']==resource)
    assert mysql['service']=='mysql'
    assert any(r['code']=='MYSQL_RECOVERY' and r['status']=='review' for r in mysql['results'])
    assert len(mysql['diagnostics']) == 6 and mysql['diagnostics'][3]['status'] == 'review'
    assert any('CPUUtilization' in item['title'] and item['confidence'] == 'Short baseline'
               for item in mysql['investigation']['findings'])
    logs = subprocess.check_output(['docker','logs',sys.argv[2]],stderr=subprocess.STDOUT)
    for value in (identity, cookie, login['password'], 'private-marker'):
        assert value.encode() not in logs, 'Sensitive data detected in application logs'
finally:
    sql(f"""
    DELETE FROM database_connections WHERE id IN ('{own}','{hidden}');
    DELETE FROM aws_resources WHERE id='{resource}';
    DELETE FROM cloud_resources WHERE id='{resource}';
    DELETE FROM users WHERE id='{other}';
    """)

request('/api/auth/profile',403,None,cookie)
print('VPS passkey SSO, origin, owner identity and inventory restrictions passed.')
