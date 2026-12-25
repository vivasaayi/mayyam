import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, vi } from 'vitest';
import DatabaseProbes from './DatabaseProbes';
import catalog from './DatabaseProbes.json';

const pillars = ['Operational excellence','Security','Reliability','Performance efficiency','Cost optimization','Sustainability'];
let root, node;
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  node = document.createElement('div');
  root = createRoot(node);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});
const show = (service,pillar) => act(async () => root.render(<DatabaseProbes service={service} pillar={pillar}/>));

test.each(['mysql','postgres'])('%s provides a fixed read-only probe per pillar', async service => {
  for (const pillar of pillars) {
    await show(service,pillar);
    const query = node.querySelector('pre').textContent;
    expect(query).toEqual(catalog[service][pillar].sql);
    expect(query).toMatch(/^SELECT [^;]+;$/);
    expect(query).not.toMatch(/\b(query|digest_text|sql_text|query_sample_text|password|execute|update|delete|into|insert|drop|call)\b/i);
    expect(node.textContent).toContain(catalog[service][pillar].interpretation);
  }
});

test('copies the reviewed statement only, clears status on switch and handles denied clipboard', async () => {
  const writeText = vi.fn().mockResolvedValueOnce().mockRejectedValueOnce(new Error());
  vi.stubGlobal('navigator',{clipboard:{writeText}});
  await show('mysql','Performance efficiency');
  await act(async () => node.querySelector('button').click());
  expect(writeText).toHaveBeenCalledWith(catalog.mysql['Performance efficiency'].sql);
  expect(node.textContent).toContain('Copied');
  await show('postgres','Security');
  expect(node.textContent).not.toContain('Copied');
  await act(async () => node.querySelector('button').click());
  expect(node.textContent).toContain('Select the SQL');
  await show('s3','Security');
  expect(node.textContent).toBe('');
});
