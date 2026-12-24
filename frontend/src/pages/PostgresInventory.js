import React, { useEffect, useState } from 'react';
import { CButton, CFormInput, CTable } from '@coreui/react';

const size = n => n >= 1073741824 ? (n/1073741824).toFixed(2)+' GiB' :
  n >= 1048576 ? (n/1048576).toFixed(2)+' MiB' : Math.round(n/1024)+' KiB';
const when = n => n ? new Date(n*1000).toLocaleString() : 'None recorded';
const catalogs = {
  tables:['Schema','Table','Est. rows','Total size','Est. dead rows'],
  indexes:['Schema','Table','Index','Size','Validity'],
  schemas:['Schema'], extensions:['Extension','Version'],
  foreign_keys:['Schema','Table','Target schema','Target table'],
};

function Catalog({details}) {
  const [tab,setTab]=useState('tables');
  const [term,setTerm]=useState('');
  const [page,setPage]=useState(0);
  if(!details) return <p role="status">Catalog unavailable for this database.</p>;
  const rows=details[tab].map(r=>Array.isArray(r)?r:[r])
    .filter(row=>row.join(' ').toLowerCase().includes(term.toLowerCase().trim()));
  const first=page*12;
  return <>
    {details.truncated && <p role="status">Large catalog. Showing a limited selection of objects.</p>}
    <div className="d-flex gap-2 flex-wrap mb-2">
      {Object.keys(catalogs).map(key=><CButton key={key} size="sm" color="primary"
        variant={tab===key?undefined:'outline'} aria-pressed={tab===key}
        onClick={()=>{setTab(key);setTerm('');setPage(0);}}>
        {key==='foreign_keys'?'Foreign keys':key[0].toUpperCase()+key.slice(1)} ({details[key].length})
      </CButton>)}
    </div>
    <CFormInput type="search" aria-label="Search PostgreSQL catalog" placeholder="Filter database objects"
      value={term} onChange={e=>{setTerm(e.target.value);setPage(0);}} />
    {rows.length ? <CTable striped responsive small className="mt-2">
      <thead><tr>{catalogs[tab].map(c=><th key={c}>{c}</th>)}</tr></thead>
      <tbody>{rows.slice(first,first+12).map((row,i)=><tr key={i}>
        {row.map((v,j)=><td style={{overflowWrap:'anywhere'}} key={j}>
          {j===3&&tab!=='foreign_keys'?size(v):typeof v==='boolean'?(v?'Valid':'Invalid'):v}
        </td>)}
      </tr>)}</tbody>
    </CTable> : <p>{term?'No matches.':'No entries recorded.'}</p>}
    {rows.length>12 && <div className="d-flex align-items-center gap-2">
      <CButton size="sm" disabled={!page} onClick={()=>setPage(page-1)}>Previous</CButton>
      {first+1}–{Math.min(first+12,rows.length)} of {rows.length}
      <CButton size="sm" disabled={first+12>=rows.length} onClick={()=>setPage(page+1)}>Next</CButton>
    </div>}
  </>;
}

function Chart({rows,index,label,value}) {
  const vs=rows.map(row=>row[index]);
  const low=Math.min(...vs), high=Math.max(...vs);
  const format=index===3?size:String;
  const duration=rows.length>1?rows[rows.length-1][0]-rows[0][0]:0;
  const path=rows.map(([t],i)=>{
    const x=2+296*(t-rows[0][0])/(duration||1);
    const y=high===low?25:46-42*(vs[i]-low)/(high-low);
    return (i===0||t-rows[i-1][0]>660?'M':'L')+x+' '+y;
  }).join(' ');
  return <div className="col-6 col-lg-3"><div className="border rounded p-3 h-100">
    <div className="small text-body-secondary">{label}</div>
    <strong className="fs-5">{value}</strong>
    {duration>0 && <>
      <svg role="img" aria-label={label+' trend'} viewBox="0 0 300 50" width="100%">
        <path d={path} stroke={index===2&&high?'#b45309':'#167b91'} strokeWidth="3" fill="none" />
      </svg>
      <small>Min {format(low)} · Max {format(high)}</small>
    </>}
  </div></div>;
}

