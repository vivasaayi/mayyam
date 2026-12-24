import LocalPlan from "./LocalPlan";
import React, { useState } from 'react';
import { CButton, CFormInput, CTable } from '@coreui/react';
import PlanAnalysis from './PlanAnalysis';
import { Link } from 'react-router-dom';

function latest(item, captured) {
  const point = item.points.at(-1);
  return point?.[0] === captured ? point : null;
}

function History({ item }) {
  return <section className="mt-3">
    <h2 className="h5">Interval history · {item.fingerprint}</h2>
    <p>{item.engine} · {item.scope}</p>
    {item.points.length ? <CTable responsive small striped className="text-nowrap">
      <thead><tr><th>Ending</th><th>Calls</th><th>Mean ms</th><th>Total ms</th></tr></thead>
      <tbody>{[...item.points].reverse().map(([time, calls, mean, total]) =>
        <tr key={time}>
          <td>{new Date(time * 1000).toLocaleString()}</td>
          <td>{calls}</td><td>{mean}</td><td>{total}</td>
        </tr>)}</tbody>
    </CTable> : <p>Waiting for new calls over two comparable snapshots.</p>}
  </section>;
}

function ratio(a, b, percent = false) {
  if (!Number.isFinite(+a) || a == null || !Number.isFinite(+b) || !(+b > 0)) return '—';
  return percent ? (100 * a / b).toFixed(1) + '%' : (a / b).toFixed(2);
}

function Counters({ item, checks }) {
  const pg = item.engine === 'PostgreSQL';
  const id = pg ? 'PG12' : 'MY05';
  const rows = checks.find(c => c.id === id && c.status === 'ok')?.rows || [];
  // The same query ID can exist under different roles, nesting contexts and databases.
  const row = rows.find(r => pg
    ? r.fingerprint === item.fingerprint && item.scope === `DB ${r.dbid} · role ${r.userid} · top ${r.toplevel}`
    : r.digest === item.fingerprint && r.schema_name === item.scope);
  if (!row) return <p className="my-3">Cumulative counters unavailable for this scope.</p>;
  const fields = pg ? {
    Calls: row.calls, 'Mean ms': row.mean_ms, 'Rows per call': ratio(row.rows, row.calls),
    'Shared block reads': row.shared_blks_read,
    'Shared buffer hit rate': ratio(row.shared_blks_hit, +row.shared_blks_hit + +row.shared_blks_read, true),
    'Temp blocks written': row.temp_blks_written, 'WAL bytes': row.wal_bytes,
  } : {
    Calls: row.count_star, 'Mean ms': row.mean_ms, Errors: row.sum_errors,
    'Rows examined': row.sum_rows_examined, 'Rows sent': row.sum_rows_sent,
    'Rows examined per row sent': ratio(row.sum_rows_examined, row.sum_rows_sent),
    'Rows affected': row.sum_rows_affected,
  };
  return <section className="mt-3">
    <h2 className="h5">Cumulative counters</h2>
    <p>{item.scope} · {item.fingerprint} · Since {(pg ? row.stats_since : row.first_seen) || 'unknown'}</p>
    <dl className="row g-2">
      {Object.entries(fields).map(([label, value]) => <div key={label} className="col-6 col-md-3">
        <dt className="small text-body-secondary">{label}</dt><dd className="mb-0">{value ?? '—'}</dd>
      </div>)}
    </dl>
    <Link to={'/diagnostics?check=' + id}>Review {id} evidence</Link>
  </section>;
}

export default function QueryIntelligence({ fingerprints, checks, captured, plans }) {
  const [search, setSearch] = useState('');
  const [key, setKey] = useState('');
  const filtered = fingerprints.filter(f => [f.engine, f.scope, f.fingerprint].join(' ')
    .toLowerCase().includes(search.trim().toLowerCase()));
  filtered.sort((a, b) => Number(b.regression) - Number(a.regression)
    || (latest(b, captured)?.[3] ?? -1) - (latest(a, captured)?.[3] ?? -1));
  const selected = filtered.find(f => f.key === key) || filtered[0];
  return <>
    <p>Top statements by lifetime database time, ranked here by regression and latest interval time.
      Identifiers only. The baseline is the median of at least three earlier intervals with five or more calls.
      A regression requires five calls, at least twice the baseline and at least 10 ms of added latency.</p>
    {checks.filter(c => ['PG12', 'MY05'].includes(c.id) && c.status !== 'ok').map(c =>
      <p key={c.id}><Link to={'/diagnostics?check=' + c.id}>
        {c.id === 'PG12' ? 'PostgreSQL statements' : 'MySQL digests'} · {c.status}
      </Link></p>)}
    {fingerprints.length === 0 ? <p role="status">No query fingerprints available in this snapshot.</p> : <>
      <CFormInput type="search" aria-label="Filter fingerprints" placeholder="Engine, scope or fingerprint"
        value={search} onChange={e => setSearch(e.target.value)} />
      {!selected ? <p role="status">No matching fingerprints.</p> : <>
        <div style={{ maxHeight: '40vh', overflow: 'auto' }}>
          <CTable small hover className="text-nowrap align-middle">
            <thead className="sticky-top"><tr>
              <th>Fingerprint</th><th>Scope</th><th>Calls</th><th>Total ms</th><th>Mean ms</th><th>Baseline ms</th><th>Change</th>
            </tr></thead>
            <tbody>{filtered.map(f => {
              const point = latest(f, captured);
              return <tr key={f.key} className={selected === f ? 'table-active' : ''}>
                <td><CButton size="sm" color="link" aria-pressed={selected === f} onClick={() => setKey(f.key)}>
                  <span title={f.fingerprint}>{f.fingerprint.length > 22 ? f.fingerprint.slice(0, 16) + '…' : f.fingerprint}</span>
                </CButton></td>
                <td>{f.engine} · {f.scope}</td>
                <td>{point?.[1] ?? '—'}</td>
                <td>{point?.[3] ?? '—'}</td>
                <td>{point?.[2] ?? '—'}</td>
                <td>{f.baseline ?? 'Learning'}</td>
                <td>
                  {f.regression && <strong className="text-danger">Regression </strong>}
                  {point && f.baseline > 0 ? (point[2] / f.baseline).toFixed(1) + '×' : '—'}
                </td>
              </tr>;
            })}</tbody>
          </CTable>
        </div>
        <Counters item={selected} checks={checks} />
        <History item={selected} />
      </>}
    </>}
    <PlanAnalysis plans={plans || []} />
    <LocalPlan />
  </>;
}
