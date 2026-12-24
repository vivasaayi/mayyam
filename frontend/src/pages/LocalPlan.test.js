import { describe, expect, test } from 'vitest'
import { review } from './LocalPlan'

describe('private plan review', () => {
  test('limits output and distinguishes cardinality and spill evidence', () => {
    const rows = review(JSON.stringify([{Plan:{'Node Type':'Sort','Sort Space Type':'Disk',
      Plans:[{'Node Type':'Seq Scan','Relation Name':'orders','Plan Rows':20,'Actual Rows':2000,
        'Rows Removed by Filter':10000,Filter:"account = 'secret'",'Actual Loops':3}]}}]))
    expect(rows).toHaveLength(2)
    expect(rows[0].advice).toMatch(/spill/i)
    expect(rows[1].advice).toMatch(/statistics/)
    expect(rows[1].advice).toMatch(/index/)
    expect(JSON.stringify(rows)).not.toContain('secret')
    expect(rows[1].depth).toBe(1)
  })

  test('handles nested MySQL query blocks without printing conditions', () => {
    const rows = review(JSON.stringify({query_block:{nested_loop:[{table:{
      access_type:'ALL', table_name:'orders', rows_examined_per_scan:20000,
      filtered:'2.5', attached_condition:'secret'
    }}]}}))
    expect(rows[0].advice).toMatch(/index/)
    expect(JSON.stringify(rows)).not.toContain('secret')
  })

  test.each(['{}', '[]', 'null', 'x'.repeat(1048577)])('rejects invalid or oversized input %#', text => {
    expect(() => review(text)).toThrow()
  })
})
