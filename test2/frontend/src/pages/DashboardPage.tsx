import { useEffect, useState } from 'react'
import { Link } from 'react-router-dom'
import { dashboard, metrics } from '../api/dashboard'

type Stats = Awaited<ReturnType<typeof dashboard>>
type Metrics = Awaited<ReturnType<typeof metrics>>

export function DashboardPage() {
  const [stats, setStats] = useState<Stats | null>(null)
  const [m, setM] = useState<Metrics | null>(null)
  const [err, setErr] = useState<string | null>(null)

  useEffect(() => {
    Promise.all([dashboard(), metrics()])
      .then(([s, x]) => {
        setStats(s)
        setM(x)
      })
      .catch((e) => setErr(String(e?.response?.data?.error?.message ?? e)))
  }, [])

  const isEmpty = !!m && m.feed_uploads === 0 && (!stats || stats.active_feeds_total === 0)

  return (
    <section>
      <header className="page-header">
        <h1>Dashboard</h1>
      </header>
      {err && <div className="error">{err}</div>}
      {isEmpty && <EmptyState />}
      {stats && !isEmpty && (
        <div className="cards">
          <Card label="Uploads today" value={stats.files_uploaded_today} />
          <Card label="Loaded today" value={stats.successful_loads_today} tone="good" />
          <Card label="Failed loads" value={stats.failed_loads_today} tone="bad" />
          <Card label="Reverted today" value={stats.reverted_feeds_today} tone="warn" />
          <Card label="Pending validation" value={stats.pending_validation} tone="warn" />
          <Card label="Records loaded today" value={stats.records_loaded_today} />
          <Card label="Validation errors" value={stats.validation_errors_today} tone="bad" />
          <Card label="Validation warnings" value={stats.validation_warnings_today} tone="warn" />
          <Card label="Active feeds" value={stats.active_feeds_total} tone="good" />
        </div>
      )}
      {m && !isEmpty && (
        <>
          <h2 className="section-h">System metrics</h2>
          <div className="cards">
            <Card label="Feed uploads total" value={m.feed_uploads} />
            <Card label="Staging records" value={m.staging_records} />
            <Card label="Active target records" value={m.target_records_active} tone="good" />
            <Card label="Reverted target records" value={m.target_records_reverted} tone="warn" />
            <Card label="Validation runs" value={m.validation_runs} />
            <Card label="Validation findings" value={m.validation_findings} />
            <Card label="Query audit rows" value={m.query_audit_count} />
            <Card label="Lineage rows" value={m.data_lineage_count} />
          </div>
        </>
      )}
    </section>
  )
}

function EmptyState() {
  return (
    <div className="empty-state">
      <h2>Welcome — no feeds configured yet</h2>
      <p>
        The Market Risk Platform is a data-quality, lineage and query engine for CSV feeds.
        Nothing's set up on your database yet. Onboard your first feed in a few steps:
      </p>
      <ol className="onboard-steps">
        <li>
          <strong>Configure a feed type</strong> — <Link to="/configs">Configurations → Feed types → New feed type</Link>.
          Upload a sample CSV; the app will detect the delimiter and auto-extract the header names.
        </li>
        <li>
          <strong>Declare target schema(s)</strong> — one row per table the feed populates
          (single-schema feed = 1 row; multi-schema fan-out = N rows).
        </li>
        <li>
          <strong>Map source → target columns</strong> in Field mappings. Use "Bulk create from CSV headers"
          to auto-generate N mappings in one click.
        </li>
        <li>
          <strong>Add validation rules</strong> — pick from the built-in types (NOT_NULL, RANGE, REGEX,
          DUPLICATE_PK, RECORD_COUNT_MIN/MAX, CROSS_FIELD).
        </li>
        <li>
          <strong>Grant read permissions</strong> — <Link to="/permissions">Permissions → New grant</Link>.
          ADMINISTRATOR bypasses this check; other roles need explicit grants to query.
        </li>
        <li>
          <strong>Drop files + ingest</strong> — copy CSVs into <code>backend/data/inbox/&lt;source&gt;/&lt;feed_type&gt;/</code>
          and click <Link to="/uploads">Uploads → Fetch latest</Link> to stage them, then Validate → Load.
        </li>
      </ol>
      <p className="muted">
        Prefer scripts? Run <code>scripts/setup-feed.sh path/to/feed.yaml</code> (or <code>.bat</code> on Windows)
        to bootstrap a feed transactionally from a YAML definition — see <code>scripts/README.md</code>.
      </p>
      <div className="empty-actions">
        <Link to="/configs" className="badge tone-info" style={{padding:'8px 16px', fontSize: '0.85rem'}}>
          → Configure your first feed type
        </Link>
      </div>
    </div>
  )
}

function Card({ label, value, tone }: { label: string; value: number; tone?: 'good' | 'bad' | 'warn' }) {
  return (
    <div className={`card${tone ? ` tone-${tone}` : ''}`}>
      <div className="card-value">{value.toLocaleString()}</div>
      <div className="card-label">{label}</div>
    </div>
  )
}
