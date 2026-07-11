import { useEffect, useState } from 'react'
import { Badge } from '../components/Badge'
import { DataTable } from '../components/DataTable'
import { feedTypesApi } from '../api/configs'
import type { FeedTypeConfig } from '../api/configs'
import * as uploads from '../api/uploads'
import * as ingestion from '../api/ingestion'
import { ClaySelect, Confirm, PromptDialog } from '../components/ui'
import { toastOk, toastErr } from '../components/toast'

export function UploadsPage() {
  const [list, setList] = useState<uploads.FeedUpload[]>([])
  const [feedTypes, setFeedTypes] = useState<FeedTypeConfig[]>([])
  const [err, setErr] = useState<string | null>(null)
  const [info, setInfo] = useState<string | null>(null)
  const [showForm, setShowForm] = useState(false)
  const [scanning, setScanning] = useState(false)
  const [lastScan, setLastScan] = useState<ingestion.ScanReport | null>(null)

  async function refresh() {
    try {
      setList(await uploads.listUploads({ limit: 100 }))
    } catch (e: any) {
      { const _m = String(e?.response?.data?.error?.message ?? e); setErr(_m); toastErr(_m) }
    }
  }

  useEffect(() => {
    refresh()
    feedTypesApi.list().then(setFeedTypes).catch(() => {})
  }, [])

  async function revertWithReason(feedId: string, reason: string) {
    setErr(null)
    setInfo(null)
    try {
      const r = await uploads.revertFeed(feedId, reason)
      setInfo(`Reverted ${r.records_reverted} record(s)`); toastOk(`Reverted ${r.records_reverted} record(s)`)
      refresh()
    } catch (e: any) {
      { const _m = String(e?.response?.data?.error?.message ?? e); setErr(_m); toastErr(_m) }
    }
  }

  async function lifecycleAction(feedId: string, action: 'validate' | 'load' | 'certify' | 'consume') {
    setErr(null)
    setInfo(null)
    try {
      if (action === 'validate') {
        const r = await uploads.validateFeed(feedId)
        setInfo(`Validation ${r.overall_status}: ${r.summary.error_count} errors / ${r.summary.warning_count} warnings`)
      } else if (action === 'load') {
        const r = await uploads.loadFeed(feedId)
        setInfo(`Loaded ${r.total_rows} rows across ${r.schemas.length} schema(s)`); toastOk(`Loaded ${r.total_rows} rows`)
      } else if (action === 'certify') {
        await uploads.certifyFeed(feedId)
        setInfo('Certified')
      } else {
        await uploads.consumeFeed(feedId)
        setInfo('Consumed')
      }
      refresh()
    } catch (e: any) {
      { const _m = String(e?.response?.data?.error?.message ?? e); setErr(_m); toastErr(_m) }
    }
  }

  async function fetchLatest() {
    setErr(null)
    setInfo(null)
    setScanning(true)
    try {
      const report = await ingestion.scan()
      setLastScan(report)
      const n = report.new.length
      const d = report.skipped_duplicate.length
      const u = report.skipped_unmatched.length
      const e = report.errors.length
      setInfo(`Scan: ${n} new / ${d} duplicate / ${u} unmatched / ${e} error${e === 1 ? '' : 's'}`); toastOk(`Scan: ${n} new / ${d} duplicate`)
      refresh()
    } catch (e: any) {
      { const _m = String(e?.response?.data?.error?.message ?? e); setErr(_m); toastErr(_m) }
    } finally {
      setScanning(false)
    }
  }

  return (
    <section>
      <header className="page-header">
        <h1>Uploads</h1>
        <div className="row-actions">
          <button onClick={fetchLatest} disabled={scanning}>
            {scanning ? 'Scanning…' : 'Fetch latest'}
          </button>
          <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New upload'}</button>
        </div>
      </header>

      {info && <div className="info">{info}</div>}
      {err && <div className="error">{err}</div>}

      {lastScan && <ScanReportPanel report={lastScan} onDismiss={() => setLastScan(null)} />}

      {showForm && (
        <UploadForm
          feedTypes={feedTypes}
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
        />
      )}

      <DataTable
        empty="No uploads yet"
        rows={list}
        columns={[
          { key: 'feed_id', header: 'Feed ID', render: (r) => <code>{r.feed_id.slice(0, 14)}…</code> },
          { key: 'source_system', header: 'Source' },
          { key: 'feed_type', header: 'Feed type' },
          { key: 'source_file_name', header: 'File' },
          { key: 'business_date', header: 'Bus. date' },
          { key: 'uploaded_by', header: 'By' },
          { key: 'status', header: 'Status', render: (r) => <Badge value={r.status} /> },
          {
            key: 'actions',
            header: 'Actions',
            render: (r) => (
              <div className="row-actions">
                {r.status === 'UPLOADED' && (
                  <button onClick={() => lifecycleAction(r.feed_id, 'validate')}>Validate</button>
                )}
                {(r.status === 'VALIDATED' || r.status === 'UPLOADED') && (
                  <button onClick={() => lifecycleAction(r.feed_id, 'load')}>Load</button>
                )}
                {r.status === 'LOADED' && (
                  <button onClick={() => lifecycleAction(r.feed_id, 'certify')}>Certify</button>
                )}
                {(r.status === 'LOADED' || r.status === 'CERTIFIED') && (
                  <button onClick={() => lifecycleAction(r.feed_id, 'consume')}>Consume</button>
                )}
                {(r.status === 'LOADED' || r.status === 'CERTIFIED' || r.status === 'CONSUMED' || r.status === 'RELOADED') && (
                  <PromptDialog
                    trigger={<button className="danger">Revert</button>}
                    title={`Revert feed ${r.feed_id.slice(0, 14)}…`}
                    label="Revert reason (required)"
                    placeholder="why is this feed being reverted?"
                    confirmLabel="Revert"
                    tone="danger"
                    onSubmit={(reason) => revertWithReason(r.feed_id, reason)}
                  />
                )}
                {['UPLOADED', 'VALIDATING', 'VALIDATION_FAILED', 'VALIDATED', 'LOAD_FAILED', 'REVERTED'].includes(r.status) && (
                  <Confirm
                    trigger={<button className="danger">Delete</button>}
                    title="Permanently delete feed?"
                    description={`Permanently delete feed ${r.feed_id.slice(0, 14)}… (${r.source_file_name})? Removes the file, staging rows, and all history. Not reversible.`}
                    confirmLabel="Delete"
                    tone="danger"
                    onConfirm={async () => {
                      try {
                        const d = await uploads.deleteFeed(r.feed_id)
                        toastOk(`Deleted ${d.feed_id.slice(0, 14)}… (was ${d.status_was})`)
                        refresh()
                      } catch (e: any) {
                        toastErr(String(e?.response?.data?.error?.message ?? e))
                      }
                    }}
                  />
                )}
              </div>
            ),
          },
        ]}
      />
    </section>
  )
}

