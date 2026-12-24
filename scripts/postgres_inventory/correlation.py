"""Host context for local investigations, aligned to query interval end times."""
import os
import shutil
from math import sqrt
from statistics import median

# Root usage is a capacity signal only, never a disk latency measurement.
METRICS = {
    'cpu': (80, 'CPU busy', '%', 'Compare CPU-heavy processes with query concurrency.'),
    'iowait': (10, 'CPU I/O wait', '%', 'Check device latency, spills and backup activity.'),
    'memory': (90, 'memory used', '%', 'Inspect reclaim, swap activity and process memory.'),
    'disk': (90, 'root usage', '%', 'Confirm the database volume and inspect free space.'),
    'load': (1.5, 'one-minute load per CPU', '', 'Check runnable and uninterruptible tasks.'),
}


def proc(name):
    with open('/proc/' + name, encoding='ascii') as file:
        return file.read(262144)


def read_host():
    ticks = None
    memory = disk = load = None
    try:
        lines = proc('stat').splitlines()
        user, nice, system, idle, wait, irq, softirq, steal = map(int, lines[0].split()[1:9])
        boot = next(int(line.split()[1]) for line in lines if line.startswith('btime '))
        ticks = [boot, user + nice + system + irq + softirq + steal, idle, wait]
    except (OSError, ValueError, IndexError, StopIteration):
        pass
    try:
        info = {line.split()[0]: int(line.split()[1]) for line in proc('meminfo').splitlines()
                if line.startswith(('MemTotal:', 'MemAvailable:'))}
        if 0 <= info['MemAvailable:'] <= info['MemTotal:']:
            memory = round(100 * (1 - info['MemAvailable:']/info['MemTotal:']), 2)
    except (OSError, ValueError, IndexError, KeyError, ZeroDivisionError):
        pass
    try:
        usage = shutil.disk_usage('/')
        disk = round(100 * usage.used / usage.total, 2)
    except (OSError, ZeroDivisionError):
        pass
    try:
        cores = os.cpu_count()
        if cores:
            load = round(os.getloadavg()[0] / cores, 2)
    except OSError:
        pass
    return ticks, dict(memory=memory, disk=disk, load=load)


def cpu_percent(current, previous):
    if current and previous and len(previous) == 4 and current[0] == previous[0]:
        changes = [a-b for a, b in zip(current[1:], previous[1:])]
        total = sum(changes)
        if min(changes) >= 0 and total:
            return round(100*changes[0]/total, 2), round(100*changes[2]/total, 2)
    return None, None


def ranks(values):
    # Average equal ranks so ties in rounded readings cannot manufacture a trend.
    positions = {}
    for i, value in enumerate(sorted(values)):
        positions.setdefault(value, []).append(i)
    center = (len(values)-1)/2
    centered = {v: median(indexes)-center for v, indexes in positions.items()}
    return [centered[v] for v in values]


def association(points, by_time, metric):
    """Require repeat observations in both regimes and a material latency gap."""
    pairs = [(by_time[time][metric], latency) for time, calls, latency, _ in points
             if calls >= 5 and time in by_time and by_time[time].get(metric) is not None]
    if len(pairs) < 8:
        return None
    limit, label, unit, action = METRICS[metric]
    high = [ms for value, ms in pairs if value >= limit]
    low = [ms for value, ms in pairs if value < limit]
    if min(len(high), len(low)) < 3 or median(high) < max(median(low)*1.5, median(low)+5):
        return None
    values, times = zip(*pairs)
    x, y = ranks(values), ranks(times)
    # The two distinct regimes and the latency gap ensure nonzero variance.
    rho = sum(a*b for a, b in zip(x, y)) / sqrt(sum(a*a for a in x) * sum(b*b for b in y))
    if rho >= 0.75:
        evidence = (f'{label} ≥ {limit}{unit} in {len(high)} of {len(pairs)} matched intervals. '
                    f'Median of interval means {median(high):.2f} ms vs {median(low):.2f} ms below threshold. '
                    f'Spearman ρ={rho:.2f}. Shared host activity can also explain this association.')
        return rho, evidence, action
    return None


def correlate(result, previous):
    """Attach aggregate Linux metrics and bounded, evidence-linked findings."""
    doc, now = result['diagnostics'], result['captured']
    prior = previous.get('diagnostics') or {}
    if previous.get('site') != result['site'] or not 0 < now-previous.get('captured', 0) <= 900:
        prior = {}
    ticks, current = read_host()
    if ticks and prior.get('ticks') and ticks[0] != prior['ticks'][0]:
        prior = {}
    current['captured'] = now
    current['cpu'], current['iowait'] = cpu_percent(ticks, prior.get('ticks'))
    doc['ticks'] = ticks
    history = [h for h in prior.get('host', []) if now-86400 < h['captured'] < now]
    doc['host'] = history[-71:] + [current]
    by_time = {h['captured']: h for h in doc['host']}
    hot = [k for k, (limit, *_) in METRICS.items() if current[k] is not None and current[k] >= limit]
    if not hot:
        return
    reports = {(r['source'], r['title']): r for r in doc['reports']}

    def add(source, title, evidence, action):
        reports[source, title] = dict(captured=now, severity='warning', title=title, evidence=evidence,
                                      next=action, source=source, score=0)

    readings = ', '.join(f'{METRICS[k][1]} {current[k]}{METRICS[k][2]}' for k in hot)
    for check in doc['checks']:
        if check['id'] in ('PG03', 'MY03') and check['rows']:
            add(check['id'], 'Lock waits with elevated host metrics',
                f"{len(check['rows'])} sampled lock edges alongside {readings}. Coincidence alone cannot explain the waits.",
                'Trace the final blocker and its open transaction first. ' + METRICS[hot[0]][3])
    for item in doc['fingerprints']:
        points = item['points']
        if not points or points[-1][0] != now or points[-1][1] < 5:
            continue
        source = 'PG12' if item['engine'] == 'PostgreSQL' else 'MY05'
        identity = f"{item['scope']} · {item['fingerprint']}"
        best = max(filter(None, (association(points, by_time, k) for k in hot)), default=None)
        if best:
            add(source, 'Host-linked latency · ' + identity, best[1], best[2])
        elif item['regression']:
            add(source, 'Concurrent regression and host pressure · ' + identity,
                f'{points[-1][2]} ms/call vs {item["baseline"]} ms baseline alongside {readings}. '
                'Insufficient evidence of a repeatable association.', METRICS[hot[0]][3])
    doc['reports'] = sorted(reports.values(), key=lambda r: (
        r['captured'], r['severity'] == 'critical', r['score']), reverse=True)[:40]
