import React, { useRef, useState } from 'react'
import { CButton, CTable } from '@coreui/react'

const limit = 1024 * 1024
const invalid = () => { throw new Error('Unsupported plan') }
const label = x => typeof x === 'string' && /^[a-z0-9_ .-]{1,100}$/i.test(x) ? x : '—'
const count = x => Number.isFinite(x) && x >= 0 ? x : null

function postgres(node, depth) {
  const operation = label(node['Node Type'])
  const estimated = count(node['Plan Rows'])
  const actual = count(node['Actual Rows'])
  const removed = count(node['Rows Removed by Filter'])
  const hints = []
  if (actual !== null && estimated !== null &&
      Math.max(actual, estimated) >= 10 * Math.max(1, Math.min(actual, estimated))) {
    hints.push('Estimate differs by at least 10×. Check column statistics and skew.')
  }
  if (node['Sort Space Type'] === 'Disk' || node['Hash Batches'] > 1) {
    hints.push('Disk spill or multiple batches. Review input size and memory per concurrent operation.')
  }
  if (operation === 'Seq Scan' && removed >= 1000 && actual !== null && removed >= actual * 4) {
    hints.push('Discarded ' + removed + ' rows per loop. Review predicate columns and existing indexes before testing a selective index.')
  }
  if (node['Actual Loops'] >= 1000) hints.push('Repeated ' + node['Actual Loops'] + ' times. Inspect the parent join and inner lookup.')
  return { operation, object: label(node['Relation Name'] || node['Index Name']), estimated,
    actual, depth, cost: count(node['Total Cost']), advice: hints.join(' ') }
}

function mysql(table, depth) {
  const estimated = count(table.rows_examined_per_scan)
  const hints = []
  if (table.access_type === 'ALL' && estimated >= 1000 && table.filtered != null && Number(table.filtered) <= 20) {
    hints.push('Large selective scan. Compare available indexes with filter and join columns.')
  }
  if (table.using_join_buffer) hints.push('Join buffer in use. Review the join order and lookup keys.')
  return { operation: label(table.access_type), object: label(table.table_name), depth, estimated,
    actual: null, cost: count(Number(table.cost_info?.prefix_cost)), advice: hints.join(' ') }
}

// Whitelist numeric metadata and identifiers. Never render expressions or store the original file.
export function review(text) {
  if (text.length > limit) invalid()
  const data = JSON.parse(text)
  const pg = Array.isArray(data) ? data[0]?.Plan : data?.Plan
  const root = pg || data?.query_block
  const rows = []
  let visited = 0
  function walk(node, depth) {
    if (!node || typeof node !== 'object' || ++visited > 2000 || depth > 64 || rows.length >= 300) invalid()
    if (pg) {
      if (typeof node['Node Type'] !== 'string') invalid()
      rows.push(postgres(node, depth))
      for (const child of node.Plans || []) walk(child, depth + 1)
    } else {
      if (typeof node.access_type === 'string') rows.push(mysql(node, depth))
      for (const child of Object.values(node)) {
        if (child && typeof child === 'object') walk(child, depth + 1)
      }
    }
  }
  walk(root, 0)
  if (!rows.length) invalid()
  return rows
}

export default function LocalPlan() {
  const [rows, setRows] = useState([])
  const [error, setError] = useState(false)
  const version = useRef(0)
  function clear() {
    version.current++
    setRows([])
    setError(false)
  }
  async function load(event) {
    const file = event.target.files[0]
    event.target.value = ''
    if (!file) return
    clear()
    const current = version.current
    try {
      if (file.size > limit) invalid()
      const result = review(await file.text())
      if (version.current === current) setRows(result)
    } catch {
      if (version.current === current) setError(true)
    }
  }
  return <details className="my-3">
    <summary className="fw-semibold">Review a local execution plan</summary>
    <p className="mt-2">Open PostgreSQL EXPLAIN (FORMAT JSON) or MySQL EXPLAIN FORMAT=JSON output.
      The file stays in this browser. No SQL runs. Maximum 1 MiB and 300 operations.</p>
    <input aria-label="Execution plan JSON" className="form-control mb-2" type="file" accept=".json,application/json" onChange={load} />
    {error && <p role="alert">Unable to read the plan. Check the JSON format, size and nesting.</p>}
    {rows.length > 0 && <>
      <CButton size="sm" variant="outline" color="secondary" onClick={clear}>Clear local plan</CButton>
      <p className="small mt-2">PostgreSQL shows rows per loop. MySQL shows estimated rows examined per scan.
        Costs are optimizer units. Validate suggestions with a representative workload.</p>
      <CTable responsive small striped>
        <thead><tr>{['Operation','Object','Estimated','Actual','Cost','Review'].map(x => <th key={x}>{x}</th>)}</tr></thead>
        <tbody>{rows.map((r,i) => <tr key={i}>
          <td style={{paddingLeft: Math.min(r.depth, 12) * 12 + 4, whiteSpace:'nowrap'}}>{r.operation}</td>
          {[r.object,r.estimated,r.actual,r.cost,r.advice || '—'].map((x,j) => <td key={j}>{x ?? '—'}</td>)}
        </tr>)}</tbody>
      </CTable>
    </>}
  </details>
}
