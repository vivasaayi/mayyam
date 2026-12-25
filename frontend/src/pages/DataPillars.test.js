import React, { act } from 'react';
import { createRoot } from 'react-dom/client';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, vi } from 'vitest';
import App from '../App';
import api from '../services/api';
import { AuthContext } from '../context/AuthContext';
import { summarize } from './DataPillars';

globalThis.IS_REACT_ACT_ENVIRONMENT = true;
const pillars = ['Operational excellence','Security','Reliability','Performance efficiency','Cost optimization','Sustainability'];
const services = ['mysql','postgres','redis','opensearch','kafka','kinesis','sqs','dynamodb','s3'].map(id => ({
  id, name: id.toUpperCase(), checks: pillars.map((pillar,i) => ({
    pillar, code: id+'-'+i, title: id+' '+pillar, action: 'Inspect '+id+' '+i,
  })),
}));
const resource = (id,status) => ({
  id, service:'s3', account_id:id, region:'region-'+id, resource_id:'bucket-'+id,
  refreshed_at:'2026-01-10T12:00:00Z',
  results:[{code:'s3-1',status,evidence:'Bucket evidence '+id}],
});
const page = {services, resources:[], evaluated_at:'2026-01-10T12:01:00Z', stale_after_hours:24, unclassified:0, next:null};

test('separates missing, stale and mixed evidence from fully passing checks', () => {
  const rows = ['unknown','stale','pass','review'].map((status,i) => resource(String(i),status));
  expect(summarize([], 's3-1').status).toBe('empty');
  expect(summarize(rows, 's3-2').unknown).toBe(4);
  expect(summarize(rows, 's3-1')).toMatchObject({status:'review', pass:1, unknown:1, stale:1, review:1});
  expect(summarize(rows.slice(0,3), 's3-1').status).not.toBe('pass');
  expect(summarize([rows[2]], 's3-1').status).toBe('pass');
});

