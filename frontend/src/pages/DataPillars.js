import React, { useEffect, useRef, useState } from 'react';
import { CButton, CCard, CCardBody, CFormSelect, CTable } from '@coreui/react';
import api from '../services/api';
import RuntimeInvestigation from './RuntimeInvestigation';
import './DataPillars.css';

const labels = { review: 'Review', stale: 'Stale', unknown: 'Unknown', pass: 'Pass', empty: 'No data' };
const priority = Object.keys(labels);
const stamp = value => new Date(value).toLocaleString();

export async function loadAssessment(after, signal) {
  const {data} = await api.get('/api/aws/inventory/data-services', {params: after ? {after} : {}, signal});
  if (!data?.services?.length || !Array.isArray(data.resources)) throw new Error('Invalid assessment');
  return data;
}

function resultFor(row, code) {
  const result = row.results.find(item => item.code === code);
  return result && ['pass','unknown','review','stale'].includes(result.status)
    ? result : { status:'unknown' };
}

export function summarize(rows, code, runtimePillar) {
  const counts = {review:0, stale:0, unknown:0, pass:0};
  for (const row of rows) {
    const status = runtimePillar
      ? row.diagnostics?.find(d => d.pillar === runtimePillar)?.status
      : resultFor(row,code).status;
    counts[Object.hasOwn(counts,status) ? status : 'unknown']++;
  }
  return {...counts, status:priority.find(key => counts[key]) || 'empty'};
}

function Scope({label, values, value, onChange}) {
  return <CFormSelect className="w-auto mw-100" size="sm" aria-label={label} value={value}
    onChange={e => onChange(e.target.value)}>
    <option value="">All {label.toLowerCase()}s</option>
    {[...new Set(values)].sort().map(v => <option key={v} value={v}>{v}</option>)}
  </CFormSelect>;
}

function Evidence({selection:{check,service,rows,summary}}) {
  const evidence = rows.map(row => ({...row,...resultFor(row,check.code)}))
    .sort((a,b) => priority.indexOf(a.status) - priority.indexOf(b.status));
  return <CCard id="pillar-evidence" className="my-3" aria-label="Check details">
    <CCardBody>
      <div className="d-flex flex-wrap gap-2 small text-body-secondary">
        <strong>{service.name}</strong> · {check.pillar} <code className="ms-auto">{check.code}</code>
      </div>
      <h2 className="h5 mt-2">{check.title}</h2>
      <p><strong>Suggested action</strong> · {check.action}</p>
      {!rows.length ? <p className="text-body-secondary mb-0">No matching resources for this check in the loaded inventory.</p> : <>
        <div className="d-flex gap-3 flex-wrap small mb-2">
          {Object.keys(summary).filter(key => key !== 'status').map(k => <span key={k}>{labels[k]} <strong>{summary[k]}</strong></span>)}
        </div>
        <div className="table-responsive" style={{maxHeight:'24rem'}}>
          <CTable small striped className="mb-0">
            <thead><tr><th>Resource</th><th>Account · Region</th><th>Result</th><th>Evidence</th><th>Refreshed</th></tr></thead>
            <tbody>{evidence.map(row => <tr key={row.id}>
              <td>{row.resource_id}</td><td>{row.account_id} · {row.region}</td>
              <td><span data-status={row.status}>{labels[row.status]}</span></td>
              <td>{row.status === 'stale' ? 'Sync inventory to reassess.' : row.evidence || 'Required evidence unavailable.'}</td>
              <td>{stamp(row.refreshed_at)}</td>
            </tr>)}</tbody>
          </CTable>
        </div>
      </>}
    </CCardBody>
  </CCard>;
}

