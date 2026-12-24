import React, { useEffect, useState } from 'react';
import { CButton, CFormInput, CTable } from '@coreui/react';

const tables = {
  containers: ['Container','State','Health'],
  services: ['Service','Load','Active','State'],
  startup: ['Service file','Enablement'],
  listeners: ['Protocol','Port','Binding','Family'],
  interfaces: ['Interface','State','MTU'],
  disks: ['Disk','Size','Mode'],
  packages: ['Package','Version'],
  reboot: ['Packages requesting reboot'],
};
const title = key => key[0].toUpperCase() + key.slice(1);
const gib = n => (n / 1073741824).toFixed(1) + ' GiB';
const pageSize = 15;

function fields(key, row) {
  if (key === 'disks') return [row[0], gib(row[1]), row[2]];
  if (key === 'containers') {
    const [name, state, health] = row;
    return [name, state, state !== 'running' ? 'Inactive' : health === 'none' ? 'No check' : health];
  }
  return row;
}

function Metric({ label, value, detail }) {
  return <div className="col-6 col-lg-3"><div className="border rounded p-3 h-100">
    <div className="small text-body-secondary">{label}</div>
    <strong className="fs-5">{value}</strong>
    <div className="small">{detail}</div>
  </div></div>;
}

export default function LinuxInventory({ snapshot }) {
  const [tab, setTab] = useState('containers');
  const [term, setTerm] = useState('');
  const [page, setPage] = useState(0);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30000);
    return () => clearInterval(timer);
  }, []);
  if (!snapshot) return <p role="status">Linux inventory unavailable. Refresh to retry.</p>;
  const { sections, captured } = snapshot;
  const data = k => sections[k]?.data;
  const host = data('host'), memory = data('memory'), disk = data('root');
  const running = data('containers')?.filter(r => r[1] === 'running');
  const age = now - Date.parse(captured);
  const keys = Object.keys(tables).filter(k => data(k));
  const key = keys.includes(tab) ? tab : keys[0];
  const rows = (data(key) || []).map(r => fields(key,r))
    .filter(row => row.join(' ').toLowerCase().includes(term.trim().toLowerCase()));
  const start = page * pageSize;
  return <section aria-label="Linux host" className="border-bottom pb-4 mb-4">
    <div className="d-flex flex-wrap align-items-center gap-2">
      <h2 className="h4 me-auto mb-0">Linux inventory</h2>
      <span className="small text-body-secondary">Collected {new Date(captured).toLocaleString()} · Every 5 min</span>
    </div>
    {(!Number.isFinite(age) || age > 600000 || age < -60000) &&
      <p className="alert alert-warning mt-2" role="alert">Stale or unexpected snapshot time. Refresh to check discovery.</p>}
    {Object.entries(sections).map(([name,part]) => part.status !== 'ok' &&
      <div key={name} className="text-warning-emphasis">{title(name)} unavailable ({part.status})</div>)}
    {host && <p className="mt-2">VPS · {host.os} · {host.kernel} · {host.architecture} · {Math.floor(host.uptime_seconds/86400)} days up</p>}
    {host?.reboot_marker && <p className="alert alert-warning py-2">Reboot requested by Linux. Review updates before scheduling maintenance.</p>}
    <div className="row g-2 mb-3">
      {host && <Metric label="Logical CPUs" value={host.cpus} detail={'Load · '+host.load.map(v=>v.toFixed(2)).join(' / ')} />}
      {memory && <Metric label="Available RAM" value={gib(memory.MemAvailable)} detail={gib(memory.MemTotal)+' total'} />}
      {disk && <Metric label="Root disk free" value={gib(disk.available)} detail={gib(disk.total)+' total'} />}
      {running && <Metric label="Running containers" value={running.length}
        detail={running.filter(r=>r[2]==='unhealthy').length+' unhealthy · '+running.filter(r=>r[2]==='none').length+' unchecked'} />}
    </div>
    {data('services') && <p>Services · {data('services').filter(r=>r[3]==='running').length} running · {data('services').filter(r=>r[2]==='failed').length} failed</p>}
    {key && <>
      <div className="d-flex flex-wrap gap-2 mb-3">
        {keys.map(k => <CButton key={k} size="sm" color="primary" variant={key===k?undefined:'outline'}
          aria-pressed={key===k} onClick={()=>{setTab(k);setPage(0);setTerm('');}}>
          {title(k)} ({data(k).length})
        </CButton>)}
      </div>
      <CFormInput type="search" aria-label="Search Linux inventory" placeholder={'Search '+key}
        value={term} onChange={e=>{setTerm(e.target.value);setPage(0);}} />
      {key==='listeners' && <small>Socket bindings alone do not indicate public access.</small>}
      {rows.length ? <CTable small striped responsive className="mt-2">
        <thead><tr>{tables[key].map(name=><th key={name}>{name}</th>)}</tr></thead>
        <tbody>{rows.slice(start,start+pageSize).map((row,i)=><tr key={i}>
          {row.map((value,j)=><td key={j} style={{overflowWrap:'anywhere'}}>{value}</td>)}
        </tr>)}</tbody>
      </CTable> : <p className="mt-2">{term ? 'No matches.' : 'No entries recorded.'}</p>}
      {rows.length > pageSize && <div className="d-flex align-items-center gap-2">
        <CButton size="sm" disabled={!page} onClick={()=>setPage(page-1)}>Previous</CButton>
        <span>{start+1}–{Math.min(start+pageSize,rows.length)} of {rows.length}</span>
        <CButton size="sm" disabled={start+pageSize>=rows.length} onClick={()=>setPage(page+1)}>Next</CButton>
      </div>}
    </>}
  </section>;
}
