import { useEffect, useState } from 'react'
import { Badge } from '../components/Badge'
import { DataTable } from '../components/DataTable'
import {
  feedTypesApi,
  fieldMappingsApi,
  keyMappingsApi,
  targetSchemasApi,
  validationRulesApi,
} from '../api/configs'
import type {
  FeedTypeConfig,
  FieldMappingConfig,
  KeyMappingConfig,
  TargetSchemaConfig,
  ValidationRuleConfig,
} from '../api/configs'
import { inspectCsv } from '../api/inspect'
import { ClaySelect, Confirm } from '../components/ui'
import { toastOk, toastErr } from '../components/toast'
import type { InspectResponse } from '../api/inspect'

const DATA_TYPE_OPTIONS = ['STRING', 'DECIMAL', 'INTEGER', 'DATE', 'DATETIME', 'BOOLEAN'].map((v) => ({
  value: v,
  label: v,
}))

const TABS = [
  { id: 'feed-types', label: 'Feed types' },
  { id: 'target-schemas', label: 'Target schemas' },
  { id: 'field-mappings', label: 'Field mappings' },
  { id: 'key-mappings', label: 'Keys' },
  { id: 'validation-rules', label: 'Validation rules' },
] as const

type TabId = (typeof TABS)[number]['id']

export function ConfigsPage() {
  const [tab, setTab] = useState<TabId>('feed-types')
  return (
    <section>
      <header className="page-header">
        <h1>Configurations</h1>
      </header>
      <div className="run-tabs">
        {TABS.map((t) => (
          <button key={t.id} className={t.id === tab ? 'tab active' : 'tab'} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {tab === 'feed-types' && <FeedTypesTab />}
      {tab === 'target-schemas' && <TargetSchemasTab />}
      {tab === 'field-mappings' && <FieldMappingsTab />}
      {tab === 'key-mappings' && <KeyMappingsTab />}
      {tab === 'validation-rules' && <ValidationRulesTab />}
    </section>
  )
}

// ================================================================
// Feed types tab — with CSV inspector integrated
// ================================================================
function FeedTypesTab() {
  const [rows, setRows] = useState<FeedTypeConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  async function refresh() {
    try {
      setRows(await feedTypesApi.list())
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }
  useEffect(() => {
    refresh()
  }, [])

  return (
    <>
      <div className="controls">
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New feed type'}</button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {showForm && (
        <NewFeedTypeForm
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}
      <DataTable
        rows={rows}
        empty="No feed types configured"
        columns={[
          { key: 'source_system', header: 'Source' },
          { key: 'feed_type', header: 'Feed type' },
          { key: 'file_format', header: 'Format' },
          { key: 'duplicate_load_mode', header: 'Dup. mode' },
          { key: 'naming_pattern', header: 'Naming pattern' },
          {
            key: 'drop_folder_path',
            header: 'Drop folder',
            render: (r) => (r.drop_folder_path ? <code>{r.drop_folder_path}</code> : <span className="muted">—</span>),
          },
          {
            key: 'auto_ingest_mode',
            header: 'Ingest mode',
            render: (r) => <Badge value={r.auto_ingest_mode} tone={r.auto_ingest_mode === 'STAGE_ONLY' ? 'mute' : 'info'} />,
          },
          { key: 'retention_days', header: 'Retention' },
          {
            key: 'active_flag',
            header: 'Active',
            render: (r) => <Badge value={r.active_flag ? 'ok' : 'REVERTED'}>{r.active_flag ? 'yes' : 'no'}</Badge>,
          },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <Confirm
                trigger={<button className="danger">Deactivate</button>}
                title="Deactivate feed type?"
                description={`Deactivate ${r.source_system}/${r.feed_type}?`}
                confirmLabel="Deactivate"
                tone="danger"
                onConfirm={async () => {
                  await feedTypesApi.deactivate(r.feed_config_id)
                  refresh()
                }}
              />
            ),
          },
        ]}
      />
    </>
  )
}

function NewFeedTypeForm({ onDone, onError }: { onDone: () => void; onError: (s: string | null) => void }) {
  const [body, setBody] = useState({
    source_system: '',
    feed_type: '',
    file_format: 'CSV',
    duplicate_load_mode: 'STRICT',
    naming_pattern: '',
    retention_days: 90,
    active_flag: true,
    drop_folder_path: '',
    auto_ingest_mode: 'STAGE_ONLY',
    delimiter: '',
  })
  const [inspect, setInspect] = useState<InspectResponse | null>(null)
  const [busy, setBusy] = useState(false)

  async function onFile(e: React.ChangeEvent<HTMLInputElement>) {
    const f = e.target.files?.[0]
    if (!f) return
    onError(null)
    try {
      const r = await inspectCsv(f)
      setInspect(r)
      // Pre-fill delimiter based on detected value
      const d = r.detected_delimiter === 'TAB' ? '\t' : r.detected_delimiter === 'PIPE' ? '|' : r.detected_delimiter === 'SEMICOLON' ? ';' : ','
      const fmt = r.detected_delimiter === 'TAB' ? 'TSV' : r.detected_delimiter === 'PIPE' ? 'PIPE' : 'CSV'
      setBody((b) => ({ ...b, delimiter: d, file_format: fmt }))
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    }
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    setBusy(true)
    onError(null)
    try {
      await feedTypesApi.create({ ...body, delimiter: body.delimiter || null } as any)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="inspect-block">
        <label>
          <strong>Sample CSV to inspect (optional)</strong> — extract headers + detect delimiter without saving anything
          <input type="file" accept=".csv,.tsv,.txt" onChange={onFile} />
        </label>
        {inspect && (
          <div className="inspect-result">
            <div className="muted">
              <code>{inspect.file_name}</code> · {inspect.total_data_rows} data rows · detected {inspect.detected_delimiter} · {inspect.headers.length} columns
            </div>
            <div className="inspect-headers">
              {inspect.headers.map((h) => (
                <code key={h}>{h}</code>
              ))}
            </div>
            <div className="muted small">
              ↑ these headers become available as <em>source_column</em> values when you add Field Mappings for this feed
            </div>
          </div>
        )}
      </div>

      <div className="grid-2">
        <label>
          Source system
          <input value={body.source_system} onChange={(e) => setBody({ ...body, source_system: e.target.value })} placeholder="e.g. BSE" required />
        </label>
        <label>
          Feed type
          <input value={body.feed_type} onChange={(e) => setBody({ ...body, feed_type: e.target.value })} placeholder="e.g. EQUITY" required />
        </label>
        <label>
          File format
          <ClaySelect
            value={body.file_format}
            onChange={(v) => setBody({ ...body, file_format: v })}
            options={['CSV', 'TSV', 'PIPE', 'XLSX'].map((v) => ({ value: v, label: v }))}
          />
        </label>
        <label>
          Duplicate mode
          <ClaySelect
            value={body.duplicate_load_mode}
            onChange={(v) => setBody({ ...body, duplicate_load_mode: v })}
            options={['STRICT', 'FLEXIBLE'].map((v) => ({ value: v, label: v }))}
          />
        </label>
        <label className="full">
          Naming pattern <span className="muted">(use <code>{'{DDMMYYYY}'}</code> where the date appears)</span>
          <input value={body.naming_pattern} onChange={(e) => setBody({ ...body, naming_pattern: e.target.value })} placeholder="bse_eq_{DDMMYYYY}.csv" />
        </label>
        <label className="full">
          Drop folder (relative to backend cwd — inside container this is under <code>/app/data/</code>)
          <input value={body.drop_folder_path} onChange={(e) => setBody({ ...body, drop_folder_path: e.target.value })} placeholder="data/inbox/BSE/EQUITY" />
        </label>
        <label>
          Auto-ingest mode
          <ClaySelect
            value={body.auto_ingest_mode}
            onChange={(v) => setBody({ ...body, auto_ingest_mode: v })}
            options={['STAGE_ONLY', 'AUTO_VALIDATE', 'AUTO_LOAD'].map((v) => ({ value: v, label: v }))}
          />
        </label>
        <label>
          Retention (days)
          <input type="number" value={body.retention_days} onChange={(e) => setBody({ ...body, retention_days: parseInt(e.target.value || '90') })} />
        </label>
      </div>
      <button type="submit" disabled={busy}>
        {busy ? 'Saving…' : 'Save feed type'}
      </button>
    </form>
  )
}

// ================================================================
// Target schemas tab — with create form
// ================================================================
function TargetSchemasTab() {
  const [rows, setRows] = useState<TargetSchemaConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [feedTypes, setFeedTypes] = useState<FeedTypeConfig[]>([])
  const [err, setErr] = useState<string | null>(null)

  async function refresh() {
    setRows(await targetSchemasApi.list())
  }
  useEffect(() => {
    refresh().catch((e) => setErr(String(e)))
    feedTypesApi.list().then(setFeedTypes).catch(() => {})
  }, [])

  return (
    <>
      <div className="controls">
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New target schema'}</button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {showForm && (
        <TargetSchemaForm
          feedTypes={feedTypes}
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}
      <DataTable
        rows={rows}
        empty="No target schemas configured"
        columns={[
          { key: 'schema_id', header: 'ID' },
          { key: 'source_system', header: 'Source' },
          { key: 'feed_type', header: 'Feed type' },
          { key: 'target_schema', header: 'Schema' },
          { key: 'target_table', header: 'Table' },
          { key: 'load_sequence', header: 'Seq' },
          { key: 'effective_date', header: 'Effective' },
          { key: 'active_flag', header: 'Active', render: (r) => (r.active_flag ? 'yes' : 'no') },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <Confirm
                trigger={<button className="danger">Deactivate</button>}
                title="Deactivate target schema?"
                description={`Deactivate schema ${r.target_schema}.${r.target_table}?`}
                confirmLabel="Deactivate"
                tone="danger"
                onConfirm={async () => {
                  await targetSchemasApi.deactivate(r.schema_id)
                  refresh()
                }}
              />
            ),
          },
        ]}
      />
    </>
  )
}