export default function DataPillars({ first }) {
  const [data, setData] = useState(first);
  const [account, setAccount] = useState('');
  const [region, setRegion] = useState('');
  const [runtime, setRuntime] = useState(false);
  const [selected, setSelected] = useState('');
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const controller = useRef(null);
  useEffect(() => () => controller.current?.abort(), []);

  async function more() {
    if (controller.current || !data.next) return;
    const request = new AbortController();
    controller.current = request;
    setError('');
    setLoading(true);
    try {
      const next = await loadAssessment(data.next, request.signal);
      if (request.signal.aborted) return;
      // Sync appends new observation IDs. A later page may have fresher
      // evidence for a resource we already displayed.
      const unique = new Map();
      for (const row of [...data.resources, ...next.resources]) {
        const key = JSON.stringify([row.account_id, row.region, row.service, row.resource_id]);
        const prior = unique.get(key);
        if (!prior || Date.parse(row.refreshed_at) >= Date.parse(prior.refreshed_at)) {
          unique.set(key, row);
        }
      }
      setData({...data, resources:[...unique.values()], next:next.next, unclassified:data.unclassified+next.unclassified});
    } catch (err) {
      if (!request.signal.aborted) {
        if ([401,403].includes(err.response?.status)) setData(null);
        else setError('Could not load more resources. Retry or refresh the inventory.');
      }
    } finally {
      controller.current = null;
      if (!request.signal.aborted) setLoading(false);
    }
  }

  if (!data) return <p role="alert">Inventory access denied. Check your permissions and refresh.</p>;
  const scoped = data.resources.filter(row => !account || row.account_id === account);
  const filtered = scoped.filter(row => !region || row.region === region);
  const matrix = data.services.map(service => {
    const rows = filtered.filter(row => row.service === service.id);
    return service.checks.map(check => ({service,check,rows,summary:summarize(rows,check.code,runtime && check.pillar)}));
  });
  const cells = matrix.flat();
  const active = cells.find(c=>c.check.code === selected) || cells.find(c=>c.summary.review)
    || cells.find(c=>c.rows.length) || cells[0];
  const reviews = cells.reduce((n,c) => n + c.summary.review, 0);
  const runtimeReviews = filtered.reduce((count,row) =>
    count + (row.diagnostics?.filter(d => d.status === 'review').length || 0), 0);
  const assessed = filtered.some(row => row.diagnostics?.some(d => ['pass','review'].includes(d.status)));
  const gaps = cells.reduce((n,c) => n + c.summary.unknown + c.summary.stale, 0);

  return <section className="data-pillars">
    <div className="d-flex align-items-center flex-wrap gap-2 mb-2">
      <strong className="me-auto">AWS Well-Architected · Data services</strong>
      <Scope label="Account" values={data.resources.map(r => r.account_id)} value={account}
        onChange={v=>{setAccount(v);setRegion('');}} />
      <Scope label="Region" values={scoped.map(r => r.region)} value={region} onChange={setRegion} />
    </div>
    <p className="small text-body-secondary mb-2">
      Saved inventory · Started {stamp(data.evaluated_at)} · Evidence older than {data.stale_after_hours} hours is stale.
      Refresh to start a new assessment.
    </p>
    {data.next && <div className="alert alert-warning d-flex flex-wrap gap-2 align-items-center py-2">
      <span className="me-auto">Partial inventory · Filters and checks use loaded resources only.</span>
      <CButton size="sm" color="dark" onClick={more} disabled={loading}>{loading ? 'Loading…' : 'Load more'}</CButton>
    </div>}
    {error && <p role="alert">{error}</p>}
    {data.unclassified > 0 && <p className="small" role="status">{data.unclassified} unclassified resources excluded across loaded accounts.</p>}
    <div className="d-flex gap-2 align-items-center flex-wrap mb-2">
      <div className="btn-group" role="group" aria-label="Assessment type">
        {['Configuration','Runtime'].map((name,i) =>
          <CButton key={name} size="sm" color="primary" variant={runtime === !!i ? undefined : 'outline'}
            aria-current={runtime === !!i ? 'true' : undefined}
            onClick={() => {setSelected('');setRuntime(!!i);}}>{name}</CButton>)}
      </div>
      {!runtime && <span className="small">{assessed
        ? runtimeReviews + (runtimeReviews === 1 ? ' runtime check' : ' runtime checks') + ' to review'
        : 'No current runtime assessments'}</span>}
    </div>
    <div className="d-flex gap-3 flex-wrap mb-2">
      <span><strong>{filtered.length}</strong> resources</span>
      <span><strong>{reviews}</strong> checks to review</span>
      <span><strong>{gaps}</strong> stale or unknown</span>
    </div>
    {!filtered.length && <p role="status">No matching resources. Sync AWS inventory or adjust filters. Select any check to see what it measures.</p>}
    <p className="small mb-2">Each cell shows the highest-priority result and its count. Select a cell for evidence. A pass applies only to the check shown.</p>
    <div className="table-responsive border rounded">
      <CTable small className="pillar-matrix mb-0 align-middle text-center">
        <thead><tr><th className="text-start">Service</th>
          {matrix[0].map(({check}) => <th scope="col" key={check.code}>{check.pillar}</th>)}
        </tr></thead>
        <tbody>{matrix.map(row => <tr key={row[0].service.id}>
          <th scope="row" className="text-start">{row[0].service.name} <span className="fw-normal text-body-secondary">({row[0].rows.length})</span></th>
          {row.map(cell => {
            const {check, service, summary} = cell;
            const text = [labels[summary.status],summary[summary.status]].join(' ').trim();
            return <td key={check.code}>
              <button data-status={summary.status} aria-label={service.name+' · '+check.pillar+' · '+text}
                aria-pressed={active === cell} aria-controls="pillar-evidence" title={runtime ? check.pillar : check.title}
                onClick={() => setSelected(check.code)}>{text}</button>
            </td>;
          })}
        </tr>)}</tbody>
      </CTable>
    </div>
    {runtime
      ? <RuntimeInvestigation key={active.check.code} selection={active} labels={labels}/>
      : <Evidence selection={active}/>}
  </section>;
}
