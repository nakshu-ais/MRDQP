import { useMemo, useState, useEffect } from 'react'
import * as Dialog from '@radix-ui/react-dialog'
import { DataTable } from '../components/DataTable'
import { ClaySelect } from '../components/ui'
import { toastOk, toastErr } from '../components/toast'
import * as qry from '../api/query'

// Examples match the bundled CORP_BOND_PRICE feed (scripts/example-feed.yaml)
// plus the always-available system tables.
const EXAMPLES: Record<string, string> = {
  'CorpBond — filter + sort': JSON.stringify(
    {
      table: 'CORP_BOND_PRICE',
      columns: ['security_code', 'issuer_name', 'yield_pct', 'price'],
      filters: { issuer_name: { op: 'like', value: '%FINANCE%' } },
      sort: [{ column: 'yield_pct', desc: true }],
      limit: 50,
    },
    null,
    2,
  ),
  'CorpBond — avg yield per issuer (HAVING > 12)': JSON.stringify(
    {
      table: 'CORP_BOND_PRICE',
      group_by: ['issuer_name'],
      aggregations: [
        { column: 'yield_pct', function: 'AVG', alias: 'avg_yield' },
        { column: 'security_code', function: 'COUNT', alias: 'n' },
      ],
      having: { avg_yield: { op: 'gt', value: 12 } },
      sort: [{ column: 'avg_yield', desc: true }],
    },
    null,
    2,
  ),
  'CorpBond — OR filter (coupon extremes)': JSON.stringify(
    {
      table: 'CORP_BOND_PRICE',
      columns: ['security_code', 'coupon_pct', 'maturity_date'],
      filters: { or: [{ coupon_pct: { op: 'gt', value: 13 } }, { coupon_pct: { op: 'lt', value: 6 } }] },
      sort: [{ column: 'coupon_pct', desc: true }],
    },
    null,
    2,
  ),
  'JOIN — bond rows × source file (lineage)': JSON.stringify(
    {
      table: 'CORP_BOND_PRICE',
      columns: [
        'CORP_BOND_PRICE.security_code',
        'CORP_BOND_PRICE.isin',
        'FEED_UPLOAD.source_file_name',
        'FEED_UPLOAD.uploaded_by',
      ],
      joins: [{ table: 'FEED_UPLOAD', join_type: 'INNER', on: [{ left: 'feed_id', right: 'feed_id' }] }],
      limit: 50,
    },
    null,
    2,
  ),
  'Lineage — rows by target table': JSON.stringify(
    {
      table: 'DATA_LINEAGE',
      group_by: ['target_schema', 'target_table'],
      aggregations: [{ column: 'lineage_id', function: 'COUNT', alias: 'rows' }],
      sort: [{ column: 'rows', desc: true }],
    },
    null,
    2,
  ),
  'Feeds — count by status': JSON.stringify(
    {
      table: 'FEED_UPLOAD',
      group_by: ['status'],
      aggregations: [{ column: 'feed_id', function: 'COUNT', alias: 'n' }],
      sort: [{ column: 'n', desc: true }],
    },
    null,
    2,
  ),
}

const PAGE_SIZE = 25

