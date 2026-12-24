import React, { useState } from 'react';
import { CBadge, CCard, CCardBody, CFormInput, CFormSelect, CTable } from '@coreui/react';
import { Link, useSearchParams } from 'react-router-dom';
import QueryIntelligence from './QueryIntelligence';

const engine = id => id.startsWith('MY') ? 'MySQL' : 'PostgreSQL';
const identity = check => check.id + ':' + check.scope;
const timestamp = seconds => new Date(seconds * 1000).toLocaleString();

function BlockingPaths({ rows }) {
  // Bound both cycles and fan-out. The edge table below remains authoritative.
  const paths = new Set();
  let budget = 500;
  function follow(path) {
    if (budget <= 0 || paths.size >= 25) return;
    budget--;
    const last = path.at(-1);
    const next = rows.filter(r => r.waiter === last);
    const cycle = path.indexOf(last) !== path.length - 1;
    if (!next.length || cycle || path.length >= 25) {
      paths.add(path.join(' → ') + (cycle ? ' (cycle)' : path.length >= 25 ? ' …' : ''));
      return;
    }
    for (const { blocker } of next) follow([...path, blocker]);
  }
  const waiters = [...new Set(rows.map(r => r.waiter))];
  const roots = waiters.filter(w => !rows.some(r => r.blocker === w));
  for (const id of roots.length ? roots : waiters) follow([id]);
  return <div className="alert alert-warning">
    <strong>Waiter → blocker · up to 25 sampled paths</strong>
    {[...paths].map(path => <div key={path}>{path}</div>)}
  </div>;
}

function Result({ check: { id, rows, status } }) {
  if (status === 'unconfigured') return <p role="status">MySQL is not configured for this site.</p>;
  if (status !== 'ok') return <p role="status">
    Check unavailable. {['PG12', 'PG13'].includes(id)
      ? 'Review pg_stat_statements in PG11.'
      : id.startsWith('MY') ? 'Review Performance Schema in MY01.' : 'Check collection time limits and monitoring grants.'}
  </p>;
  if (!rows.length) return <p>No rows in this sample.</p>;
  const columns = Object.keys(rows[0]);
  return <>
    {['PG03', 'MY03'].includes(id) && <BlockingPaths rows={rows} />}
    <CTable responsive small striped hover className="text-nowrap">
      <thead><tr>{columns.map(name => <th key={name}>{name}</th>)}</tr></thead>
      <tbody>{rows.map((row, i) => <tr key={i}>
        {columns.map(name => <td key={name}>{row[name]}</td>)}
      </tr>)}</tbody>
    </CTable>
  </>;
}

function Workbench({ checks }) {
  const [params, setParams] = useSearchParams();
  const [term, setTerm] = useState('');
  const filtered = checks.filter(c =>
    [c.id, engine(c.id), c.scope, c.title].join(' ').toLowerCase().includes(term.trim().toLowerCase()));
  const selected = filtered.find(c => identity(c) === params.get('check'))
    || filtered.find(c => c.id === params.get('check')) || filtered[0];
  return <>
    <div className="d-flex gap-2 flex-wrap mb-3">
      {Object.entries({
        PG01: 'Connections', PG02: 'Transactions', PG03: 'Postgres locks',
        PG12: 'Top statements', MY03: 'MySQL locks', MY05: 'Top digests',
      }).filter(([id]) => checks.some(check => check.id === id)).map(([id, title]) =>
        <Link key={id} className="btn btn-sm btn-outline-secondary" to={'?check=' + id} onClick={() => setTerm('')}>
          {title}
        </Link>)}
    </div>
    <div className="row g-2 mb-3">
      <div className="col-md-4">
        <CFormInput aria-label="Filter checks" type="search" placeholder="ID, engine, database or topic"
          value={term} onChange={e => setTerm(e.target.value)} />
      </div>
      <div className="col-md-8">
        <CFormSelect aria-label="Choose check" disabled={!selected} value={selected ? identity(selected) : ''}
          onChange={e => setParams({ check: e.target.value })}>
          {filtered.map(c => <option key={identity(c)} value={identity(c)}>
            {c.id} · {c.scope} · {c.title.split('.')[0]} · {c.status}
          </option>)}
        </CFormSelect>
      </div>
    </div>
    {!selected ? <p role="status">No matching checks.</p> : <CCard>
      <CCardBody>
        <h2 className="h5">{selected.id} · {engine(selected.id)} · {selected.scope}</h2>
        <p>{selected.title}</p>
        <details className="mb-3">
          <summary>View SQL</summary>
          <pre className="bg-body-tertiary p-3 mt-2" style={{ whiteSpace: 'pre-wrap' }}>{selected.sql}</pre>
        </details>
        <Result check={selected} />
      </CCardBody>
    </CCard>}
  </>;
}

