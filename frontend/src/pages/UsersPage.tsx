import { useEffect, useState } from 'react'
import { useAuth } from '../auth/AuthContext'
import { DataTable } from '../components/DataTable'
import { Badge } from '../components/Badge'
import * as users from '../api/users'
import * as apikeys from '../api/apikeys'
import { Confirm, PromptDialog } from '../components/ui'
import { toastOk, toastErr } from '../components/toast'

const ROLES = ['STANDARD_USER', 'OPERATIONS_USER', 'ADMINISTRATOR']

export function UsersPage() {
  const { user } = useAuth()
  const [rows, setRows] = useState<users.AppUser[]>([])
  const [showForm, setShowForm] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [info, setInfo] = useState<string | null>(null)

  const isAdmin = user?.roles.includes('ADMINISTRATOR')

  async function refresh() {
    try {
      setRows(await users.listUsers())
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }
  useEffect(() => {
    if (isAdmin) refresh()
  }, [isAdmin])

  async function reset(u: users.AppUser, pw: string) {
    try {
      await users.resetPassword(u.user_id, pw)
      setInfo(`Password reset for ${u.username}`)
    } catch (e: any) {
      setErr(String(e?.response?.data?.error?.message ?? e))
    }
  }

  if (!isAdmin) {
    return (
      <section>
        <header className="page-header">
          <h1>Users</h1>
        </header>
        <div className="muted">Administrator role required.</div>
        <ChangeMyPassword onError={setErr} onInfo={setInfo} />
        {info && <div className="info">{info}</div>}
        {err && <div className="error">{err}</div>}
      </section>
    )
  }

  return (
    <section>
      <header className="page-header">
        <h1>Users</h1>
        <button onClick={() => setShowForm((v) => !v)}>{showForm ? 'Close' : 'New user'}</button>
      </header>

      {info && <div className="info">{info}</div>}
      {err && <div className="error">{err}</div>}

      {showForm && (
        <NewUserForm
          onDone={() => {
            setShowForm(false)
            refresh()
          }}
          onError={setErr}
        />
      )}

      <DataTable
        rows={rows}
        empty="No users"
        columns={[
          { key: 'username', header: 'Username' },
          { key: 'email', header: 'Email' },
          { key: 'display_name', header: 'Display name' },
          { key: 'roles', header: 'Roles', render: (r) => r.roles.join(', ') },
          {
            key: 'is_active',
            header: 'Active',
            render: (r) => <Badge value={r.is_active ? 'ok' : 'REVERTED'}>{r.is_active ? 'yes' : 'no'}</Badge>,
          },
          { key: 'last_login_at', header: 'Last login' },
          {
            key: 'actions',
            header: '',
            render: (r) => (
              <div className="row-actions">
                <PromptDialog
                  trigger={<button>Reset PW</button>}
                  title={`Reset password for ${r.username}`}
                  label={`Reset password for ${r.username} to`}
                  placeholder="new password"
                  confirmLabel="Reset password"
                  onSubmit={(pw) => reset(r, pw)}
                />
              </div>
            ),
          },
        ]}
      />

      <h2 className="section-h">API keys</h2>
      <ApiKeysPanel />

      <h2 className="section-h">Change my password</h2>
      <ChangeMyPassword onError={setErr} onInfo={setInfo} />
    </section>
  )
}

function ApiKeysPanel() {
  const [keys, setKeys] = useState<apikeys.ApiKeyRow[]>([])
  const [fresh, setFresh] = useState<apikeys.GeneratedKey | null>(null)
  const [busy, setBusy] = useState(false)

  async function refresh() {
    try {
      setKeys(await apikeys.listApiKeys())
    } catch {
      /* table may not exist on very old DBs */
    }
  }
  useEffect(() => {
    refresh()
  }, [])

  async function generate(name: string) {
    setBusy(true)
    try {
      const g = await apikeys.generateApiKey(name.trim())
      setFresh(g)
      toastOk(`Key "${g.name}" generated`)
      refresh()
    } catch (e: any) {
      toastErr(String(e?.response?.data?.error?.message ?? e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div>
      <p className="muted small">
        Long-lived keys for downstream systems — send as <code>X-Api-Key: mrk_…</code> or{' '}
        <code>Authorization: Bearer mrk_…</code>. The key inherits your roles. Shown once at generation;
        only a hash is stored.
      </p>
      <div className="controls">
        <PromptDialog
          trigger={<button disabled={busy}>{busy ? 'Generating…' : 'Generate API key'}</button>}
          title="Generate API key"
          label="Key name"
          placeholder='e.g. "risk-batch-job"'
          confirmLabel="Generate"
          onSubmit={generate}
        />
      </div>

      {fresh && (
        <div className="scan-report">
          <header>
            <strong>Copy this key now — it will not be shown again</strong>
            <button className="ghost" onClick={() => setFresh(null)}>Dismiss</button>
          </header>
          <pre>{fresh.api_key}</pre>
          <div className="row-actions">
            <button
              className="ghost"
              onClick={() => {
                navigator.clipboard.writeText(fresh.api_key)
                toastOk('Copied to clipboard')
              }}
            >
              Copy
            </button>
          </div>
        </div>
      )}

      <DataTable
        rows={keys}
        empty="No API keys yet"
        columns={[
          { key: 'name', header: 'Name' },
          { key: 'username', header: 'Owner' },
          { key: 'key_prefix', header: 'Key', render: (r) => <code>{r.key_prefix}…</code> },
          { key: 'created_at', header: 'Created' },
          { key: 'last_used_at', header: 'Last used', render: (r) => r.last_used_at ?? <span className="muted">never</span> },
          {
            key: 'revoked',
            header: 'Status',
            render: (r) => <Badge value={r.revoked ? 'REVOKED' : 'ACTIVE'} tone={r.revoked ? 'mute' : 'good'} />,
          },
          {
            key: 'actions',
            header: '',
            render: (r) =>
              r.revoked ? null : (
                <Confirm
                  trigger={<button className="danger">Revoke</button>}
                  title="Revoke API key?"
                  description={`Revoke key "${r.name}" (${r.key_prefix}…)? Callers using it will get 401 immediately.`}
                  confirmLabel="Revoke"
                  tone="danger"
                  onConfirm={async () => {
                    try {
                      await apikeys.revokeApiKey(r.key_id)
                      toastOk(`Revoked "${r.name}"`)
                      refresh()
                    } catch (e: any) {
                      toastErr(String(e?.response?.data?.error?.message ?? e))
                    }
                  }}
                />
              ),
          },
        ]}
      />
    </div>
  )
}

function NewUserForm({ onDone, onError }: { onDone: () => void; onError: (s: string | null) => void }) {
  const [body, setBody] = useState({
    username: '',
    email: '',
    display_name: '',
    password: '',
    roles: ['STANDARD_USER'] as string[],
  })
  async function submit(e: React.FormEvent) {
    e.preventDefault()
    try {
      await users.createUser(body)
      onDone()
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    }
  }
  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="grid-2">
        <label>
          Username
          <input value={body.username} onChange={(e) => setBody({ ...body, username: e.target.value })} />
        </label>
        <label>
          Email
          <input value={body.email} onChange={(e) => setBody({ ...body, email: e.target.value })} />
        </label>
        <label>
          Display name
          <input value={body.display_name} onChange={(e) => setBody({ ...body, display_name: e.target.value })} />
        </label>
        <label>
          Password
          <input type="password" value={body.password} onChange={(e) => setBody({ ...body, password: e.target.value })} />
        </label>
        <label className="full">
          Roles
          <div className="roles">
            {ROLES.map((r) => (
              <label key={r} className="role-check">
                <input
                  type="checkbox"
                  checked={body.roles.includes(r)}
                  onChange={(e) =>
                    setBody({
                      ...body,
                      roles: e.target.checked ? [...body.roles, r] : body.roles.filter((x) => x !== r),
                    })
                  }
                />
                {r}
              </label>
            ))}
          </div>
        </label>
      </div>
      <button type="submit">Create</button>
    </form>
  )
}

function ChangeMyPassword({ onError, onInfo }: { onError: (s: string | null) => void; onInfo: (s: string | null) => void }) {
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  async function submit(e: React.FormEvent) {
    e.preventDefault()
    try {
      await users.changeMyPassword(current, next)
      onInfo('Password changed')
      setCurrent('')
      setNext('')
    } catch (e: any) {
      onError(String(e?.response?.data?.error?.message ?? e))
    }
  }
  return (
    <form className="upload-form" onSubmit={submit}>
      <div className="grid-2">
        <label>
          Current
          <input type="password" value={current} onChange={(e) => setCurrent(e.target.value)} />
        </label>
        <label>
          New (≥ 8 chars, letter + digit)
          <input type="password" value={next} onChange={(e) => setNext(e.target.value)} />
        </label>
      </div>
      <button type="submit">Change password</button>
    </form>
  )
}
