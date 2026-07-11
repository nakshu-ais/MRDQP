import { useEffect, useState } from 'react'
import { Badge } from '../components/Badge'
import { DataTable } from '../components/DataTable'
import * as perms from '../api/permissions'
import { targetSchemasApi } from '../api/configs'
import type { TargetSchemaConfig } from '../api/configs'
import { ClaySelect, Confirm } from '../components/ui'

export function PermissionsPage() {
  const [rows, setRows] = useState<perms.TablePermission[]>([])
  const [roles, setRoles] = useState<perms.Role[]>([])
  const [schemas, setSchemas] = useState<TargetSchemaConfig[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [info, setInfo] = useState<string | null>(null)

  async function refresh() {
    setRows(await perms.listTablePermissions())
  }
  useEffect(() => {
    refresh().catch((e) => setErr(String(e?.response?.data?.error?.message ?? e)))
    perms.listRoles().then(setRoles).catch(() => {})
    targetSchemasApi.list().then(setSchemas).catch(() => {})
  }, [])

  async function toggle(row: perms.TablePermission, field: 'can_read' | 'can_write') {
    setErr(null)
    setInfo(null)
    try {
      const next = { ...row, [field]: row[field] ? 0 : 1 }
      await perms.upsertTablePermission({
        role_id: row.role_id,
        target_schema: row.target_schema,
        target_table: row.target_table,
        can_read: next.can_read,
        can_write: next.can_write,
        row_filter: row.row_filter,
      })
      setInfo(`Updated ${row.role_name} · ${row.target_schema}.${row.target_table}`)
      refresh()
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  return (
    <section>
      <header className="page-header">
        <h1>Table permissions</h1>
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New grant'}</button>
      </header>
      <p className="muted small">
        Controls who can read/write which target tables through the generic <code>/api/data/query</code> API.
        ADMINISTRATOR bypasses these checks. Click a Read / Write badge to toggle it.
      </p>
      {info && <div className="info">{info}</div>}
      {err && <div className="error">{err}</div>}

      {showForm && (
        <NewPermissionForm
          roles={roles}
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
        empty="No table permissions granted yet. Every non-admin call to /api/data/query will fail until at least one row lands here."
        columns={[
          { key: 'role_name', header: 'Role', render: (r) => <Badge value={r.role_name} tone="info" /> },
          { key: 'target_schema', header: 'Schema' },
          { key: 'target_table', header: 'Table' },
          {
            key: 'can_read',
            header: 'Read',
            render: (r) => (
              <button
                onClick={() => toggle(r, 'can_read')}
                className={r.can_read ? 'badge tone-good' : 'badge tone-mute'}
                style={{ cursor: 'pointer', border: 'none' }}
              >
                {r.can_read ? '✓ yes' : 'no'}
              </button>
            ),
          },
          {
            key: 'can_write',
            header: 'Write',
            render: (r) => (
              <button
                onClick={() => toggle(r, 'can_write')}
                className={r.can_write ? 'badge tone-good' : 'badge tone-mute'}
                style={{ cursor: 'pointer', border: 'none' }}
              >
                {r.can_write ? '✓ yes' : 'no'}
              </button>
            ),
          },
          { key: 'row_filter', header: 'Row filter', render: (r) => (r.row_filter ? <code>{r.row_filter}</code> : <span className="muted">—</span>) },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <Confirm
                trigger={<button className="danger">Revoke</button>}
                title="Revoke permission?"
                description={`Revoke ${r.role_name}'s access to ${r.target_schema}.${r.target_table}?`}
                confirmLabel="Revoke"
                tone="danger"
                onConfirm={async () => {
                  await perms.deleteTablePermission(r.permission_id)
                  refresh()
                }}
              />
            ),
          },
        ]}
      />
    </section>
  )
}

function NewPermissionForm({
  roles,
  schemas,
  onDone,
  onError,
}: {
  roles: perms.Role[]
  schemas: TargetSchemaConfig[]
  onDone: () => void
  onError: (s: string | null) => void
}) {
  const [body, setBody] = useState({
    role_id: roles[0]?.role_id ?? 0,
    target_schema: '',
    target_table: '',
    can_read: 1,
    can_write: 0,
    row_filter: '',
  })
  const [busy, setBusy] = useState(false)

  const distinctTables = Array.from(
    new Set(schemas.filter((s) => s.active_flag === 1).map((s) => `${s.target_schema}.${s.target_table}`)),
  ).sort()

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    setBusy(true)
    onError(null)
    try {
      await perms.upsertTablePermission({
        role_id: body.role_id,
        target_schema: body.target_schema,
        target_table: body.target_table,
        can_read: body.can_read,
        can_write: body.can_write,
        row_filter: body.row_filter || null,
      })
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="grid-2">
        <label>
          Role
          <ClaySelect
            value={String(body.role_id)}
            onChange={(v) => setBody({ ...body, role_id: parseInt(v) })}
            options={roles.map((r) => ({ value: String(r.role_id), label: r.role_name }))}
          />
        </label>
        <label>
          Target table
          <ClaySelect
            value={`${body.target_schema}.${body.target_table}`}
            onChange={(v) => {
              const [s, t] = v.split('.')
              setBody({ ...body, target_schema: s || '', target_table: t || '' })
            }}
            options={[
              { value: '.', label: '— pick a table —' },
              ...distinctTables.map((t) => ({ value: t, label: t })),
            ]}
          />
        </label>
        <label className="inline-check">
          <input type="checkbox" checked={!!body.can_read} onChange={(e) => setBody({ ...body, can_read: e.target.checked ? 1 : 0 })} />
          <span><strong>Read</strong> — allow SELECT via /api/data/query</span>
        </label>
        <label className="inline-check">
          <input type="checkbox" checked={!!body.can_write} onChange={(e) => setBody({ ...body, can_write: e.target.checked ? 1 : 0 })} />
          <span><strong>Write</strong> — placeholder for future write endpoints</span>
        </label>
        <label className="full">
          Row filter (optional SQL predicate) — <span className="muted">e.g. <code>business_date = current_date</code></span>
          <input value={body.row_filter} onChange={(e) => setBody({ ...body, row_filter: e.target.value })} />
        </label>
      </div>
      <button type="submit" disabled={busy || !body.target_schema}>
        {busy ? 'Saving…' : 'Grant permission'}
      </button>
    </form>
  )
}