function TargetSchemaForm({
  feedTypes,
  onDone,
  onError,
}: {
  feedTypes: FeedTypeConfig[]
  onDone: () => void
  onError: (s: string | null) => void
}) {
  const [body, setBody] = useState({
    source_system: feedTypes[0]?.source_system ?? '',
    feed_type: feedTypes[0]?.feed_type ?? '',
    target_schema: '',
    target_table: '',
    load_sequence: 1,
    effective_date: new Date().toISOString().slice(0, 10),
    active_flag: true,
    is_staging: false,
  })
  const [busy, setBusy] = useState(false)

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    setBusy(true)
    onError(null)
    try {
      await targetSchemasApi.create(body as any)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  const active = feedTypes.filter((f) => f.active_flag === 1)
  return (
    <form className="upload-form" onSubmit={submit}>
      <p className="muted small">
        Each target schema is one table this feed populates. A single feed can populate multiple schemas — add one row per target table
        (multi-schema fan-out, spec §6.3).
      </p>
      <div className="grid-2">
        <label>
          Source system + Feed type
          <ClaySelect
            value={`${body.source_system}|${body.feed_type}`}
            onChange={(v) => {
              const [s, f] = v.split('|')
              setBody({ ...body, source_system: s, feed_type: f })
            }}
            options={active.map((f) => ({
              value: `${f.source_system}|${f.feed_type}`,
              label: `${f.source_system} / ${f.feed_type}`,
            }))}
          />
        </label>
        <label>
          Load sequence
          <input type="number" value={body.load_sequence} onChange={(e) => setBody({ ...body, load_sequence: parseInt(e.target.value || '1') })} />
        </label>
        <label>
          Target schema (logical namespace)
          <input value={body.target_schema} onChange={(e) => setBody({ ...body, target_schema: e.target.value })} placeholder="RISK_SCHEMA" required />
        </label>
        <label>
          Target table
          <input value={body.target_table} onChange={(e) => setBody({ ...body, target_table: e.target.value })} placeholder="EQUITY_TRADES" required />
        </label>
        <label>
          Effective date
          <input type="date" value={body.effective_date} onChange={(e) => setBody({ ...body, effective_date: e.target.value })} />
        </label>
        <label className="inline-check">
          <input type="checkbox" checked={body.is_staging} onChange={(e) => setBody({ ...body, is_staging: e.target.checked })} />
          <span>
            <strong>Load into staging first</strong> — mark this schema as test-only.
            Loads still populate it, but a <em>Promote</em> button appears on the DB Overview page.
            Drop erases all data.
          </span>
        </label>
      </div>
      <button type="submit" disabled={busy}>
        {busy ? 'Saving…' : 'Save target schema'}
      </button>
    </form>
  )
}

// ================================================================
// Field mappings tab — with create form
// ================================================================
function FieldMappingsTab() {
  const [rows, setRows] = useState<FieldMappingConfig[]>([])
  const [schemas, setSchemas] = useState<TargetSchemaConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  async function refresh() {
    setRows(await fieldMappingsApi.list())
  }
  useEffect(() => {
    refresh().catch((e) => setErr(String(e)))
    targetSchemasApi.list().then(setSchemas).catch(() => {})
  }, [])

  return (
    <>
      <div className="controls">
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New field mapping'}</button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {showForm && (
        <FieldMappingForm
          schemas={schemas}
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}
      <DataTable
        rows={rows}
        empty="No field mappings configured"
        columns={[
          { key: 'mapping_id', header: 'ID' },
          { key: 'schema_id', header: 'Schema' },
          { key: 'source_column', header: 'Source' },
          { key: 'target_column', header: 'Target' },
          { key: 'data_type', header: 'Type' },
          { key: 'mandatory_flag', header: 'Required', render: (r) => (r.mandatory_flag ? 'yes' : '') },
          { key: 'transformation_rule', header: 'Transform' },
          { key: 'active_flag', header: 'Active', render: (r) => (r.active_flag ? 'yes' : 'no') },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <Confirm
                trigger={<button className="danger">Deactivate</button>}
                title="Deactivate field mapping?"
                description={`Deactivate mapping ${r.source_column} → ${r.target_column}?`}
                confirmLabel="Deactivate"
                tone="danger"
                onConfirm={async () => {
                  await fieldMappingsApi.deactivate(r.mapping_id)
                  refresh()
                }}
              />
            ),
          },
        ]}
      />
    </>
  )
}

