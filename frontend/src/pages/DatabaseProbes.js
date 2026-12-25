import React, { useState } from 'react';
import { CButton } from '@coreui/react';
import catalog from './DatabaseProbes.json';

function Probe({probe, engine}) {
  const [message,setMessage] = useState('');
  async function copy() {
    try {
      await navigator.clipboard.writeText(probe.sql);
      setMessage('Copied');
    } catch {
      setMessage('Select the SQL and copy it manually.');
    }
  }
  return <details className="my-3 border rounded p-2">
    <summary><strong>Read-only SQL</strong> · {engine} · {probe.title}</summary>
    <p className="small mt-2">Review in your database client with a monitoring role and a short statement timeout. Mayyam does not run this query.</p>
    <pre className="bg-body-tertiary p-2" tabIndex={0}>{probe.sql}</pre>
    <CButton type="button" size="sm" color="primary" variant="outline" onClick={copy}>Copy SQL</CButton>
    <span role="status" className="small ms-2">{message}</span>
    <p className="mt-2 mb-0">{probe.interpretation}</p>
  </details>;
}

export default function DatabaseProbes({service,pillar}) {
  const probe = catalog[service]?.[pillar];
  if (!probe?.sql) return null;
  return <Probe key={service + pillar} probe={probe} engine={service === 'mysql' ? 'MySQL 8' : 'PostgreSQL 14+'}/>;
}