function Timeline({ host, fingerprints }) {
  const percent = value => Number.isFinite(value) ? value.toFixed(1) + '%' : '—';
  const totals = new Map();
  for (const {points} of fingerprints) {
    for (const [at, calls, , ms] of points) {
      const total = totals.get(at) || {calls:0, ms:0};
      totals.set(at, {calls:total.calls + calls, ms:total.ms + ms});
    }
  }
  return <section className="mb-4">
    <h2 className="h5">Linux and database timeline</h2>
    {!host.length ? <p role="status">Host samples unavailable.</p> : <>
      <p className="small text-body-secondary">Calls and database time cover retained fingerprints with matching
        interval endpoints. Dashes indicate missing evidence. Shared host pressure can have other causes.</p>
      <div style={{maxHeight:'32vh',overflow:'auto'}}>
        <CTable aria-label="Linux and database timeline" small striped className="text-nowrap">
          <thead className="sticky-top"><tr>
            {['Ending','Calls','DB ms','CPU','I/O wait','Memory used','Root used','Load per CPU']
              .map(label => <th key={label}>{label}</th>)}
          </tr></thead>
          <tbody>{[...host].sort((a,b) => b.captured - a.captured).map(point => {
            const query = totals.get(point.captured);
            return <tr key={point.captured}>
              <td>{timestamp(point.captured)}</td>
              <td>{query?.calls ?? '—'}</td><td>{query?.ms.toFixed(2) ?? '—'}</td>
              <td>{percent(point.cpu)}</td><td>{percent(point.iowait)}</td>
              <td>{percent(point.memory)}</td><td>{percent(point.disk)}</td>
              <td>{point.load?.toFixed(2) ?? '—'}</td>
            </tr>;
          })}</tbody>
        </CTable>
      </div>
    </>}
  </section>;
}

function Investigations({ reports, host, fingerprints }) {
  return <>
    <p>Up to 40 findings from the past week. Local rules and a nearest-neighbor model compare call volume and latency.
      Novelty measures distance from typical activity. Verify each finding against current evidence.</p>
    <Timeline host={host || []} fingerprints={fingerprints} />
    {!reports.length && <p role="status">No findings recorded in the available samples.</p>}
    {reports.map((r, i) => <CCard key={i} className="mb-3">
      <CCardBody>
        <div className="d-flex gap-2 align-items-center flex-wrap mb-2">
          <CBadge color={['high','critical'].includes(r.severity) ? 'danger' : 'secondary'}>{r.severity}</CBadge>
          <span className="small">{timestamp(r.captured)} · {r.source} {r.score > 0 && '· Novelty ' + r.score + '×'}</span>
        </div>
        <h2 className="h5">{r.title}</h2>
        <p>{r.evidence}</p>
        <p><strong>Next check</strong> · {r.next}</p>
        {/^((PG|MY)\d\d)$/.test(r.source) &&
          <Link to={'/diagnostics?check=' + r.source}>Inspect latest {r.source} sample</Link>}
      </CCardBody>
    </CCard>)}
  </>;
}

export default function DiagnosticWorkspace({ sample, view }) {
  if (!sample?.diagnostics) return <p role="status">Diagnostics unavailable. Check discovery and refresh.</p>;
  const { checks, fingerprints, reports, host, plans } = sample.diagnostics;
  const age = Date.now() / 1000 - sample.captured;
  const ready = checks.filter(c => c.status === 'ok').length;
  return <section style={{ overflowWrap: 'anywhere' }}>
    <p className="small text-body-secondary">
      {sample.site} · {timestamp(sample.captured)} · Five-minute snapshots · {ready}/{checks.length} checks available
    </p>
    {(age > 600 || age < -60) && <p role="alert" className="alert alert-warning">Stale or unexpected collection time.</p>}
    {view === 'diagnostics' && <>
      <p>Check library v1 · Read-only results from the latest collection. SQL is shown for review.</p>
      <Workbench checks={checks} />
    </>}
    {view === 'query-fingerprints' && <QueryIntelligence captured={sample.captured} fingerprints={fingerprints} checks={checks} plans={plans} />}
    {view === 'ai-analysis' && <Investigations reports={reports} host={host} fingerprints={fingerprints} />}
  </section>;
}
