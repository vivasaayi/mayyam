import React, { useEffect, useState } from 'react';
import { CButton, CContainer, CTable } from '@coreui/react';
import PostgresInventory from './PostgresInventory';
import LinuxInventory from './LinuxInventory';
import api from '../services/api';

async function fetchInventory(page) {
  const [cloud, databases, linux, postgres] = await Promise.all([
    api.get('/api/cloud/resources', { params: { page, page_size: 25 } }),
    api.get('/api/databases'),
    api.get('/api/linux/inventory').then(r=>r.data).catch(()=>null),
    api.get('/api/postgres/inventory').then(r=>r.data).catch(()=>null),
  ]);
  return { ...cloud.data, databases: databases.data, linux, postgres };
}

function InventoryTable({ rows, fields, empty }) {
  if (!rows.length) return <p className="text-body-secondary">{empty}</p>;
  return (
    <CTable responsive striped small>
      <thead><tr>{Object.values(fields).map(title => <th key={title}>{title}</th>)}</tr></thead>
      <tbody>{rows.map(row => (
        <tr key={row.id}>{Object.keys(fields).map(field => <td key={field}>{row[field] || '—'}</td>)}</tr>
      ))}</tbody>
    </CTable>
  );
}

export default function PrivateInventory({ logout, load = fetchInventory }) {
  const [page, setPage] = useState(0);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState('');
  const [inventory, setInventory] = useState(null);
  useEffect(() => {
    let active = true;
    setError('');
    setInventory(null);
    load(page).then(data => {
      if (active) setInventory(data);
    }).catch(() => {
      if (active) setError('Unable to load inventory. Check your private access and refresh.');
    });
    return () => { active = false; };
  }, [page, revision, load]);

  return (
    <CContainer className="py-4">
      <header className="d-flex align-items-center flex-wrap gap-2 mb-4">
        <strong className="fs-4 me-auto">NaduMayyam</strong>
        <CButton variant="outline" onClick={() => setRevision(n => n + 1)}>Refresh</CButton>
        <CButton color="secondary" onClick={() => logout().catch(() => setError('Sign out failed. Please retry.'))}>Sign out</CButton>
      </header>
      <main>
        <h1 className="h3">Private inventory</h1>
        <p className="text-body-secondary">Read-only access to the latest saved inventory.</p>
        {error && <p role="alert">{error}</p>}
        {!inventory && !error && <p role="status">Loading inventory…</p>}
        {inventory && <>
          <PostgresInventory sample={inventory.postgres} />
          <LinuxInventory snapshot={inventory.linux} />
          <h2 className="h5 mt-4">Cloud resources ({inventory.total})</h2>
          <InventoryTable rows={inventory.resources} empty="No cloud resources recorded."
            fields={{name:'Name', provider:'Provider', resource_type:'Type', region:'Region', last_refreshed:'Last refresh'}} />
          {(page > 0 || inventory.total_pages > 1) && <div className="d-flex gap-2">
            <CButton disabled={!page} onClick={() => setPage(page - 1)}>Previous</CButton>
            <CButton disabled={page + 1 >= inventory.total_pages} onClick={() => setPage(page + 1)}>Next</CButton>
          </div>}
          <h2 className="h5 mt-4">Database connections ({inventory.databases.length})</h2>
          <InventoryTable rows={inventory.databases} empty="No database connections recorded."
            fields={{name:'Name', connection_type:'Type', connection_status:'Status', last_connected_at:'Last connection'}} />
        </>}
      </main>
    </CContainer>
  );
}