function FieldMappingForm({
  schemas,
  onDone,
  onError,
}: {
  schemas: TargetSchemaConfig[]
  onDone: () => void
  onError: (s: string | null) => void
}) {
  const [schemaId, setSchemaId] = useState<number | ''>(schemas[0]?.schema_id ?? '')
  const [inspect, setInspect] = useState<InspectResponse | null>(null)
  const [drafts, setDrafts] = useState<DraftMapping[]>([])
  const [busy, setBusy] = useState(false)

  // Single-row form
  const [singleForm, setSingleForm] = useState({
    source_column: '',
    target_column: '',
    data_type: 'STRING',
    mandatory_flag: false,
    default_value: '',
    transformation_rule: '',
    effective_date: new Date().toISOString().slice(0, 10),
    mapping_version: 1,
    mapping_group: 'default',
    active_flag: true,
  })

  const activeSchemas = schemas.filter((s) => s.active_flag === 1)
  const selectedSchema = activeSchemas.find((s) => s.schema_id === schemaId)

  async function onFile(e: React.ChangeEvent<HTMLInputElement>) {
    const f = e.target.files?.[0]
    if (!f) return
    onError(null)
    try {
      const r = await inspectCsv(f)
      setInspect(r)
      // Build an editable draft per detected header, guessing the type from the
      // first sample value. Everything is user-editable before saving.
      setDrafts(
        r.headers.map((h, i) => ({
          include: true,
          source_column: h,
          target_column: normalizeColumn(h),
          data_type: guessType(r.sample_rows[0]?.[i] ?? ''),
          mandatory: false,
          transformation: '',
          sample: r.sample_rows[0]?.[i] ?? '',
        })),
      )
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    }
  }

  function patchDraft(i: number, patch: Partial<DraftMapping>) {
    setDrafts((prev) => prev.map((d, idx) => (idx === i ? { ...d, ...patch } : d)))
  }

  async function saveDrafts() {
    if (!selectedSchema) return
    const included = drafts.filter((d) => d.include)
    if (included.length === 0) return
    setBusy(true)
    onError(null)
    let ok = 0
    const failures: string[] = []
    for (const d of included) {
      try {
        await fieldMappingsApi.create({
          source_system: selectedSchema.source_system,
          feed_type: selectedSchema.feed_type,
          schema_id: selectedSchema.schema_id,
          mapping_group: 'default',
          source_column: d.source_column,
          target_column: d.target_column,
          data_type: d.data_type,
          mandatory_flag: d.mandatory,
          transformation_rule: d.transformation || null,
          effective_date: new Date().toISOString().slice(0, 10),
          mapping_version: 1,
          active_flag: true,
        } as any)
        ok++
      } catch (e: any) {
        failures.push(`${d.source_column}: ${String(e?.response?.data?.error?.message ?? e)}`)
      }
    }
    setBusy(false)
    if (failures.length) {
      onError(`${ok} saved, ${failures.length} failed — ${failures[0]}${failures.length > 1 ? ` (+${failures.length - 1} more)` : ''}`)
      toastErr(`${failures.length} mapping(s) failed`)
    } else {
      toastOk(`${ok} mapping(s) saved`)
      onDone()
    }
  }

  async function singleCreate(e: React.FormEvent) {
    e.preventDefault()
    if (!selectedSchema) return
    setBusy(true)
    onError(null)
    try {
      await fieldMappingsApi.create({
        source_system: selectedSchema.source_system,
        feed_type: selectedSchema.feed_type,
        schema_id: selectedSchema.schema_id,
        mapping_group: singleForm.mapping_group,
        source_column: singleForm.source_column,
        target_column: singleForm.target_column,
        data_type: singleForm.data_type,
        mandatory_flag: singleForm.mandatory_flag,
        default_value: singleForm.default_value || null,
        transformation_rule: singleForm.transformation_rule || null,
        effective_date: singleForm.effective_date,
        mapping_version: singleForm.mapping_version,
        active_flag: true,
      } as any)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={singleCreate}>
      <label>
        Target schema
        <ClaySelect
          value={schemaId === '' ? '' : String(schemaId)}
          onChange={(v) => setSchemaId(parseInt(v))}
          options={activeSchemas.map((s) => ({
            value: String(s.schema_id),
            label: `#${s.schema_id} · ${s.source_system}/${s.feed_type} → ${s.target_schema}.${s.target_table}`,
          }))}
        />
      </label>

      <div className="inspect-block">
        <label>
          <strong>Bulk create from CSV</strong> — pick a sample file, then review + edit every mapping before saving
          <input type="file" accept=".csv,.tsv,.txt" onChange={onFile} />
        </label>
        {inspect && drafts.length > 0 && (
          <div className="inspect-result">
            <div className="muted">
              {inspect.headers.length} columns from <code>{inspect.file_name}</code> — types guessed from the first data row.
              Edit anything below; nothing is saved until you click Save.
            </div>
            <div className="table-wrap">
              <table className="data-table col-table mapping-preview">
                <thead>
                  <tr>
                    <th></th>
                    <th>Source column</th>
                    <th>Sample</th>
                    <th>Target column</th>
                    <th>Type</th>
                    <th>Mandatory</th>
                    <th>Transformation</th>
                  </tr>
                </thead>
                <tbody>
                  {drafts.map((d, i) => (
                    <tr key={d.source_column} className={d.include ? '' : 'excluded'}>
                      <td>
                        <input type="checkbox" checked={d.include} onChange={(e) => patchDraft(i, { include: e.target.checked })} />
                      </td>
                      <td><code>{d.source_column}</code></td>
                      <td className="muted">{d.sample.slice(0, 22)}</td>
                      <td>
                        <input value={d.target_column} disabled={!d.include} onChange={(e) => patchDraft(i, { target_column: e.target.value })} />
                      </td>
                      <td>
                        <ClaySelect
                          value={d.data_type}
                          disabled={!d.include}
                          onChange={(v) => patchDraft(i, { data_type: v })}
                          options={DATA_TYPE_OPTIONS}
                        />
                      </td>
                      <td>
                        <input type="checkbox" checked={d.mandatory} disabled={!d.include} onChange={(e) => patchDraft(i, { mandatory: e.target.checked })} />
                      </td>
                      <td>
                        <input
                          value={d.transformation}
                          disabled={!d.include}
                          placeholder='{"op":"TRIM"}'
                          onChange={(e) => patchDraft(i, { transformation: e.target.value })}
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div className="row-actions" style={{ marginTop: 10 }}>
              <button type="button" disabled={busy || drafts.every((d) => !d.include)} onClick={saveDrafts}>
                {busy ? 'Saving…' : `Save ${drafts.filter((d) => d.include).length} mapping(s)`}
              </button>
              <button type="button" className="ghost" onClick={() => { setInspect(null); setDrafts([]) }}>
                Discard
              </button>
            </div>
          </div>
        )}
      </div>

      <p className="muted small">Or add a single mapping manually:</p>
      <div className="grid-2">
        <label>
          Source column
          <input value={singleForm.source_column} onChange={(e) => setSingleForm({ ...singleForm, source_column: e.target.value })} />
        </label>
        <label>
          Target column
          <input value={singleForm.target_column} onChange={(e) => setSingleForm({ ...singleForm, target_column: e.target.value })} />
        </label>
        <label>
          Data type
          <ClaySelect
            value={singleForm.data_type}
            onChange={(v) => setSingleForm({ ...singleForm, data_type: v })}
            options={DATA_TYPE_OPTIONS}
          />
        </label>
        <label>
          Transformation (optional)
          <input value={singleForm.transformation_rule} onChange={(e) => setSingleForm({ ...singleForm, transformation_rule: e.target.value })} placeholder="TRIM / UPPER / LOWER / DATE_FORMAT:%d-%b-%y / CUSTOM:name" />
        </label>
        <label className="inline-check">
          <input type="checkbox" checked={singleForm.mandatory_flag} onChange={(e) => setSingleForm({ ...singleForm, mandatory_flag: e.target.checked })} />
          Mandatory (fail load if null)
        </label>
      </div>
      <button type="submit" disabled={busy}>
        {busy ? 'Saving…' : 'Save single mapping'}
      </button>
    </form>
  )
}

type DraftMapping = {
  include: boolean
  source_column: string
  target_column: string
  data_type: string
  mandatory: boolean
  transformation: string
  sample: string
}

function normalizeColumn(src: string): string {
  return src
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '')
    .replace(/^([0-9])/, 'col_$1')
}

/// Guess a data type from one sample value — user can always override.
function guessType(sample: string): string {
  const s = sample.trim()
  if (!s) return 'STRING'
  if (/^-?\d+$/.test(s)) return 'INTEGER'
  if (/^-?\d*\.\d+$/.test(s)) return 'DECIMAL'
  if (/^\d{1,2}\/\d{1,2}\/\d{4}\s+\d/.test(s)) return 'DATE' // datetime-stamped date col
  if (/^\d{4}-\d{2}-\d{2}$/.test(s) || /^\d{1,2}[-/][A-Za-z]{3}[-/]\d{2,4}$/.test(s)) return 'DATE'
  if (/^(true|false|yes|no)$/i.test(s)) return 'BOOLEAN'
  return 'STRING'
}

// ================================================================
// Keys tab — with create form
// ================================================================
function KeyMappingsTab() {
  const [rows, setRows] = useState<KeyMappingConfig[]>([])
  const [schemas, setSchemas] = useState<TargetSchemaConfig[]>([])
  const [mappings, setMappings] = useState<FieldMappingConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  async function refresh() {
    setRows(await keyMappingsApi.list())
  }
  useEffect(() => {
    refresh().catch((e) => setErr(String(e)))
    targetSchemasApi.list().then(setSchemas).catch(() => {})
    fieldMappingsApi.list().then(setMappings).catch(() => {})
  }, [])

  return (
    <>
      <div className="controls">
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New key'}</button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {showForm && (
        <KeyForm
          schemas={schemas}
          mappings={mappings}
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}
      <DataTable
        rows={rows}
        empty="No keys configured"
        columns={[
          { key: 'key_mapping_id', header: 'ID' },
          { key: 'schema_id', header: 'Schema' },
          { key: 'key_type', header: 'Type', render: (r) => <Badge value={r.key_type} tone={r.key_type === 'PRIMARY' ? 'good' : 'info'} /> },
          { key: 'key_name', header: 'Name' },
          { key: 'column_name', header: 'Column' },
          { key: 'key_sequence', header: 'Seq' },
          { key: 'active_flag', header: 'Active', render: (r) => (r.active_flag ? 'yes' : 'no') },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <Confirm
                trigger={<button className="danger">Deactivate</button>}
                title="Deactivate key?"
                description={`Deactivate key ${r.key_name} (${r.column_name})?`}
                confirmLabel="Deactivate"
                tone="danger"
                onConfirm={async () => {
                  await keyMappingsApi.deactivate(r.key_mapping_id)
                  refresh()
                }}
              />
            ),
          },
        ]}
      />
    </>
  )
}

