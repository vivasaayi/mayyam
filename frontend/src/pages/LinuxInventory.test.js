import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import LinuxInventory from './LinuxInventory';

globalThis.IS_REACT_ACT_ENVIRONMENT = true;

test('Linux distinguishes stale, partial, missing and empty snapshots and searches beyond the first page', async () => {
  const node = document.createElement('div');
  const root = createRoot(node);
  const render = async snapshot => act(async () => root.render(<LinuxInventory snapshot={snapshot} />));
  await render(null);
  expect(node.textContent).toContain('unavailable');
  const ok = data => ({status:'ok',data});
  const packages = Array.from({length:31}, (_,i)=>['pkg'+i,'1.0']);
  const sample = {captured:'2024-01-01T00:00:00Z',sections:{
    packages:ok(packages), services:ok([]), containers:{status:'timeout'},
    host:ok({os:'Ubuntu',load:[1,2,3],reboot_marker:true,uptime_seconds:86400,cpus:8}),
  }};
  await render(sample);
  for(const text of ['Ubuntu','Reboot','Stale','Containers','timeout','No entries']) expect(node.textContent).toContain(text);
  await act(async()=>Array.from(node.querySelectorAll('button')).find(b=>b.textContent.startsWith('Packages')).click());
  expect(node.textContent).not.toContain('pkg30');
  const field=node.querySelector('input');
  await act(async()=>{
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(field,'PKG30');
    field.dispatchEvent(new Event('input',{bubbles:true}));
  });
  expect(node.textContent).toContain('pkg30');
  await act(async()=>root.unmount());
});
