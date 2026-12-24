import React, { useState } from 'react';
import { CCard, CCardBody, CFormInput, CFormSelect } from '@coreui/react';

function kind({fingerprint, plan}) {
  if (!fingerprint) return 'Catalog review';
  return fingerprint === 'PG01' ? 'Diagnostic estimate · PG01' : (plan ? 'Workload estimate · ' : 'Shape only · ') + fingerprint;
}

export default function PlanAnalysis({ plans }) {
  const [filter, setFilter] = useState('');
  const [key, setKey] = useState('');
  const choices = plans.map((p, index) => ({
    ...p, key: JSON.stringify([index, p.scope, p.fingerprint, p.shape]),
    context: p.evidence.match(/^DB \d+ · role \d+ · top (?:true|false)/)?.[0],
  })).filter(p => [p.scope, p.shape, kind(p), p.context, p.recommendation, p.plan]
    .join(' ').toLowerCase().includes(filter.trim().toLowerCase()));
  const chosen = choices.find(p => p.key === key) || choices[0];
  return <section className="my-4">
    <h2 className="h5">Execution plans and index review</h2>
    <p className="small text-body-secondary">
      PostgreSQL estimates for supported query shapes. Actual timings and parameter values may differ.
      Review write overhead and existing indexes before making changes.
    </p>
    {!plans.some(p => p.fingerprint && p.fingerprint !== 'PG01' && p.plan) &&
      <p role="status">No workload plan available in this sample. PG01 covers the connection check only.</p>}
    {!!plans.length && <>
      <div className="row g-2 mb-3">
        <div className="col-md-4">
          <CFormInput type="search" aria-label="Filter plans" placeholder="Fingerprint, database, scan or index"
            value={filter} onChange={e => setFilter(e.target.value)} />
        </div>
        <div className="col-md-8">
          <CFormSelect aria-label="Choose plan or recommendation" disabled={!chosen} value={chosen?.key || ''}
            onChange={e => setKey(e.target.value)}>
            {choices.map(p => <option key={p.key} value={p.key}>{p.scope} · {kind(p)} · {p.shape} {p.context}</option>)}
          </CFormSelect>
        </div>
      </div>
      {!chosen ? <p role="status">No matching plans or recommendations.</p> : <CCard>
        <CCardBody>
          <h3 className="h6">{chosen.scope} · {kind(chosen)}</h3>
          {chosen.shape && <code className="d-block mb-2">{chosen.shape}</code>}
          {chosen.plan && <pre className="bg-body-tertiary p-3" style={{whiteSpace:'pre-wrap'}}>{chosen.plan}</pre>}
          {chosen.evidence && <p>{chosen.evidence}</p>}
          {chosen.recommendation && <p className="mb-0"><strong>Index review</strong> · {chosen.recommendation}</p>}
        </CCardBody>
      </CCard>}
    </>}
  </section>;
}
