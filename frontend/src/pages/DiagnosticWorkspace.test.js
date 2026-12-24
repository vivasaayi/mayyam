import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, vi } from 'vitest';
import { AuthContext } from '../context/AuthContext';
import api from '../services/api';
import App from '../App';
import DiagnosticWorkspace from './DiagnosticWorkspace';

globalThis.IS_REACT_ACT_ENVIRONMENT = true;

const sample = {
  site: 'staging', captured: 1000, diagnostics: {
    checks: [
      { id: 'PG03', title: 'Blocker edges', scope: 'cluster', status: 'ok', sql: 'SELECT waiter, blocker',
        rows: [{ waiter: '10', blocker: '11' }, { waiter: '11', blocker: '12' }] },
      { id: 'MY05', title: 'Digests', scope: 'mysql', status: 'unconfigured', rows: [] },
    ],
    fingerprints: [{ key: 'pg:main:123', engine: 'PostgreSQL', scope: 'main', fingerprint: '123',
      points: [[700, 5, 2, 10], [1000, 7, 20, 140]], baseline: 2, regression: true }],
    reports: [{ captured: 1000, severity: 'high', source: 'PG03', score: 3, title: 'Blocked clients',
      evidence: 'Two blocked sessions', next: 'Review open transactions' }],
  },
};

let root, node;
beforeEach(() => {
  node = document.createElement('div');
  root = createRoot(node);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const render = async (view, data = sample) => act(async () =>
  root.render(<MemoryRouter><DiagnosticWorkspace view={view} sample={data} /></MemoryRouter>));

test('read-only checks show stale evidence, blocking paths and unavailable instrumentation', async () => {
  await render('diagnostics');
  expect(node.textContent).toContain('Stale');
  expect(node.textContent).toContain('10 → 11 → 12');
  expect(node.querySelector('pre').textContent).toBe('SELECT waiter, blocker');
  const select = node.querySelector('[aria-label="Choose check"]');
  await act(async () => {
    select.selectedIndex = 1;
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  expect(node.textContent).toContain('MySQL is not configured');
  expect(node.textContent).not.toContain('No rows');
  await render('diagnostics', null);
  expect(node.textContent).toContain('unavailable');
});

test('shows regression history and traceable report evidence', async () => {
  await render('query-fingerprints');
  for (const item of ['123', 'Regression', '140', '10.0×']) expect(node.textContent).toContain(item);
  await render('ai-analysis');
  for (const item of ['PG03', 'Two blocked sessions', 'Review open transactions']) expect(node.textContent).toContain(item);
});

test('owner gets the CoreUI dashboard and diagnostic links without administrative actions', async () => {
  vi.stubGlobal('matchMedia', () => ({ addEventListener() {}, removeEventListener() {} }));
  vi.spyOn(api, 'get').mockImplementation(async url => ({ data:
    url.endsWith('resources') ? { resources: [], total: 0 } : url.endsWith('databases') ? [] : null }));
  await act(async () => root.render(
    <AuthContext.Provider value={{ user: { inventoryOnly: true }, isAuthenticated: true }}>
      <MemoryRouter initialEntries={['/llm-providers']}><App /></MemoryRouter>
    </AuthContext.Provider>));
  const nav = node.querySelector('nav');
  expect(nav.textContent).toContain('Diagnostic workbench');
  expect(nav.textContent).not.toContain('LLM Providers');
  expect(node.textContent).toContain('Private inventory');
  expect(node.textContent).not.toContain('Kafka Clusters');
});

test('counter evidence is matched to the exact role, database and nesting context', async () => {
  const row = { dbid:'5', userid:'10', toplevel:'true', fingerprint:'123', stats_since:'2026-10-02', calls:'20',
    rows:'120', shared_blks_read:'3', shared_blks_hit:'27', temp_blks_written:'12', wal_bytes:'2000' };
  const checks = [{id:'PG12', status:'ok', rows:[{...row, userid:'11', wal_bytes:'99999'}, row]}];
  const fingerprints = [{...sample.diagnostics.fingerprints[0], scope:'DB 5 · role 10 · top true'}];
  await render('query-fingerprints', {...sample, diagnostics:{...sample.diagnostics, checks, fingerprints}});
  expect(node.textContent).toContain('Cumulative counters');
  expect(node.textContent).toContain('2000');
  expect(node.textContent).not.toContain('99999');
  expect(node.textContent).toContain('90.0%');
});

test('MySQL counter details distinguish schema and handle missing or zero denominators', async () => {
  const checks = [{id:'MY05', status:'ok', rows:[
    {digest:'abc',schema_name:'other',sum_rows_sent:'444'},
    {digest:'abc',schema_name:'shop',sum_rows_examined:'203',sum_rows_sent:'0',sum_errors:'3'},
  ]}];
  const fingerprints = [{ ...sample.diagnostics.fingerprints[0], engine:'MySQL',scope:'shop',fingerprint:'abc' }];
  await render('query-fingerprints', {...sample, diagnostics:{...sample.diagnostics, checks, fingerprints}});
  expect(node.textContent).toContain('203');
  expect(node.textContent).not.toMatch(/444|Infinity|NaN/);
});

test('filters plans independently from history and separates diagnostic estimates from index advice', async () => {
  const plans = [
    { fingerprint:'PG01', scope:'postgres', shape:'Clients', plan:'Aggregate', recommendation:'', evidence:'No workload plan' },
    { fingerprint:'', scope:'store', shape:'orders', plan:'', recommendation:'Review orders index', evidence:'Scans' },
  ];
  await render('query-fingerprints',{...sample, diagnostics:{...sample.diagnostics, fingerprints:[], plans}});
  expect(node.textContent).toContain('Diagnostic estimate');
  expect(node.querySelector('pre').textContent).toBe('Aggregate');
  const search = node.querySelector('[aria-label="Filter plans"]');
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(search,'orders');
    search.dispatchEvent(new Event('input',{bubbles:true}));
  });
  expect(node.textContent).toContain('Review orders index');
  expect(node.querySelector('pre')).toBeNull();
});

test('reports show host metrics aligned to the exact query interval and preserve gaps', async () => {
  const host = [{captured:1000,cpu:65.5,memory:80,iowait:null,disk:19,load:0.6}, {captured:999,cpu:0}];
  await render('ai-analysis',{...sample, diagnostics:{...sample.diagnostics,host}});
  const history = node.querySelector('[aria-label="Linux and database timeline"]');
  expect(history.textContent).toContain('65.5%');
  expect(history.textContent).toContain('140');
  expect(history.textContent).not.toContain('NaN');
  expect(history.querySelectorAll('tbody tr')[1].textContent).not.toContain('140');
});

test('shape-only entries sharing a fingerprint can be selected separately by role', async () => {
  const plans = [10,11].map(role => ({scope:'app', fingerprint:'123', shape:'SELECT', plan:'',
    evidence:'DB 1 · role ' + role + ' · top true', recommendation:'Unsupported'}));
  await render('query-fingerprints',{...sample,diagnostics:{...sample.diagnostics,plans}});
  const select = node.querySelector('[aria-label="Choose plan or recommendation"]');
  await act(async () => {
    select.selectedIndex = 1;
    select.dispatchEvent(new Event('change',{bubbles:true}));
  });
  expect(node.querySelector('h3').textContent).toContain('Shape only');
  expect(node.querySelector('.card-body').textContent).toContain('role 11');
});