function KeyForm({
  schemas,
  mappings,
  onDone,
  onError,
}: {
  schemas: TargetSchemaConfig[]
  mappings: FieldMappingConfig[]
  onDone: () => void
  onError: (s: string | null) => void
}) {
  const [body, setBody] = useState({
    schema_id: schemas[0]?.schema_id ?? 0,
    key_type: 'PRIMARY',
    key_name: '',
    column_name: '',
    key_sequence: 1,
    effective_date: new Date().toISOString().slice(0, 10),
    active_flag: true,
  })
  const [busy, setBusy] = useState(false)

  const availableColumns = mappings
    .filter((m) => m.schema_id === body.schema_id && m.active_flag === 1)
    .map((m) => m.target_column)

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    setBusy(true)
    onError(null)
    try {
      await keyMappingsApi.create(body as any)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={submit}>
      <p className="muted small">
        Primary keys enforce record uniqueness at load. Candidate keys are additional business-uniqueness checks.
        Composite keys: add one row per column, all with the same <code>key_name</code>, incrementing <code>key_sequence</code>.
      </p>
      <div className="grid-2">
        <label>
          Target schema
          <ClaySelect
            value={String(body.schema_id)}
            onChange={(v) => setBody({ ...body, schema_id: parseInt(v) })}
            options={schemas
              .filter((s) => s.active_flag === 1)
              .map((s) => ({
                value: String(s.schema_id),
                label: `#${s.schema_id} · ${s.target_schema}.${s.target_table}`,
              }))}
          />
        </label>
        <label>
          Key type
          <ClaySelect
            value={body.key_type}
            onChange={(v) => setBody({ ...body, key_type: v })}
            options={['PRIMARY', 'CANDIDATE'].map((v) => ({ value: v, label: v }))}
          />
        </label>
        <label>
          Key name
          <input value={body.key_name} onChange={(e) => setBody({ ...body, key_name: e.target.value })} placeholder="pk_equity_trades" required />
        </label>
        <label>
          Column
          {availableColumns.length ? (
            <ClaySelect
              value={body.column_name}
              onChange={(v) => setBody({ ...body, column_name: v })}
              options={[
                { value: '', label: '— pick a column —' },
                ...availableColumns.map((c) => ({ value: c, label: c })),
              ]}
            />
          ) : (
            <input value={body.column_name} onChange={(e) => setBody({ ...body, column_name: e.target.value })} placeholder="add field mappings first" />
          )}
        </label>
        <label>
          Sequence (for composite keys, 1-based)
          <input type="number" value={body.key_sequence} onChange={(e) => setBody({ ...body, key_sequence: parseInt(e.target.value || '1') })} />
        </label>
      </div>
      <button type="submit" disabled={busy || (availableColumns.length > 0 && !body.column_name)}>
        {busy ? 'Saving…' : 'Save key'}
      </button>
    </form>
  )
}