export function QueryPage() {
  const [payload, setPayload] = useState<string>(EXAMPLES['CorpBond — filter + sort'])
  const [result, setResult] = useState<Awaited<ReturnType<typeof qry.runQuery>> | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [saved, setSaved] = useState<Awaited<ReturnType<typeof qry.savedQueries>>>([])
  const [page, setPage] = useState(0)
  const [example, setExample] = useState('')

  useEffect(() => {
    qry.savedQueries().then(setSaved).catch(() => {})
  }, [])

  async function run() {
    setErr(null)
    setBusy(true)
    setPage(0)
    try {
      const parsed = JSON.parse(payload)
      const r = await qry.runQuery(parsed)
      setResult(r)
      toastOk(`${r.metadata.returned_records} row(s) in ${r.metadata.execution_ms} ms`)
    } catch (e: any) {
      const msg = e?.response?.data?.error?.message ?? String(e)
      setErr(msg)
      setResult(null)
      toastErr(msg)
    } finally {
      setBusy(false)
    }
  }

  async function save(name: string, description: string) {
    try {
      const parsed = JSON.parse(payload)
      await qry.saveQuery(name, description, parsed)
      setSaved(await qry.savedQueries())
      toastOk(`Saved "${name}"`)
    } catch (e: any) {
      toastErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  // Column order: server-provided metadata.columns (SELECT order), falling
  // back to first-row key order for older responses.
  const columns = useMemo(() => {
    if (!result?.data?.length) return []
    const names: string[] =
      (result.metadata as any).columns?.length
        ? (result.metadata as any).columns
        : Object.keys(result.data[0])
    return names.map((k: string) => ({
      key: k,
      header: k,
      render: (row: Record<string, unknown>) => {
        const v = row[k]
        if (v === null || v === undefined) return ''
        if (typeof v === 'number') return v.toLocaleString(undefined, { maximumFractionDigits: 4 })
        return String(v)
      },
    }))
  }, [result])

  const totalPages = result ? Math.max(1, Math.ceil(result.data.length / PAGE_SIZE)) : 1
  const pageRows = useMemo(
    () => (result ? result.data.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE) : []),
    [result, page],
  )

  return (
    <section>
      <header className="page-header">
        <h1>Query</h1>
        <span className="muted">POST /api/data/query — allow-listed tables + columns only</span>
      </header>

      <div className="query-grid">
        <div>
          <h2 className="section-h">Request</h2>
          <ClaySelect
            value={example}
            onChange={(v) => {
              setExample(v)
              if (v) setPayload(EXAMPLES[v])
            }}
            options={[
              { value: '', label: 'Example query…' },
              ...Object.keys(EXAMPLES).map((k) => ({ value: k, label: k })),
            ]}
          />
          <textarea
            spellCheck={false}
            value={payload}
            onChange={(e) => setPayload(e.target.value)}
            rows={22}
          />
          <div className="row-actions">
            <button onClick={run} disabled={busy}>
              {busy ? 'Running…' : 'Run'}
            </button>
            <SaveQueryDialog onSave={save} />
          </div>
          {saved.length > 0 && (
            <>
              <h2 className="section-h">Saved</h2>
              <ul className="result-list">
                {saved.map((s) => (
                  <li key={s.query_id}>
                    <button
                      className="link"
                      onClick={() => setPayload(JSON.stringify(JSON.parse(s.query_payload), null, 2))}
                    >
                      {s.name}
                    </button>
                    {s.description && <span className="muted"> — {s.description}</span>}
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>

        <div>
          <h2 className="section-h">Result</h2>
          {err && <div className="error">{err}</div>}
          {result && (
            <>
              <div className="muted small">
                query_id={result.metadata.query_id} · {result.metadata.execution_ms} ms · returned{' '}
                {result.metadata.returned_records}
                {result.metadata.total_records != null && <> · total {result.metadata.total_records}</>}
              </div>
              <DataTable rows={pageRows} columns={columns} empty="No rows" />
              {result.data.length > PAGE_SIZE && (
                <div className="pagination">
                  <button className="ghost" disabled={page === 0} onClick={() => setPage((p) => p - 1)}>
                    ← Prev
                  </button>
                  <span className="muted">
                    page {page + 1} / {totalPages} · rows {page * PAGE_SIZE + 1}–
                    {Math.min((page + 1) * PAGE_SIZE, result.data.length)} of {result.data.length}
                  </span>
                  <button
                    className="ghost"
                    disabled={page >= totalPages - 1}
                    onClick={() => setPage((p) => p + 1)}
                  >
                    Next →
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </section>
  )
}

// One-off Radix Dialog: window.prompt("Save query as:") + window.prompt("Description?")
// merged into a single clay dialog with two inputs.
function SaveQueryDialog({ onSave }: { onSave: (name: string, description: string) => void | Promise<void> }) {
  const [open, setOpen] = useState(false)
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')

  function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!name.trim()) return
    setOpen(false)
    onSave(name.trim(), description)
  }

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (o) {
          setName('')
          setDescription('')
        }
      }}
    >
      <Dialog.Trigger asChild>
        <button type="button" className="ghost">
          Save
        </button>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="clay-overlay" />
        <Dialog.Content className="clay-dialog" aria-describedby={undefined}>
          <Dialog.Title className="clay-dialog-title">Save query</Dialog.Title>
          <form onSubmit={submit}>
            <label>
              Save query as
              <input autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. corpbond_high_yield" />
            </label>
            <label>
              Description
              <input value={description} onChange={(e) => setDescription(e.target.value)} placeholder="optional" />
            </label>
            <div className="clay-dialog-actions">
              <Dialog.Close asChild>
                <button type="button" className="ghost">
                  Cancel
                </button>
              </Dialog.Close>
              <button type="submit" disabled={!name.trim()}>
                Save
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