function ScanReportPanel({ report, onDismiss }: { report: ingestion.ScanReport; onDismiss: () => void }) {
  return (
    <div className="scan-report">
      <header>
        <strong>Scan @ {new Date(report.scanned_at).toLocaleTimeString()}</strong>
        <span className="muted">— {report.feeds_scanned} feed configs scanned</span>
        <button className="ghost" onClick={onDismiss}>Dismiss</button>
      </header>
      {report.new.length > 0 && (
        <div className="scan-group">
          <h4>New ({report.new.length})</h4>
          <ul>
            {report.new.map((n) => (
              <li key={n.feed_id}>
                <Badge value="STAGED" tone="good" /> <code>{n.file_name}</code> → {n.feed_type} @ {n.business_date} — <code>{n.feed_id.slice(0, 14)}…</code> ({n.staged_rows} rows)
              </li>
            ))}
          </ul>
        </div>
      )}
      {report.skipped_duplicate.length > 0 && (
        <div className="scan-group">
          <h4>Skipped — duplicate ({report.skipped_duplicate.length})</h4>
          <ul>
            {report.skipped_duplicate.map((s, i) => (
              <li key={i}>
                <Badge value="DUP" tone="mute" /> <code>{s.file_name}</code> — {s.reason}
              </li>
            ))}
          </ul>
        </div>
      )}
      {report.skipped_unmatched.length > 0 && (
        <div className="scan-group">
          <h4>Skipped — filename mismatch ({report.skipped_unmatched.length})</h4>
          <ul>
            {report.skipped_unmatched.map((s, i) => (
              <li key={i}>
                <Badge value="UNMATCHED" tone="warn" /> <code>{s.file_name}</code> — {s.reason}
              </li>
            ))}
          </ul>
        </div>
      )}
      {report.errors.length > 0 && (
        <div className="scan-group">
          <h4>Errors ({report.errors.length})</h4>
          <ul>
            {report.errors.map((e, i) => (
              <li key={i}>
                <Badge value="ERROR" tone="bad" /> <code>{e.file_name}</code> — {e.error}
              </li>
            ))}
          </ul>
        </div>
      )}
      {report.new.length === 0 &&
        report.skipped_duplicate.length === 0 &&
        report.skipped_unmatched.length === 0 &&
        report.errors.length === 0 && (
          <p className="muted">Nothing to ingest — all drop folders are empty.</p>
        )}
    </div>
  )
}