// ================================================================
// Validation rules tab — with create form
// ================================================================
function ValidationRulesTab() {
  const [rows, setRows] = useState<ValidationRuleConfig[]>([])
  const [feedTypes, setFeedTypes] = useState<FeedTypeConfig[]>([])
  const [schemas, setSchemas] = useState<TargetSchemaConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)

  async function refresh() {
    setRows(await validationRulesApi.list())
  }
  useEffect(() => {
    refresh().catch((e) => setErr(String(e)))
    feedTypesApi.list().then(setFeedTypes).catch(() => {})
    targetSchemasApi.list().then(setSchemas).catch(() => {})
  }, [])

  return (
    <>
      <div className="controls">
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New validation rule'}</button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {showForm && (
        <ValidationRuleForm
          feedTypes={feedTypes}
          schemas={schemas}
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}
      <DataTable
        rows={rows}
        empty="No validation rules configured"
        columns={[
          { key: 'rule_id', header: 'ID' },
          { key: 'source_system', header: 'Source' },
          { key: 'feed_type', header: 'Feed type' },
          { key: 'schema_id', header: 'Schema', render: (r) => r.schema_id ?? '' },
          { key: 'scope', header: 'Scope' },
          { key: 'rule_type', header: 'Type' },
          { key: 'rule_name', header: 'Name' },
          { key: 'severity', header: 'Severity', render: (r) => <Badge value={r.severity} /> },
          { key: 'parameters', header: 'Params' },
          { key: 'active_flag', header: 'Active', render: (r) => (r.active_flag ? 'yes' : 'no') },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <>
                <button
                  onClick={async () => {
                    const next = r.severity === 'ERROR' ? 'WARNING' : 'ERROR'
                    await validationRulesApi.update(r.rule_id, {
                      source_system: r.source_system,
                      feed_type: r.feed_type,
                      schema_id: r.schema_id,
                      rule_name: r.rule_name,
                      scope: r.scope,
                      rule_type: r.rule_type,
                      parameters: r.parameters,
                      severity: next,
                      active_flag: !!r.active_flag,
                    } as any)
                    refresh()
                  }}
                  title="Toggle severity ERROR ↔ WARNING"
                >
                  ↕ Sev
                </button>
                <Confirm
                  trigger={<button className="danger">Deactivate</button>}
                  title="Deactivate validation rule?"
                  description={`Deactivate rule ${r.rule_name}?`}
                  confirmLabel="Deactivate"
                  tone="danger"
                  onConfirm={async () => {
                    await validationRulesApi.deactivate(r.rule_id)
                    refresh()
                  }}
                />
              </>
            ),
          },
        ]}
      />
    </>
  )
}

