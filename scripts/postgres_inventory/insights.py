"""Bounded, offline investigation agent. Inputs are approved metadata checks only."""
import json
import math
from statistics import median


def counters(checks):
    for check in checks:
        if check['id'] not in ('PG12', 'MY05'):
            continue
        for row in check['rows']:
            if check['id'] == 'PG12':
                engine, digest = 'PostgreSQL', row['fingerprint']
                scope = f"DB {row['dbid']} · role {row['userid']} · top {row['toplevel']}"
                epoch, calls, total = row['stats_since'], int(row['calls']), float(row['exec_ms'])
            else:
                engine, digest = 'MySQL', row['digest']
                scope = row['schema_name']
                epoch, calls = row['first_seen'], int(row['count_star'])
                total = float(row['total_s']) * 1000
            key = json.dumps([engine, scope, digest, epoch], ensure_ascii=False)
            yield key, (engine, scope, digest, calls, total)


def tracks(checks, old, then, now):
    prior = dict(counters(old.get('checks', [])))
    history = {x['key']: x['points'] for x in old.get('fingerprints', [])}
    for key, (engine, scope, digest, calls, total) in counters(checks):
        points = []
        if key in prior and 0 < now-then <= 900:
            _, _, _, count, duration = prior[key]
            if calls >= count and total >= duration:
                points = [p for p in history.get(key, []) if p[0] > now-86400][-71:]
                if calls > count:
                    delta = total-duration
                    points.append([now, calls-count, round(delta/(calls-count), 4), round(delta, 3)])
        training = [p[2] for p in points if p[0] < now and p[1] >= 5]
        baseline = median(training) if len(training) >= 3 else None
        regression = bool(baseline is not None and points[-1][0] == now and
                          points[-1][1] >= 5 and points[-1][2] >= max(2*baseline, baseline+10))
        yield dict(key=key, scope=scope, engine=engine, fingerprint=digest, points=points,
                   baseline=baseline, regression=regression)


def novelty(points):
    """3-nearest-neighbor outlier score in log latency and log call volume.
    Normalize by typical neighbor distance in prior intervals. Not a probability.
    """
    samples = [(math.log1p(p[2]), math.log1p(p[1])) for p in points if p[1] >= 5]
    train = samples[:-1]
    if len(train) < 6:
        return 0
    radius = median(sorted(math.dist(x, y) for y in train)[3] for x in train)
    distance = sorted(math.dist(samples[-1], y) for y in train)[2]
    return round(distance / max(0.15, radius), 2)


def investigate(checks, previous, site, now):
    same = previous.get('site') == site
    old = previous.get('diagnostics') or {} if same else {}
    fingerprints = list(tracks(checks, old, previous.get('captured', 0), now))
    reports = {(r['source'], r['title']): r for r in old.get('reports', [])
               if now-604800 < r['captured'] <= now}

    def post(source, title, evidence, action, score=0, severity='warning'):
        reports[source, title] = dict(captured=now, severity=severity, title=title,
                                      evidence=evidence, next=action, source=source, score=score)

    for check in checks:
        code, rows = check['id'], check['rows']
        if not rows:
            continue
        if code in ('PG03', 'MY03'):
            edges = ', '.join(f"{r['waiter']} → {r['blocker']}" for r in rows[:8])
            post(code, 'Lock contention', f'{len(rows)} sampled waits. Waiter → blocker: {edges}',
                 'Follow the chain to the final blocker. Confirm its current transaction before intervening.',
                 severity='critical')
        if code == 'PG02':
            for row in rows:
                if row['state'].startswith('idle in transaction') and float(row['age_s']) >= 300:
                    post(code, 'Old idle transaction', f"PID {row['pid']} open for {row['age_s']} seconds",
                         'Correlate the session with lock waits and review transaction cleanup in the client.')
                    break
        if code == 'PG01' and int(rows[0]['clients']) >= 0.85 * int(rows[0]['capacity']):
            post(code, 'Low connection headroom', f"{rows[0]['clients']} of {rows[0]['capacity']} slots used",
                 'Compare idle transactions with client pool limits before increasing capacity.')
        if code == 'MY12':
            post(code, 'Incomplete query attribution', f"{rows[0]['count_star']} statements in overflow bucket",
                 'Review digest capacity and collection coverage before ranking queries.')
    for item in fingerprints:
        points = item['points']
        if not points or points[-1][0] != now or points[-1][1] < 5:
            continue
        score = novelty(points)
        if not item['regression'] and score < 4:
            continue
        _, count, mean, total = points[-1]
        pg = item['engine'] == 'PostgreSQL'
        source = 'PG12' if pg else 'MY05'
        kind = 'Latency regression' if item['regression'] else 'Unusual workload'
        title = f"{kind} · {item['scope']} · {item['fingerprint']}"
        detail = f"{count} calls, {mean} ms/call vs historical median {item['baseline']} ms, {total} ms total."
        if score:
            detail += f" Nearest-neighbor distance {score}× typical (latency and volume)."
        action = 'Compare spill counters in PG13 and waits in PG03.' if pg else 'Compare rows examined in MY06 and disk tables in MY07.'
        post(source, title, detail, action, score)
    ordered = sorted(reports.values(), key=lambda r: (r['captured'], r['severity']=='critical', r['score']), reverse=True)
    return dict(checks=checks, fingerprints=fingerprints, reports=ordered[:40])
