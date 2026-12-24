import { vi } from "vitest";
import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import PrivateInventory from './PrivateInventory';

globalThis.IS_REACT_ACT_ENVIRONMENT = true;

test('inventory only shows approved fields and distinguishes empty data from errors', async () => {
  const node = document.createElement('div');
  const root = createRoot(node);
  const render = async (load) => {
    await act(async () => root.render(<PrivateInventory load={load} logout={async () => {}} />));
  };
  await render(async () => ({ resources: [], total: 0, databases: [] }));
  expect(node.textContent).toContain('No cloud resources');
  expect(node.textContent).toContain('No database connections');
  await render(async () => ({
    resources: [{ id:'x', name:'Compute', resource_data:{ key:'private-fixture' } }], total:1,
    databases: [{ id:'y', name:'Reports', password_encrypted:'private-fixture' }],
  }));
  expect(node.textContent).toContain('Compute');
  expect(node.textContent).toContain('Reports');
  expect(node.textContent).not.toContain('private-fixture');
  expect(node.querySelectorAll('button').length).toBe(2);
  await render(async () => { throw new Error('private-fixture'); });
  expect(node.querySelector('[role=alert]').textContent).toContain('Unable to load');
  expect(node.textContent).not.toContain('Reports');
  expect(node.textContent).not.toContain('private-fixture');
  await act(async () => root.unmount());
});

test('passive refresh cannot keep an idle gateway session alive', async () => {
  vi.useFakeTimers()
  const root = createRoot(document.createElement('div'))
  const load = vi.fn(async () => ({resources:[],total:0,databases:[]}))
  try {
    await act(async () => root.render(<PrivateInventory load={load} />))
    await act(async () => vi.advanceTimersByTimeAsync(16*60*1000))
    expect(load).toHaveBeenCalledTimes(1)
  } finally {
    await act(async () => root.unmount())
    vi.useRealTimers()
  }
})