let root, node, get;
beforeEach(() => {
  node = document.createElement('div');
  root = createRoot(node);
  vi.stubGlobal('matchMedia', () => ({addEventListener(){},removeEventListener(){}}));
  get = vi.spyOn(api,'get');
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
const mount = () => act(async () => root.render(
  <AuthContext.Provider value={{user:{inventoryOnly:true},isAuthenticated:true}}>
    <MemoryRouter initialEntries={['/data-pillars']}><App /></MemoryRouter>
  </AuthContext.Provider>));
const click = text => act(async () => [...node.querySelectorAll('button')].find(b=>b.textContent===text).click());

test('opens all 54 checks even when inventory is empty', async () => {
  get.mockResolvedValue({data:page});
  await mount();
  expect(node.querySelectorAll('button[aria-pressed]')).toHaveLength(54);
  expect(node.textContent).toContain('No matching resources');
  expect(node.querySelector('[data-status="pass"]')).toBeNull();
  await act(async () => node.querySelector('[aria-label^="S3 · Sustainability"]').click());
  expect(node.textContent).toContain('Inspect s3 5');
});

test('uses the cursor, flags incomplete pages and filters evidence by region', async () => {
  get.mockResolvedValueOnce({data:{...page,next:'cursor',resources:[resource('a','review')]}})
    .mockResolvedValueOnce({data:{...page,resources:[resource('b','pass')]}});
  await mount();
  expect(node.textContent).toContain('Partial inventory');
  await click('Load more');
  expect(get).toHaveBeenLastCalledWith('/api/aws/inventory/data-services',expect.objectContaining({params:{after:'cursor'}}));
  expect(node.textContent).not.toContain('Partial inventory');
  await act(async () => node.querySelector('[aria-label^="S3 · Security"]').click());
  expect(node.textContent).toContain('Bucket evidence a');
  await act(async () => {
    const select = node.querySelector('select[aria-label="Region"]');
    select.value = 'region-b';
    select.dispatchEvent(new Event('change',{bubbles:true}));
  });
  expect(node.textContent).not.toContain('Bucket evidence a');
  expect(node.textContent).toContain('Bucket evidence b');
});

test('refresh discards older responses and withholds denied evidence', async () => {
  let finish;
  get.mockImplementationOnce(() => new Promise(resolve=>{finish=resolve;}))
    .mockRejectedValueOnce({response:{status:403}});
  await mount();
  await click('Refresh');
  await act(async () => finish({data:{...page,resources:[resource('a','review')]}}));
  expect(node.querySelector('[role="alert"]').textContent).toContain('access');
  expect(node.textContent).not.toContain('Bucket evidence a');
});

test('manual refresh resets cursor, account and resource state', async () => {
  get.mockResolvedValueOnce({data:{...page,next:'cursor',resources:[resource('a','review')]}})
    .mockResolvedValueOnce({data:{...page,resources:[resource('b','pass')]}})
    .mockResolvedValueOnce({data:{...page,resources:[resource('c','review')]}});
  await mount();
  await click('Load more');
  const account = node.querySelector('select[aria-label="Account"]');
  await act(async () => {
    account.value='b';
    account.dispatchEvent(new Event('change',{bubbles:true}));
  });
  await click('Refresh');
  expect(get).toHaveBeenLastCalledWith('/api/aws/inventory/data-services',expect.objectContaining({params:{}}));
  expect(node.textContent).toContain('Bucket evidence c');
  expect(node.textContent).not.toContain('Bucket evidence b');
});

test('regular users outside admin cannot open the data service inventory', async () => {
  await act(async () => root.render(
    <AuthContext.Provider value={{user:{roles:['user']},isAuthenticated:true}}>
      <MemoryRouter initialEntries={['/data-pillars']}><App /></MemoryRouter>
    </AuthContext.Provider>));
  expect(node.querySelector('a[href="/data-pillars"]')).toBeNull();
  expect(get).not.toHaveBeenCalled();
});

test('a sync between pages replaces older evidence without merging accounts', async () => {
  const old = resource('a','review');
  const newer = {...resource('a','pass'),id:'updated',refreshed_at:'2026-01-10T12:01:00Z'};
  const other = {...old,id:'separate',account_id:'b'};
  get.mockResolvedValueOnce({data:{...page,next:'cursor',resources:[old]}})
    .mockResolvedValueOnce({data:{...page,resources:[newer,other]}});
  await mount();
  await click('Load more');
  await act(async () => node.querySelector('[aria-label^="S3 · Security"]').click());
  expect(node.querySelectorAll('#pillar-evidence tbody tr')).toHaveLength(2);
  expect(node.querySelectorAll('#pillar-evidence [data-status="pass"]')).toHaveLength(1);
});

test('separates runtime findings from configuration and scopes the investigation to a resource', async () => {
  const cpu = {name:'CPUUtilization',unit:'%',points:[[1768046100,4],[1768046400,30],[1768047000,91]]};
  const db = {...resource('a','pass'),service:'mysql',resource_id:'orders',
    diagnostics:pillars.map((pillar,i) => ({pillar,title:'Probe '+i,status:i===3?'review':'pass',
      evidence:'Measured '+i,action:'Verify '+i,metrics:i===3?[cpu]:[]})),
    investigation:{summary:'Check recent workload.',findings:[{title:'CPU spike',evidence:'Higher than baseline',action:'Review digests',confidence:'medium'}]}};
  get.mockResolvedValue({data:{...page,resources:[db,{...db,id:'b',resource_id:'payments',diagnostics:[],investigation:null}]}});
  await mount();
  expect(node.textContent).toContain('1 runtime check to review');
  await click('Runtime');
  expect(node.querySelector('[aria-label="MYSQL · Performance efficiency · Review 1"]')
    .getAttribute('aria-pressed')).toBe('true');
  expect(node.textContent).toContain('Probe 3');
  expect(node.textContent).toContain('Verify 3');
  expect(node.textContent).toContain('Review digests');
  expect(node.querySelector('svg[role="img"]').getAttribute('aria-label')).toContain('91 %');
  expect(node.querySelectorAll('svg polyline')).toHaveLength(1);
  const pick = node.querySelector('select[aria-label="Resource"]');
  await act(async () => { pick.value='b'; pick.dispatchEvent(new Event('change',{bubbles:true})); });
  expect(node.textContent).not.toContain('CPU spike');
  expect(node.querySelector('svg[role="img"]')).toBeNull();
  expect(node.textContent).toContain('MAYYAM_AWS_DATA_METRICS=true');
  await click('Configuration');
  expect(node.querySelector('select[aria-label="Resource"]')).toBeNull();
});

test('never treats missing or stale runtime evidence as a pass', async () => {
  const row = {...resource('a','pass'),diagnostics:[{pillar:'Security',status:'stale',title:'Audit',metrics:[]}]};
  get.mockResolvedValue({data:{...page,resources:[row]}});
  await mount();
  expect(node.textContent).toContain('No current runtime assessments');
  await click('Runtime');
  expect(node.querySelector('[aria-label="S3 · Security · Stale 1"]')).toBeTruthy();
  expect(node.querySelector('[aria-label="S3 · Reliability · Unknown 1"]')).toBeTruthy();
  expect(node.querySelector('[data-status="pass"]')).toBeNull();
});