function UploadForm({ feedTypes, onDone }: { feedTypes: FeedTypeConfig[]; onDone: () => void }) {
  const [sourceSystem, setSourceSystem] = useState(feedTypes[0]?.source_system ?? 'NSE')
  const [feedType, setFeedType] = useState(feedTypes[0]?.feed_type ?? 'TRADE')
  const [businessDate, setBusinessDate] = useState(new Date().toISOString().slice(0, 10))
  const [comments, setComments] = useState('')
  const [parentFeedId, setParentFeedId] = useState('')
  const [file, setFile] = useState<File | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [last, setLast] = useState<uploads.UploadResponse | null>(null)

  const active = feedTypes.filter((f) => f.active_flag === 1)

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!file) {
      setErr('file is required')
      return
    }
    setBusy(true)
    setErr(null)
    try {
      const fd = new FormData()
      fd.append('source_system', sourceSystem)
      fd.append('feed_type', feedType)
      fd.append('business_date', businessDate)
      if (comments) fd.append('comments', comments)
      if (parentFeedId) fd.append('parent_feed_id', parentFeedId)
      fd.append('file', file)
      const r = await uploads.uploadFile(fd)
      setLast(r)
      onDone()
    } catch (e: any) {
      { const _m = String(e?.response?.data?.error?.message ?? e); setErr(_m); toastErr(_m) }
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="grid-2">
        <label>
          Source system
          <ClaySelect
            value={sourceSystem}
            onChange={setSourceSystem}
            options={Array.from(new Set(active.map((f) => f.source_system))).map((s) => ({ value: s, label: s }))}
          />
        </label>
        <label>
          Feed type
          <ClaySelect
            value={feedType}
            onChange={setFeedType}
            options={active
              .filter((f) => f.source_system === sourceSystem)
              .map((f) => ({ value: f.feed_type, label: f.feed_type }))}
          />
        </label>
        <label>
          Business date
          <input type="date" value={businessDate} onChange={(e) => setBusinessDate(e.target.value)} />
        </label>
        <label>
          Parent feed (reload only)
          <input value={parentFeedId} onChange={(e) => setParentFeedId(e.target.value)} placeholder="F-…" />
        </label>
        <label className="full">
          Comments
          <input value={comments} onChange={(e) => setComments(e.target.value)} />
        </label>
        <label className="full">
          File (.csv)
          <input type="file" accept=".csv,.tsv,.txt" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
        </label>
      </div>
      {err && <div className="error">{err}</div>}
      {last && (
        <div className="info">
          Uploaded <code>{last.feed.feed_id}</code> — parsed {last.parsed_record_count} record(s).
        </div>
      )}
      <button type="submit" disabled={busy}>
        {busy ? 'Uploading…' : 'Upload'}
      </button>
    </form>
  )
}