const RULE_TYPES: { value: string; scope: string; params_hint: string; note: string }[] = [
  { value: 'NOT_NULL', scope: 'DATA_QUALITY', params_hint: '{"column":"…"}', note: 'Column must not be null/empty' },
  { value: 'NEGATIVE', scope: 'DATA_QUALITY', params_hint: '{"column":"…","allow_zero":true}', note: 'Numeric ≥ 0' },
  { value: 'RANGE', scope: 'DATA_QUALITY', params_hint: '{"column":"…","min":0,"max":100}', note: 'Numeric within range' },
  { value: 'REGEX', scope: 'DATA_QUALITY', params_hint: '{"column":"…","pattern":"^[A-Z]+$"}', note: 'String matches regex' },
  { value: 'CROSS_FIELD', scope: 'DATA_QUALITY', params_hint: '{"left":"high","op":">=","right":"low"}', note: 'Cross-field comparison' },
  { value: 'DUPLICATE_PK', scope: 'DATA_QUALITY', params_hint: '{}', note: 'No dup primary keys within load' },
  { value: 'RECORD_COUNT_MIN', scope: 'COUNT', params_hint: '{"min":1}', note: 'File has at least N rows' },
  { value: 'RECORD_COUNT_MAX', scope: 'COUNT', params_hint: '{"max":50000}', note: 'File has at most N rows' },
  { value: 'RECORD_COUNT_EXPECTED', scope: 'COUNT', params_hint: '{"expected":100}', note: 'Exactly N rows' },
]

