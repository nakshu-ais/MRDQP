import { useEffect, useState } from 'react'
import { Badge } from '../components/Badge'
import { Confirm } from '../components/ui'
import { toastOk } from '../components/toast'
import * as db from '../api/dbOverview'
import * as staging from '../api/staging'

export function DbOverviewPage() {
  const [data, setData] = useState<db.OverviewResponse | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [expanded, setExpanded] = useState<Set<number>>(new Set())

  useEffect(() => {
    db.getDbOverview()
      .then(setData)
      .catch((e) => setErr(String(e?.response?.data?.error?.message ?? e)))
  }, [])

  function toggle(id: number) {
    setExpanded((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  return (
    <section>
      <header className="page-header">
        <h1>Database overview</h1>
        <button className="ghost" onClick={() => db.getDbOverview().then(setData)}>Refresh</button>
      </header>

      {err && <div className="error">{err}</div>}
      {!data && !err && <div className="muted">Loading…</div>}

      {data && (
        <>
          <div className="cards small">
            <Card label="Schemas" value={data.totals.schema_count} />
            <Card label="Tables" value={data.totals.table_count} />
            <Card label="Active rows" value={data.totals.active_target_rows} tone="good" />
            <Card label="Reverted rows" value={data.totals.reverted_target_rows} tone="warn" />
            <Card label="Lineage rows" value={data.totals.lineage_rows} />
            <Card label="Staging rows" value={data.totals.staging_rows} />
          </div>

          {data.schemas.length === 0 && (
            <p className="muted" style={{ marginTop: 16 }}>
              No target schemas configured yet. Go to <strong>Configurations → Target schemas</strong> to define one.
            </p>
          )}

          {data.schemas.map((s) => (
            <div key={s.target_schema} className="schema-block">
              <h2 className="schema-title">
                <span className="schema-name">{s.target_schema}</span>
                <span className="muted"> · {s.tables.length} table(s)</span>
              </h2>

              {s.tables.map((t) => (
                <div key={t.schema_id} className={`table-block${expanded.has(t.schema_id) ? ' expanded' : ''}${t.is_staging ? ' staging' : ''}`}>
                  <div className="table-header" onClick={() => toggle(t.schema_id)}>
                    <div className="table-name">
                      <code>{s.target_schema}.{t.target_table}</code>
                      {t.is_staging === 1 && <Badge value="STAGING" tone="warn" />}
                      {t.active_flag === 0 && <Badge value="INACTIVE" tone="mute" />}
                    </div>
                    <div className="table-meta">
                      <span className="muted">from {t.source_system}/{t.feed_type}</span>
                      <span>{t.active_rows.toLocaleString()} active</span>
                      {t.reverted_rows > 0 && (
                        <span className="muted">{t.reverted_rows.toLocaleString()} reverted</span>
                      )}
                      <span className="muted">{t.columns.length} col{t.columns.length === 1 ? '' : 's'}</span>
                      {t.is_staging === 1 && (
                        <div className="row-actions" onClick={(e) => e.stopPropagation()}>
                          <Confirm
                            trigger={<button>Promote</button>}
                            title="Promote to production?"
                            description={`Promote ${s.target_schema}.${t.target_table} to production? Existing data stays; future loads treat it as a normal schema.`}
                            confirmLabel="Promote"
                            onConfirm={async () => {
                              const r = await staging.promoteSchema(t.schema_id)
                              toastOk(`Promoted. ${r.rows_kept} row(s) kept.`)
                              db.getDbOverview().then(setData)
                            }}
                          />
                          <Confirm
                            trigger={<button className="danger">Drop</button>}
                            title="Drop staging schema?"
                            description={`Drop staging schema ${s.target_schema}.${t.target_table}? This DELETES ALL DATA + lineage + view for this schema. Not reversible.`}
                            confirmLabel="Drop"
                            tone="danger"
                            onConfirm={async () => {
                              const r = await staging.dropStaging(t.schema_id)
                              toastOk(`Dropped. ${r.target_rows_deleted} target rows + ${r.lineage_rows_deleted} lineage rows deleted; view "${r.view_dropped}" removed.`)
                              db.getDbOverview().then(setData)
                            }}
                          />
                        </div>
                      )}
                      <span className="chevron">{expanded.has(t.schema_id) ? '▼' : '▶'}</span>
                    </div>
                  </div>

                  {expanded.has(t.schema_id) && (
                    <div className="table-detail">
                      <div className="detail-row">
                        <div className="detail-label">SQL view</div>
                        <code>{t.view_name}</code>
                        <span className="muted">
                          — query via <code>POST /api/data/query</code> with <code>{`{"table":"${t.target_table}"}`}</code>
                        </span>
                      </div>

                      <div className="detail-row">
                        <div className="detail-label">Primary key</div>
                        {t.primary_key.length ? (
                          <code>({t.primary_key.join(', ')})</code>
                        ) : (
                          <span className="muted">none defined</span>
                        )}
                      </div>

                      {t.candidate_keys.length > 0 && (
                        <div className="detail-row">
                          <div className="detail-label">Candidate keys</div>
                          <div>
                            {t.candidate_keys.map((k) => (
                              <div key={k.name}>
                                <code>{k.name}</code>: <code>({k.columns.join(', ')})</code>
                              </div>
                            ))}
                          </div>
                        </div>
                      )}

                      <div className="detail-row">
                        <div className="detail-label">Columns</div>
                        <table className="data-table col-table">
                          <thead>
                            <tr>
                              <th>Column</th>
                              <th>Type</th>
                              <th>Nullable</th>
                              <th>Source column</th>
                              <th>Transform</th>
                            </tr>
                          </thead>
                          <tbody>
                            {t.columns.map((c) => (
                              <tr key={c.name}>
                                <td><code>{c.name}</code></td>
                                <td><code>{c.data_type}</code></td>
                                <td>{c.mandatory ? <Badge value="NO" tone="bad" /> : <Badge value="YES" tone="mute" />}</td>
                                <td><code>{c.source_column}</code></td>
                                <td>{c.transformation_rule ? <code>{c.transformation_rule}</code> : <span className="muted">—</span>}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </div>
                  )}
                </div>
              ))}
            </div>
          ))}
        </>
      )}
    </section>
  )
}

function Card({ label, value, tone }: { label: string; value: number; tone?: string }) {
  return (
    <div className={`card${tone ? ` tone-${tone}` : ''}`}>
      <div className="card-value">{value.toLocaleString()}</div>
      <div className="card-label">{label}</div>
    </div>
  )
}
