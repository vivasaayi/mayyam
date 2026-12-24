import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import PostgresInventory from './PostgresInventory';
globalThis.IS_REACT_ACT_ENVIRONMENT = true;

test('Postgres separates current health from missing samples and shows observed history', async () => {
  const node=document.createElement('div');
  const root=createRoot(node);
  const render = async sample => act(async()=>root.render(<PostgresInventory sample={sample}/>));
  await render(null);
  expect(node.textContent).toContain('PostgreSQL discovery unavailable');
  const db={name:'main',bytes:2048,connections:1,waiting:0,deadlocks:0,details:null};
  const sample={site:'staging',captured:1000,version:'18',databases:[db],connections:1,capacity:10,
    waiting:1,active:0,ungranted:1,bytes:2048,history:[[700,2,0,1024,1],[1000,1,1,2048,0]]};
  await render(sample);
  for(const text of ['Stale','Backup status unavailable','main','Catalog unavailable','waiting for locks']) expect(node.textContent).toContain(text);
  expect(node.querySelectorAll('svg').length).toBeGreaterThanOrEqual(3);
  await render({...sample,history:[sample.history[1]]});
  expect(node.textContent).toContain('Waiting for another sample');
  await act(async()=>root.unmount());
});