function ValidationRuleForm({
  feedTypes,
  schemas,
  onDone,
  onError,
}: {
  feedTypes: FeedTypeConfig[]
  schemas: TargetSchemaConfig[]
  onDone: () => void
  onError: (s: string | null) => void
}) {
  const [body, setBody] = useState({
    source_system: feedTypes[0]?.source_system ?? '',
    feed_type: feedTypes[0]?.feed_type ?? '',
    schema_id: null as number | null,
    rule_name: '',
    rule_type: 'NOT_NULL',
    scope: 'DATA_QUALITY',
    parameters: '{"column":""}',
    severity: 'ERROR',
    version: 1,
    active_flag: true,
  })
  const [busy, setBusy] = useState(false)

  const active = feedTypes.filter((f) => f.active_flag === 1)
  const schemasForFeed = schemas.filter(
    (s) => s.source_system === body.source_system && s.feed_type === body.feed_type && s.active_flag === 1,
  )
  const selectedType = RULE_TYPES.find((r) => r.value === body.rule_type)!

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    setBusy(true)
    onError(null)
    try {
      await validationRulesApi.create(body as any)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  // One-click "recommended pack": NOT_NULL for every mandatory-mapped column,
  // DUPLICATE_PK per schema, RECORD_COUNT_MIN at feed level.
  async function createRecommendedPack() {
    setBusy(true)
    onError(null)
    try {
      const allMappings = await fieldMappingsApi.list({
        source_system: body.source_system,
        feed_type: body.feed_type,
      })
      const ft = body.feed_type.toLowerCase()
      let created = 0
      for (const s of schemasForFeed) {
        const mandatoryCols = allMappings.filter(
          (m) => m.schema_id === s.schema_id && m.active_flag === 1 && m.mandatory_flag === 1,
        )
        for (const m of mandatoryCols) {
          await validationRulesApi.create({
            source_system: body.source_system,
            feed_type: body.feed_type,
            schema_id: s.schema_id,
            rule_name: `${ft}_${m.target_column}_required`,
            scope: 'DATA_QUALITY',
            rule_type: 'NOT_NULL',
            parameters: JSON.stringify({ column: m.target_column }),
            severity: 'ERROR',
            version: 1,
            active_flag: true,
          } as any).then(() => created++).catch(() => {}) // skip duplicates silently
        }
        await validationRulesApi.create({
          source_system: body.source_system,
          feed_type: body.feed_type,
          schema_id: s.schema_id,
          rule_name: `${ft}_${s.target_table.toLowerCase()}_pk_unique`,
          scope: 'DATA_QUALITY',
          rule_type: 'DUPLICATE_PK',
          parameters: '{}',
          severity: 'ERROR',
          version: 1,
          active_flag: true,
        } as any).then(() => created++).catch(() => {})
      }
      await validationRulesApi.create({
        source_system: body.source_system,
        feed_type: body.feed_type,
        schema_id: null,
        rule_name: `${ft}_min_records`,
        scope: 'COUNT',
        rule_type: 'RECORD_COUNT_MIN',
        parameters: '{"min":1}',
        severity: 'ERROR',
        version: 1,
        active_flag: true,
      } as any).then(() => created++).catch(() => {})
      if (created === 0) {
        onError('No rules created — they may already exist, or no mandatory mappings are configured for this feed.')
      } else {
        onDone()
      }
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="inspect-block">
        <strong>Recommended rule pack</strong>
        <p className="muted small">
          One click creates the most-used rules for {body.source_system}/{body.feed_type}: a{' '}
          <code>NOT_NULL</code> per mandatory-mapped column, <code>DUPLICATE_PK</code> per target schema,
          and a feed-level <code>RECORD_COUNT_MIN</code>. Existing rules with the same name are skipped.
        </p>
        <button type="button" disabled={busy || schemasForFeed.length === 0} onClick={createRecommendedPack}>
          {busy ? 'Creating…' : 'Create recommended pack'}
        </button>
      </div>

      <p className="muted small">Or define a single rule:</p>
      <div className="grid-2">
        <label>
          Source / Feed type
          <ClaySelect
            value={`${body.source_system}|${body.feed_type}`}
            onChange={(v) => {
              const [s, f] = v.split('|')
              setBody({ ...body, source_system: s, feed_type: f, schema_id: null })
            }}
            options={active.map((f) => ({
              value: `${f.source_system}|${f.feed_type}`,
              label: `${f.source_system} / ${f.feed_type}`,
            }))}
          />
        </label>
        <label>
          Schema (optional — leave blank to apply to all schemas of this feed)
          <ClaySelect
            value={body.schema_id != null ? String(body.schema_id) : ''}
            onChange={(v) => setBody({ ...body, schema_id: v ? parseInt(v) : null })}
            options={[
              { value: '', label: 'All schemas' },
              ...schemasForFeed.map((s) => ({
                value: String(s.schema_id),
                label: `#${s.schema_id} · ${s.target_schema}.${s.target_table}`,
              })),
            ]}
          />
        </label>
        <label>
          Rule type
          <ClaySelect
            value={body.rule_type}
            onChange={(v) => {
              const rt = RULE_TYPES.find((r) => r.value === v)!
              setBody({ ...body, rule_type: rt.value, scope: rt.scope, parameters: rt.params_hint })
            }}
            options={RULE_TYPES.map((r) => ({ value: r.value, label: r.value }))}
          />
          <div className="muted small">{selectedType.note}</div>
        </label>
        <label>
          Severity
          <ClaySelect
            value={body.severity}
            onChange={(v) => setBody({ ...body, severity: v })}
            options={['ERROR', 'WARNING'].map((v) => ({ value: v, label: v }))}
          />
        </label>
        <label className="full">
          Rule name
          <input value={body.rule_name} onChange={(e) => setBody({ ...body, rule_name: e.target.value })} placeholder={`${body.feed_type.toLowerCase()}_${body.rule_type.toLowerCase()}`} required />
        </label>
        <label className="full">
          Parameters (JSON) — <span className="muted">example: <code>{selectedType.params_hint}</code></span>
          <input value={body.parameters} onChange={(e) => setBody({ ...body, parameters: e.target.value })} />
        </label>
      </div>
      <button type="submit" disabled={busy}>
        {busy ? 'Saving…' : 'Save rule'}
      </button>
    </form>
  )
}
