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
