import { useEffect, useMemo, useState } from 'react'
import { Badge } from '../components/Badge'
import { DataTable } from '../components/DataTable'
import { ClaySelect } from '../components/ui'
import * as uploads from '../api/uploads'
import * as v from '../api/validations'

export function ValidationsPage() {
  const [feeds, setFeeds] = useState<uploads.FeedUpload[]>([])
  const [feedId, setFeedId] = useState<string>('')
  const [runs, setRuns] = useState<v.ValidationRun[]>([])
  const [activeRun, setActiveRun] = useState<number | null>(null)
  const [findings, setFindings] = useState<v.Finding[]>([])
  const [total, setTotal] = useState(0)
  const [filter, setFilter] = useState({ severity: '', q: '' })
  const [err, setErr] = useState<string | null>(null)
  const [info, setInfo] = useState<string | null>(null)

  useEffect(() => {
    uploads.listUploads({ limit: 200 }).then(setFeeds).catch((e) => setErr(String(e)))
  }, [])

  useEffect(() => {
    if (!feedId) return
    v.listRuns(feedId).then((r) => {
      setRuns(r)
      if (r.length) setActiveRun(r[0].run_id)
    })
  }, [feedId])

  useEffect(() => {
    if (!activeRun) return
    const params: Record<string, string | number> = { limit: 200 }
    if (filter.severity) params.severity = filter.severity
    if (filter.q) params.q = filter.q
    v.findings(activeRun, params).then((r) => {
      setFindings(r.findings)
      setTotal(r.total)
    })
  }, [activeRun, filter])

  async function run() {
    setErr(null)
    setInfo(null)
    try {
      const r = await v.runValidation(feedId)
      setInfo(`Run ${r.run_id}: ${r.overall_status} in ${r.duration_ms} ms`)
      setRuns(await v.listRuns(feedId))
      setActiveRun(r.run_id)
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  async function exportCsv() {
    if (!activeRun) return
    const blob = await v.exportFindingsCsvUrl(activeRun)
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = `validation-${activeRun}.csv`
    a.click()
    URL.revokeObjectURL(url)
  }

  const summary = useMemo(() => runs.find((r) => r.run_id === activeRun), [runs, activeRun])

  return (
    <section>
      <header className="page-header">
        <h1>Validations</h1>
      </header>

      <div className="controls">
        <label>
          Feed
          <ClaySelect
            value={feedId}
            onChange={setFeedId}
            options={[
              { value: '', label: '— pick a feed —' },
              ...feeds.map((f) => ({
                value: f.feed_id,
                label: `${f.feed_id.slice(0, 14)}… · ${f.source_system}/${f.feed_type} · ${f.business_date} · ${f.status}`,
              })),
            ]}
          />
        </label>
        {feedId && <button onClick={run}>Run validation</button>}
        {info && <div className="info inline">{info}</div>}
        {err && <div className="error inline">{err}</div>}
      </div>

      {runs.length > 0 && (
        <>
          <h2 className="section-h">Runs for this feed</h2>
          <div className="run-tabs">
            {runs.map((r) => (
              <button
                key={r.run_id}
                className={r.run_id === activeRun ? 'tab active' : 'tab'}
                onClick={() => setActiveRun(r.run_id)}
              >
                #{r.run_id} <Badge value={r.overall_status} /> {new Date(r.started_at).toLocaleTimeString()}
              </button>
            ))}
          </div>
        </>
      )}

      {summary && (
        <>
          <div className="cards small">
            <Card label="Total" value={summary.total_records} />
            <Card label="Passed" value={summary.passed_records} tone="good" />
            <Card label="Failed" value={summary.failed_records} tone="bad" />
            <Card label="Warnings" value={summary.warning_records} tone="warn" />
            <Card label="Errors" value={summary.error_count} tone="bad" />
            <Card label="Warns" value={summary.warning_count} tone="warn" />
            <Card label="Duration" value={summary.duration_ms ?? 0} suffix="ms" />
          </div>

          {summary.overall_status === 'FAILED' && (
            <ForceLoadPanel feedId={feedId} runId={activeRun!} onDone={(msg) => setInfo(msg)} />
          )}

          <div className="controls">
            <label>
              Severity
              <ClaySelect
                value={filter.severity}
                onChange={(severity) => setFilter((f) => ({ ...f, severity }))}
                options={[
                  { value: '', label: 'all' },
                  { value: 'ERROR', label: 'ERROR' },
                  { value: 'WARNING', label: 'WARNING' },
                ]}
              />
            </label>
            <label>
              Search message
              <input value={filter.q} onChange={(e) => setFilter((f) => ({ ...f, q: e.target.value }))} placeholder="contains…" />
            </label>
            <button onClick={exportCsv}>Export CSV</button>
            <div className="muted">{total} finding(s) match</div>
          </div>

          <DataTable
            empty="No findings"
            rows={findings}
            columns={[
              { key: 'severity', header: 'Severity', render: (r) => <Badge value={r.severity} /> },
              { key: 'row', header: 'Row', render: (r) => r.source_row_number ?? '' },
              { key: 'schema_id', header: 'Schema', render: (r) => r.schema_id ?? '' },
              { key: 'rule_name', header: 'Rule' },
              { key: 'target_column', header: 'Target col', render: (r) => r.target_column ?? '' },
              { key: 'message', header: 'Message' },
            ]}
          />
        </>
      )}
    </section>
  )
}

function Card({ label, value, tone, suffix }: { label: string; value: number; tone?: string; suffix?: string }) {
  return (
    <div className={`card${tone ? ` tone-${tone}` : ''}`}>
      <div className="card-value">
        {value.toLocaleString()}
        {suffix && <span className="suffix"> {suffix}</span>}
      </div>
      <div className="card-label">{label}</div>
    </div>
  )
}

function ForceLoadPanel({
  feedId,
  runId,
  onDone,
}: {
  feedId: string
  runId: number
  onDone: (msg: string) => void
}) {
  const [groups, setGroups] = useState<v.RuleSummaryRow[]>([])
  const [selected, setSelected] = useState<Set<number>>(new Set())
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  useEffect(() => {
    // Use the DB-side aggregate — accurate regardless of finding count.
    v.ruleSummary(runId).then((r) => setGroups(r.filter((row) => row.severity === 'ERROR')))
  }, [runId])

  const bypassable = groups.filter((g) => g.rule_id !== null)
  const mapping_engine = groups.find((g) => g.rule_id === null)

  function toggle(rid: number) {
    setSelected((prev) => {
      const next = new Set(prev)
      if (next.has(rid)) next.delete(rid)
      else next.add(rid)
      return next
    })
  }

  async function force() {
    setBusy(true)
    setErr(null)
    try {
      const r = await uploads.loadFeed(feedId, Array.from(selected))
      onDone(`Force-loaded ${r.total_rows} rows across ${r.schemas?.length ?? 0} schema(s), bypassing ${selected.size} rule(s).`)
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="force-load">
      <h3>Validation FAILED — force-load options</h3>
      <p className="muted">
        Select the ERROR rules you want to bypass for THIS load only. Every bypassed finding stays on record;
        the rule itself is unchanged. A <code>FORCE_LOAD</code> row is written to <code>FEED_AUDIT</code>.
      </p>
      {mapping_engine && (
        <p className="warn-line">
          ⚠ <strong>{mapping_engine.count}</strong> mapping-engine errors (missing mandatory columns, coerce failures) —
          these <em>cannot</em> be bypassed. Fix the mapping config or the file.
        </p>
      )}
      <div className="rule-group">
        {bypassable.map((g) => (
          <label key={g.rule_id!} className="rule-row">
            <input
              type="checkbox"
              checked={selected.has(g.rule_id!)}
              onChange={() => toggle(g.rule_id!)}
            />
            <code>{g.rule_name}</code>
            <span className="muted">(rule id {g.rule_id})</span>
            <span className="count">{g.count.toLocaleString()} error{g.count === 1 ? '' : 's'}</span>
          </label>
        ))}
        {!bypassable.length && <p className="muted">No bypassable rule errors.</p>}
      </div>
      {err && <div className="error">{err}</div>}
      <div className="row-actions">
        <button onClick={force} disabled={busy || selected.size === 0 || !!mapping_engine}>
          {busy ? 'Loading…' : `Force-load bypassing ${selected.size} rule(s)`}
        </button>
      </div>
    </div>
  )
}
