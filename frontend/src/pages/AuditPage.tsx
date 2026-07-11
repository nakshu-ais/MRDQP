import { useState } from 'react'
import * as audit from '../api/audit'
import { Badge } from '../components/Badge'

export function AuditPage() {
  const [q, setQ] = useState('')
  const [isin, setIsin] = useState('')
  const [instrument, setInstrument] = useState('')
  const [result, setResult] = useState<Awaited<ReturnType<typeof audit.search>> | null>(null)
  const [target, setTarget] = useState<{ schema: string; table: string; key: string } | null>(null)
  const [trace, setTrace] = useState<any[] | null>(null)
  const [err, setErr] = useState<string | null>(null)

  async function runSearch() {
    setErr(null)
    setTrace(null)
    setTarget(null)
    try {
      const r = await audit.search({
        q: q || undefined,
        isin: isin || undefined,
        instrument_id: instrument || undefined,
        limit: 50,
      })
      setResult(r)
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  async function drillDown(target_schema: string, target_table: string, target_record_key: string) {
    setErr(null)
    setTarget({ schema: target_schema, table: target_table, key: target_record_key })
    try {
      const r = await audit.lineageByTarget(target_schema, target_table, target_record_key)
      setTrace(r)
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  return (
    <section>
      <header className="page-header">
        <h1>Audit &amp; Lineage</h1>
      </header>

      <div className="controls">
        <label>
          Free text (feed id / file)
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="F-… or filename" />
        </label>
        <label>
          ISIN contains
          <input value={isin} onChange={(e) => setIsin(e.target.value)} placeholder="INE…" />
        </label>
        <label>
          Instrument / Security
          <input value={instrument} onChange={(e) => setInstrument(e.target.value)} placeholder="e.g. CG2036" />
        </label>
        <button onClick={runSearch}>Search</button>
      </div>

      {err && <div className="error">{err}</div>}

      {result && (
        <div className="audit-grid">
          <div>
            <h2 className="section-h">Feeds ({result.feeds.length})</h2>
            <ul className="result-list">
              {result.feeds.map((f, i) => (
                <li key={i}>
                  <code>{f.feed_id?.slice(0, 14)}…</code> · {f.source_system}/{f.feed_type} ·{' '}
                  <Badge value={f.status} /> · {f.source_file_name}
                </li>
              ))}
            </ul>
          </div>
          <div>
            <h2 className="section-h">Target records ({result.target_records.length})</h2>
            <ul className="result-list">
              {result.target_records.map((t, i) => (
                <li key={i}>
                  <button className="link" onClick={() => drillDown(t.target_schema, t.target_table, t.primary_key_value)}>
                    {t.target_schema}.{t.target_table} <code>{t.primary_key_value}</code>
                  </button>
                  {' '}— {t.business_date}, feed <code>{t.feed_id?.slice(0, 8)}…</code>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}

      {target && trace && (
        <div className="trace">
          <h2 className="section-h">
            Drill-down: {target.schema}.{target.table} <code>{target.key}</code>
          </h2>
          {trace.length === 0 && <div className="muted">No lineage found</div>}
          {trace.map((t, i) => (
            <div className="trace-card" key={i}>
              <div>
                <strong>Feed:</strong> <code>{t.feed.feed_id}</code> · {t.feed.source_file_name} ·{' '}
                <Badge value={t.feed.status} /> · uploaded {new Date(t.feed.upload_timestamp).toLocaleString()} by{' '}
                {t.feed.uploaded_by}
                {t.feed.parent_feed_id && (
                  <>
                    {' · parent '}
                    <code>{t.feed.parent_feed_id}</code>
                  </>
                )}
              </div>
              <div>
                <strong>Source row #</strong> {t.lineage.source_row_number}{' '}
                <strong className="spaced">→ schema_id</strong> {t.lineage.schema_id}
              </div>
              {t.staging_row && (
                <details>
                  <summary>Original CSV row</summary>
                  <pre>{JSON.stringify(t.staging_row, null, 2)}</pre>
                </details>
              )}
              {t.target_record?.target_payload && (
                <details>
                  <summary>Loaded target row</summary>
                  <pre>{JSON.stringify(t.target_record.target_payload, null, 2)}</pre>
                </details>
              )}
              {t.validation_findings && t.validation_findings.length > 0 && (
                <details>
                  <summary>Validation findings ({t.validation_findings.length})</summary>
                  <ul>
                    {t.validation_findings.map((f: any, j: number) => (
                      <li key={j}>
                        <Badge value={f.severity} /> {f.rule_name}: {f.message}
                      </li>
                    ))}
                  </ul>
                </details>
              )}
            </div>
          ))}
        </div>
      )}
    </section>
  )
}