export default function PostgresInventory({sample}) {
  const [name,setName]=useState('');
  const [hours,setHours]=useState(24);
  const [now,setNow]=useState(()=>Date.now()/1000);
  useEffect(()=>{
    const timer=setInterval(()=>setNow(Date.now()/1000),30000);
    return ()=>clearInterval(timer);
  },[]);
  if(!sample) return <p role="status">PostgreSQL discovery unavailable. Refresh to retry.</p>;
  const {databases,backup,captured}=sample;
  const db=databases.find(d=>d.name===name)||databases.find(d=>d.name==='mayyam')||databases[0];
  const rows=sample.history.filter(r=>r[0]>=captured-hours*3600);
  const warning=now-captured>600||captured>now+60;
  const overdue=backup && (!backup.last||now-backup.last>30*3600);
  return <section aria-label="PostgreSQL host" className="mb-4 pb-4 border-bottom">
    <h2 className="h4">PostgreSQL inventory</h2>
    <p>{sample.site} · PostgreSQL {sample.version} · {sample.recovery?'Standby':'Primary'} · {sample.replicas} streaming replicas · {Math.floor(sample.uptime/86400)} days up</p>
    {warning && <p role="alert" className="alert alert-warning">Stale or unexpected collection time. Refresh to check discovery.</p>}
    {sample.waiting>0 && <p role="alert" className="alert alert-warning">{sample.waiting} sessions waiting for locks</p>}
    {sample.connections>=0.8*sample.capacity && <p role="alert">Connection usage is at least 80%.</p>}
    <div className="d-flex flex-wrap align-items-center gap-2 mb-2">
      <span className="me-auto small">Collected {when(captured)} · {rows.length} samples · Every 5 min</span>
      {[1,24,168].map(n=><CButton key={n} size="sm" variant={hours===n?undefined:'outline'} color="primary"
        aria-pressed={hours===n} onClick={()=>setHours(n)}>{n===168?'7 days':n+'h'}</CButton>)}
    </div>
    <div className="row g-2 mb-2">
      <Chart rows={rows} index={1} label="Connections" value={sample.connections+' / '+sample.capacity}/>
      <Chart rows={rows} index={4} label="Active clients" value={sample.active}/>
      <Chart rows={rows} index={2} label="Lock waits" value={sample.waiting}/>
      <Chart rows={rows} index={3} label="Database storage" value={size(sample.bytes)}/>
    </div>
    {rows.length<2 ? <small>Waiting for another sample to draw trends.</small> :
      <small>Observed {when(rows[0][0])} – {when(captured)}. Gaps over 11 minutes break the lines.</small>}
    <p className="mt-2">Pending locks {sample.ungranted} · Idle in transaction {sample.idle_tx} · Oldest open transaction {sample.oldest}s</p>
    <h3 className="h6">Backups and WAL archiving</h3>
    {backup ? <>
      {(!backup.ok||overdue) && <p role="alert" className="alert alert-warning">{overdue?'No successful backup in the last 30 hours.':'Backup repository or latest backup reports a problem.'}</p>}
      <p>Last successful backup ({backup.kind||'unknown'}) · {when(backup.last)} · Last full · {when(backup.full)} · {backup.count} retained successful backups</p>
    </> : <p role="alert">Backup status unavailable</p>}
    <p>Archive mode {sample.archive_mode} · Archived {sample.archived} · Last success {when(sample.last_archived)} · Failures {sample.failed} · Last failure {when(sample.last_failed)}</p>
    {sample.last_failed>(sample.last_archived||0) && <p role="alert">Latest WAL archive attempt failed.</p>}
    <h3 className="h5">Discovered databases ({databases.length})</h3>
    <CTable small responsive striped>
      <thead><tr>{['Database','Size','Clients','Active','Waiting','Deadlocks','Cache hit'].map(k=><th key={k}>{k}</th>)}</tr></thead>
      <tbody>{databases.map(d=><tr key={d.name}>
        <td><button type="button" className={'btn btn-link p-0 '+(d===db?'fw-bold':'')} aria-pressed={d===db} onClick={()=>setName(d.name)}>{d.name}</button></td>
        <td>{size(d.bytes)}</td><td>{d.connections}</td><td>{d.active}</td><td>{d.waiting}</td><td>{d.deadlocks}</td><td>{d.cache==null?'—':d.cache+'%'}</td>
      </tr>)}</tbody>
    </CTable>
    {db && <><h3 className="h6 text-break">Catalog · {db.name}</h3>
      <p className="small">Cumulative counters · {db.commits} commits · {db.rollbacks} rollbacks · {size(db.temp_bytes)} temporary writes</p>
      <Catalog key={db.name} details={db.details}/></>}
  </section>;
}
