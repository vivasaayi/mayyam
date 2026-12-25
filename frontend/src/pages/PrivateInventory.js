import React, { useEffect, useState } from 'react';
import { CButton, CContainer, CTable, CWidgetStatsA } from '@coreui/react';
import PostgresInventory from './PostgresInventory';
import LinuxInventory from './LinuxInventory';
import api from '../services/api';
import { Link } from 'react-router-dom';
import DataPillars, { loadAssessment } from './DataPillars';
import DiagnosticWorkspace from './DiagnosticWorkspace';
import { managedViews, isDiagnostic } from './managedViews';

async function fetchInventory(page, view) {
  if (view === 'data-pillars') return loadAssessment();
  if (isDiagnostic(view) || view === 'postgres') {
    return { postgres: (await api.get('/api/postgres/inventory')).data };
  }
  if (view === 'linux') return { linux: (await api.get('/api/linux/inventory')).data };
  if (view === 'databases') return { databases: (await api.get('/api/databases')).data };
  if (view === 'cloud-resources') {
    return (await api.get('/api/cloud/resources', { params: { page, page_size: 25 } })).data;
  }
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

function DashboardMetrics({ inventory: { linux, postgres, total } }) {
  const learned = postgres?.diagnostics?.fingerprints.filter(f => f.baseline != null);
  const cards = [
    ['Databases', postgres?.databases.length, 'primary'],
    ['Containers', linux?.sections.containers?.data?.length, 'info'],
    ['Cloud resources', total, 'secondary'],
    ['Query regressions', learned?.length ? learned.filter(f => f.regression).length : null, 'dark'],
  ];
  return <div className="row g-2 mb-4">
    {cards.map(([label, value, color]) => <div className="col-6 col-lg-3" key={label}>
      <CWidgetStatsA className="h-100 pb-3" color={color} title={label} value={String(value ?? '—')} />
    </div>)}
  </div>;
}

export default function PrivateInventory({ logout, load = fetchInventory, view = '' }) {
  const [page, setPage] = useState(0);
  const [revision, setRevision] = useState(0);
  const [error, setError] = useState('');
  const [inventory, setInventory] = useState(null);
  useEffect(() => {
    let active = true;
    setError('');
    setInventory(null);
    let timer;
    let idle;
    let interacted = false;
    const lock = () => {
      active = false;
      clearTimeout(timer);
      setInventory(null);
      setError('Session ended. Reload to sign in again.');
    };
    const activity = event => {
      if (event && (!event.isTrusted || document.hidden)) return;
      interacted = Boolean(event);
      clearTimeout(idle);
      idle = setTimeout(lock, 15 * 60000);
    };
    const storage = event => { if (event.key === 'mayyam.logout') lock(); };
    const restore = event => { if (event.persisted) window.location.reload(); };
    const events = ['pointerdown', 'keydown', 'wheel', 'touchstart'];
    events.forEach(name => window.addEventListener(name, activity));
    window.addEventListener('storage', storage);
    window.addEventListener('pageshow', restore);
    activity();
    function tick() {
      if (!active) return;
      if (interacted && !document.hidden) {
        interacted = false;
        refresh();
      } else timer = setTimeout(tick, 60000);
    }
    async function refresh() {
      try {
        const data = await load(page, view);
        if (active) {
          setError('');
          setInventory(data);
        }
      } catch {
        if (active) {
          setInventory(null);
          setError('Unable to load inventory. Check your private access and refresh.');
        }
      } finally {
        // Keep the cursor and evidence together until an explicit refresh.
        if (active && view !== 'data-pillars') timer = setTimeout(tick, 60000);
      }
    }
    refresh();
    return () => {
      active = false;
      clearTimeout(timer);
      clearTimeout(idle);
      events.forEach(name => window.removeEventListener(name, activity));
      window.removeEventListener('storage', storage);
      window.removeEventListener('pageshow', restore);
    };
  }, [page, revision, load, view]);

  return (
    <CContainer fluid className="pb-4 px-0">
      <header className="d-flex align-items-center flex-wrap gap-2 mb-4">
        <h1 className="h3 me-auto mb-0">{view ? managedViews[view] : 'Private inventory'}</h1>
        <CButton variant="outline" color="primary" onClick={() => setRevision(n => n + 1)}>Refresh</CButton>
        {logout && <CButton color="secondary" onClick={() => logout().catch(() => setError('Sign out failed. Please retry.'))}>Sign out</CButton>}
      </header>
      <main>
        {!view && <p className="text-body-secondary">Dashboard · Read-only inventory · Refreshes each minute while in use</p>}
        {error && <p role="alert">{error}</p>}
        {!inventory && !error && <p role="status">Loading inventory…</p>}
        {inventory && <>
          {view === 'data-pillars' && <DataPillars first={inventory} />}
          {!view && <DashboardMetrics inventory={inventory} />}
          {(!view || view === 'postgres') && inventory.postgres?.diagnostics &&
            <nav aria-label="Database shortcuts" className="d-flex flex-wrap gap-3 mb-3">
              <Link to="/diagnostics?check=PG03">Inspect locks</Link>
              <Link to="/diagnostics?check=PG02">Review transactions</Link>
              <Link to="/query-fingerprints">Compare queries</Link>
              <Link to="/ai-analysis">Investigations ({inventory.postgres.diagnostics.reports.length})</Link>
            </nav>}
          {isDiagnostic(view) && <DiagnosticWorkspace sample={inventory.postgres} view={view} />}
          {(!view || view === 'postgres') && <PostgresInventory sample={inventory.postgres} />}
          {(!view || view === 'linux') && <LinuxInventory snapshot={inventory.linux} />}
          {(!view || view === 'cloud-resources') && <>
          <h2 className="h5 mt-4">Cloud resources ({inventory.total})</h2>
          <InventoryTable rows={inventory.resources} empty="No cloud resources recorded."
            fields={{name:'Name', provider:'Provider', resource_type:'Type', region:'Region', last_refreshed:'Last refresh'}} />
          {(page > 0 || inventory.total_pages > 1) && <div className="d-flex gap-2">
            <CButton disabled={!page} onClick={() => setPage(page - 1)}>Previous</CButton>
            <CButton disabled={page + 1 >= inventory.total_pages} onClick={() => setPage(page + 1)}>Next</CButton>
          </div>}
          </>}
          {(!view || view === 'databases') && <>
          <h2 className="h5 mt-4">Database connections ({inventory.databases.length})</h2>
          <InventoryTable rows={inventory.databases} empty="No database connections recorded."
            fields={{name:'Name', connection_type:'Type', connection_status:'Status', last_connected_at:'Last connection'}} />
          </>}
        </>}
      </main>
    </CContainer>
  );
}
