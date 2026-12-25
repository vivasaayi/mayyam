import DatabaseProbes from "./DatabaseProbes";
import React, { useState } from 'react';
import { CCard, CCardBody, CFormSelect } from '@coreui/react';

const stamp = seconds => new Date(seconds * 1000).toLocaleString();
const numeric = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 5 });

function Trend({ metric: { name, unit, points } }) {
  if (!points.length) return <p>{name} · No samples</p>;
  const first = points[0][0];
  const [last, value] = points[points.length - 1];
  const values = points.map(point => point[1]);
  const low = Math.min(...values);
  const high = Math.max(...values);
  const format = v => numeric.format(v) + ' ' + unit;
  // Preserve elapsed time and break the line across missing five-minute periods.
  const runs = [];
  points.forEach(([time, v], i) => {
    if (!i || time - points[i - 1][0] > 300) runs.push([]);
    const x = last === first ? 150 : 4 + 292 * (time - first) / (last - first);
    const y = high === low ? 32 : 60 - 56 * (v - low) / (high - low);
    runs[runs.length - 1].push([x, y]);
  });
  const range = 'Low ' + format(low) + ' · High ' + format(high);
  return <figure className="border rounded p-2 mb-0">
    <figcaption className="d-flex justify-content-between flex-wrap gap-2">
      {name} <strong>{format(value)}</strong>
    </figcaption>
    <svg viewBox="0 0 300 64" width="100%" role="img" className="text-primary"
      aria-label={name + ' · Latest ' + format(value) + ' · ' + range}>
      {runs.map((run, i) => run.length === 1
        ? <circle key={i} cx={run[0][0]} cy={run[0][1]} r="3" fill="currentColor"/>
        : <polyline key={i} points={run.join(' ')} stroke="currentColor" strokeWidth="2" fill="none"/>)}
    </svg>
    <div className="small text-body-secondary">{range}</div>
    <details className="small">
      <summary>{points.length} samples · Latest {stamp(last)}</summary>
      <ol className="overflow-auto mb-0" style={{maxHeight:'12rem'}}>
        {points.map(([time,v]) => <li key={time}>{stamp(time)} · {v} {unit}</li>)}
      </ol>
    </details>
  </figure>;
}

export default function RuntimeInvestigation({ selection: {service, check, rows}, labels }) {
  const [id, setId] = useState('');
  const priority = Object.keys(labels);
  const resources = rows.map(row => {
    const diagnostic = row.diagnostics?.find(item => item.pillar === check.pillar);
    return { row, diagnostic, status:diagnostic?.status || 'unknown' };
  }).sort((a,b) => priority.indexOf(a.status) - priority.indexOf(b.status));
  const {row, diagnostic, status} = resources.find(item => item.row.id === id) || resources[0] || {};
  const investigation = row?.investigation;
  return <CCard id="pillar-evidence" className="my-3" aria-label="Runtime investigation">
    <CCardBody>
      <div className="small text-body-secondary mb-2">{service.name} · {check.pillar}</div>
      <DatabaseProbes service={service.id} pillar={check.pillar}/>
      {!row ? <p>No matching resources in the loaded inventory.</p> : <>
        <label className="w-100 small">Resource
          <CFormSelect aria-label="Resource" value={row.id} onChange={e => setId(e.target.value)}>
            {resources.map(item => <option key={item.row.id} value={item.row.id}>
              {labels[item.status]} · {item.row.resource_id} · {item.row.account_id} · {item.row.region}
            </option>)}
          </CFormSelect>
        </label>
        <h2 className="h5 mt-3 d-flex flex-wrap gap-2 align-items-center">
          {diagnostic?.title || 'Runtime evidence'} <span data-status={status}>{labels[status]}</span>
        </h2>
        {status === 'stale' && <p>These observations are stale. Sync inventory before acting.</p>}
        {diagnostic?.evidence && <p>{diagnostic.evidence}</p>}
        {diagnostic?.action && <p><strong>Suggested action</strong> · {diagnostic.action}</p>}
        {diagnostic?.metrics?.some(m => m.points.length) &&
          <div className="runtime-trends">{diagnostic.metrics.map(metric => <Trend key={metric.name} metric={metric}/>)}</div>}
        {!row.diagnostics?.some(d => d.metrics?.some(m => m.points.length)) &&
          <p>No metric samples saved. Check CloudWatch permissions, enable <code>MAYYAM_AWS_DATA_METRICS=true</code> on the collector and sync inventory. AWS charges may apply.</p>}
        <section className="border-top mt-3 pt-3">
          <h3 className="h6">AI investigation · All pillars for {row.resource_id}</h3>
          <p>{investigation?.summary || 'No investigation available for this resource.'}</p>
          {investigation?.findings.map((item,i) => <article key={i} className="border-start ps-3">
            <strong>{item.title}</strong> · {item.confidence}
            <p className="mb-1">{item.evidence}</p>
            <p>{item.action}</p>
          </article>)}
        </section>
      </>}
    </CCardBody>
  </CCard>;
}
