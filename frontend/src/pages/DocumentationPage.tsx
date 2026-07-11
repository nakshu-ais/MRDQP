import { useEffect, useState } from 'react'
import { Badge } from '../components/Badge'
import { downloadPdf } from '../components/pdf'
import type { PdfSection } from '../components/pdf'
import * as docs from '../api/docs'
import type {
  ManualResponse,
  ManualSection,
  QueryDocsResponse,
  QueryExample,
  TargetTableDoc,
} from '../api/docs'

const TABS = [
  { id: 'manual', label: 'User Manual' },
  { id: 'query', label: 'Query Reference' },
  { id: 'code', label: 'Code Templates' },
] as const

type TabId = (typeof TABS)[number]['id']

export function DocumentationPage() {
  const [tab, setTab] = useState<TabId>('manual')
  return (
    <section>
      <header className="page-header">
        <h1>Documentation</h1>
        <span className="muted">MRDCP — Market Risk Data Congestion Portal</span>
      </header>
      <div className="run-tabs">
        {TABS.map((t) => (
          <button key={t.id} className={t.id === tab ? 'tab active' : 'tab'} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {tab === 'manual' && <ManualTab />}
      {tab === 'query' && <QueryReferenceTab />}
      {tab === 'code' && <CodeTemplatesTab />}
    </section>
  )
}

// ================================================================
// Shared helpers
// ================================================================

/** Render a markdown-ish line: `code` spans in backticks become <code>. */
function inline(text: string) {
  const parts = text.split('`')
  return parts.map((p, i) => (i % 2 === 1 ? <code key={i}>{p}</code> : <span key={i}>{p}</span>))
}

/** Render content_md as plain paragraphs (split on newlines, no markdown lib). */
function paragraphs(md: string) {
  return md
    .split('\n')
    .filter((l) => l.trim() !== '')
    .map((l, i) => <p key={i}>{inline(l)}</p>)
}

function downloadMarkdown(filename: string, md: string) {
  const blob = new Blob([md], { type: 'text/markdown;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const a = document.createElement('a')
  a.href = url
  a.download = filename
  a.click()
  URL.revokeObjectURL(url)
}

// ================================================================
// User Manual tab
// ================================================================

function ManualTab() {
  const [data, setData] = useState<ManualResponse | null>(null)
  const [err, setErr] = useState<string | null>(null)

  useEffect(() => {
    docs
      .getManual()
      .then(setData)
      .catch((e) => setErr(String(e?.response?.data?.error?.message ?? e)))
  }, [])

  function exportMd() {
    if (!data) return
    const lines: string[] = []
    lines.push(`# ${data.app_name} — User Manual`)
    lines.push('')
    lines.push(`_Generated ${data.generated_at}_`)
    for (const s of data.sections) {
      lines.push('')
      lines.push(`## ${s.title}`)
      lines.push('')
      lines.push(s.content_md)
      if (s.items && s.items.length > 0) {
        lines.push('')
        for (const it of s.items) {
          lines.push(`- **${it.name}** — ${it.description}`)
        }
      }
    }
    lines.push('')
    downloadMarkdown('mrdcp-user-manual.md', lines.join('\n'))
  }

  function exportPdf() {
    if (!data) return
    const sections: PdfSection[] = data.sections.map((s) => ({
      title: s.title,
      body: s.content_md,
      bullets: s.items?.map((it) => `${it.name} — ${it.description}`),
    }))
    downloadPdf('mrdcp-user-manual.pdf', `${data.app_name} — User Manual`, 'Dynamically generated from the live configuration', sections)
  }

  return (
    <>
      <div className="controls">
        <button onClick={exportPdf} disabled={!data}>
          Download PDF
        </button>
        <button className="ghost" onClick={exportMd} disabled={!data}>
          Markdown
        </button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {!data && !err && <div className="muted">Loading…</div>}
      {data && data.sections.map((s) => <ManualSectionBlock key={s.title} section={s} />)}
    </>
  )
}

function ManualSectionBlock({ section }: { section: ManualSection }) {
  return (
    <div className="schema-block">
      <h2 className="schema-title">
        <span className="schema-name">{section.title}</span>
      </h2>
      {paragraphs(section.content_md)}
      {section.items && section.items.length > 0 && (
        <table className="data-table col-table">
          <tbody>
            {section.items.map((it) => (
              <tr key={it.name}>
                <td style={{ whiteSpace: 'nowrap', verticalAlign: 'top' }}>
                  <code>{it.name}</code>
                </td>
                <td>{inline(it.description)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  )
}

// ================================================================
// Query Reference tab
// ================================================================

function QueryReferenceTab() {
  const [data, setData] = useState<QueryDocsResponse | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [expanded, setExpanded] = useState<Set<string>>(new Set())
  const [copiedKey, setCopiedKey] = useState<string | null>(null)

  useEffect(() => {
    docs
      .getQueryDocs()
      .then(setData)
      .catch((e) => setErr(String(e?.response?.data?.error?.message ?? e)))
  }, [])

  function toggle(id: string) {
    setExpanded((prev) => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  function copy(key: string, text: string) {
    navigator.clipboard.writeText(text).then(() => {
      setCopiedKey(key)
      setTimeout(() => setCopiedKey((k) => (k === key ? null : k)), 1500)
    })
  }

  function exportMd() {
    if (!data) return
    const lines: string[] = []
    lines.push('# MRDCP — Query Reference')
    lines.push('')
    lines.push(`All queries are JSON bodies posted to \`${data.endpoint}\`.`)
    lines.push('')
    lines.push('## System tables')
    for (const t of data.system_tables) {
      lines.push('')
      lines.push(`### ${t.table}`)
      lines.push('')
      lines.push(t.description)
      lines.push('')
      lines.push(`Columns: ${t.columns.map((c) => `\`${c}\``).join(', ')}`)
    }
    lines.push('')
    lines.push('## Target tables')
    if (data.target_tables.length === 0) {
      lines.push('')
      lines.push('_No active target schemas configured._')
    }
    for (const t of data.target_tables) {
      lines.push('')
      lines.push(`### ${t.target_schema}.${t.target_table}`)
      lines.push('')
      lines.push(`Loaded from ${t.source_system} / ${t.feed_type} · SQL view \`${t.view_name}\``)
      lines.push('')
      lines.push(
        t.primary_key.length
          ? `Primary key: (${t.primary_key.join(', ')})`
          : 'Primary key: none defined',
      )
      for (const k of t.candidate_keys) {
        lines.push(`Candidate key \`${k.name}\`: (${k.columns.join(', ')})`)
      }
      lines.push('')
      lines.push('| Column | Type | Mandatory | Kind |')
      lines.push('|---|---|---|---|')
      for (const c of t.columns) {
        lines.push(
          `| \`${c.name}\` | ${c.data_type} | ${c.mandatory ? 'yes' : 'no'} | ${c.is_metadata ? 'metadata' : 'mapped'} |`,
        )
      }
      for (const ex of t.examples) {
        lines.push('')
        lines.push(`Example — ${ex.label}:`)
        lines.push('')
        lines.push('```json')
        lines.push(JSON.stringify(ex.body, null, 2))
        lines.push('```')
      }
    }
    lines.push('')
    lines.push('## Request schema')
    for (const s of data.request_schema) {
      lines.push('')
      lines.push(`### ${s.title}`)
      lines.push('')
      lines.push(s.content_md)
    }
    lines.push('')
    downloadMarkdown('mrdcp-query-reference.md', lines.join('\n'))
  }

  function exportPdf() {
    if (!data) return
    const sections: PdfSection[] = []
    sections.push({
      title: 'Overview',
      body: `All queries are JSON bodies posted to ${data.endpoint}. Access requires a read grant on each table (Permissions page). Supported: filters (eq/ne/lt/lte/gt/gte/like/ilike/in/between/isnull/notnull, or-combinations), sort, group_by, aggregations (COUNT/SUM/AVG/MIN/MAX), having, joins (INNER/LEFT/RIGHT/FULL), pivot, limit/offset, metadata.columns ordering.`,
    })
    for (const t of data.system_tables) {
      sections.push({
        title: `System table: ${t.table}`,
        body: t.description,
        table: { head: ['Column'], rows: t.columns.map((c) => [c]) },
      })
    }
    for (const t of data.target_tables) {
      sections.push({
        title: `Target table: ${t.target_schema}.${t.target_table}`,
        body: `From feed ${t.source_system}/${t.feed_type}. Primary key: ${t.primary_key.join(', ') || '—'}`,
        table: {
          head: ['Column', 'Type', 'Mandatory'],
          rows: t.columns.map((c) => [c.name, c.data_type, c.mandatory ? 'yes' : '']),
        },
      })
      for (const ex of t.examples) {
        sections.push({ title: `Example — ${ex.label}`, code: JSON.stringify(ex.body, null, 2) })
      }
    }
    downloadPdf('mrdcp-query-reference.pdf', 'MRDCP — Query Reference', 'Tables, columns, keys and example query bodies', sections)
  }

  return (
    <>
      <div className="controls">
        <button onClick={exportPdf} disabled={!data}>
          Download PDF
        </button>
        <button className="ghost" onClick={exportMd} disabled={!data}>
          Markdown
        </button>
        {err && <div className="error inline">{err}</div>}
      </div>
      {!data && !err && <div className="muted">Loading…</div>}

      {data && (
        <>
          <p className="muted">
            All queries are JSON bodies posted to <code>{data.endpoint}</code>. Access requires a read
            grant on each table (see <strong>Permissions</strong>).
          </p>

          <div className="schema-block">
            <h2 className="schema-title">
              <span className="schema-name">System tables</span>
              <span className="muted"> · {data.system_tables.length} table(s)</span>
            </h2>
            {data.system_tables.map((t) => {
              const id = `sys:${t.table}`
              return (
                <div key={id} className={`table-block${expanded.has(id) ? ' expanded' : ''}`}>
                  <div className="table-header" onClick={() => toggle(id)}>
                    <div className="table-name">
                      <code>{t.table}</code>
                    </div>
                    <div className="table-meta">
                      <span className="muted">
                        {t.columns.length} col{t.columns.length === 1 ? '' : 's'}
                      </span>
                      <span className="chevron">{expanded.has(id) ? '▼' : '▶'}</span>
                    </div>
                  </div>
                  {expanded.has(id) && (
                    <div className="table-detail">
                      <p className="muted">{t.description}</p>
                      <div className="detail-row">
                        <div className="detail-label">Columns</div>
                        <div>
                          {t.columns.map((c, i) => (
                            <span key={c}>
                              <code>{c}</code>
                              {i < t.columns.length - 1 ? ', ' : ''}
                            </span>
                          ))}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )
            })}
          </div>

          <div className="schema-block">
            <h2 className="schema-title">
              <span className="schema-name">Target tables</span>
              <span className="muted"> · {data.target_tables.length} table(s)</span>
            </h2>
            {data.target_tables.length === 0 && (
              <p className="muted">
                No active target schemas configured yet. Onboard a feed under{' '}
                <strong>Configurations</strong> and its tables will appear here.
              </p>
            )}
            {data.target_tables.map((t) => (
              <TargetTableBlock
                key={`${t.target_schema}.${t.target_table}`}
                table={t}
                expanded={expanded}
                toggle={toggle}
                copiedKey={copiedKey}
                copy={copy}
              />
            ))}
          </div>

          <div className="schema-block">
            <h2 className="schema-title">
              <span className="schema-name">Request schema</span>
            </h2>
            {data.request_schema.map((s) => (
              <div key={s.title} className="detail-row">
                <div className="detail-label">{s.title}</div>
                <div>{paragraphs(s.content_md)}</div>
              </div>
            ))}
          </div>
        </>
      )}
    </>
  )
}

function TargetTableBlock({
  table: t,
  expanded,
  toggle,
  copiedKey,
  copy,
}: {
  table: TargetTableDoc
  expanded: Set<string>
  toggle: (id: string) => void
  copiedKey: string | null
  copy: (key: string, text: string) => void
}) {
  const id = `tgt:${t.target_schema}.${t.target_table}`
  return (
    <div className={`table-block${expanded.has(id) ? ' expanded' : ''}`}>
      <div className="table-header" onClick={() => toggle(id)}>
        <div className="table-name">
          <code>
            {t.target_schema}.{t.target_table}
          </code>
        </div>
        <div className="table-meta">
          <span className="muted">
            from {t.source_system}/{t.feed_type}
          </span>
          <span className="muted">
            {t.columns.length} col{t.columns.length === 1 ? '' : 's'}
          </span>
          <span className="chevron">{expanded.has(id) ? '▼' : '▶'}</span>
        </div>
      </div>

      {expanded.has(id) && (
        <div className="table-detail">
          <div className="detail-row">
            <div className="detail-label">SQL view</div>
            <code>{t.view_name}</code>
            <span className="muted">
              {' '}
              — query via <code>{`{"table":"${t.target_table}"}`}</code>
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
                  <th>Mandatory</th>
                  <th>Kind</th>
                </tr>
              </thead>
              <tbody>
                {t.columns.map((c) => (
                  <tr key={c.name}>
                    <td>
                      <code>{c.name}</code>
                    </td>
                    <td>
                      <code>{c.data_type}</code>
                    </td>
                    <td>
                      {c.mandatory ? <Badge value="YES" tone="bad" /> : <Badge value="no" tone="mute" />}
                    </td>
                    <td>
                      {c.is_metadata ? (
                        <span className="muted">row metadata</span>
                      ) : (
                        <span>mapped</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {t.examples.map((ex) => (
            <ExampleBlock
              key={`${id}:${ex.label}`}
              id={`${id}:${ex.label}`}
              example={ex}
              copiedKey={copiedKey}
              copy={copy}
            />
          ))}
        </div>
      )}
    </div>
  )
}

function ExampleBlock({
  id,
  example,
  copiedKey,
  copy,
}: {
  id: string
  example: QueryExample
  copiedKey: string | null
  copy: (key: string, text: string) => void
}) {
  const text = JSON.stringify(example.body, null, 2)
  return (
    <div className="detail-row">
      <div className="detail-label">{example.label}</div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div className="row-actions" style={{ marginBottom: 6 }}>
          <button className="ghost" onClick={() => copy(id, text)}>
            {copiedKey === id ? 'copied' : 'copy'}
          </button>
        </div>
        <pre>{text}</pre>
      </div>
    </div>
  )
}

// ================================================================
// Code Templates tab — fetch market data via /api/data/query
// ================================================================

const PY_TEMPLATE = `"""MRDCP — fetch market data (Python 3.8+, requests)."""
import requests

BASE_URL = "http://localhost:8081"          # MRDCP host
API_KEY = "mrk_your_key_here"               # Users page → Generate API key

query = {
    "table": "CORP_BOND_PRICE",
    "columns": ["security_code", "issuer_name", "yield_pct", "price"],
    "filters": {"yield_pct": {"op": "gt", "value": 10}},
    "sort": [{"column": "yield_pct", "desc": True}],
    "limit": 100,
}

resp = requests.post(
    f"{BASE_URL}/api/data/query",
    json=query,
    headers={"X-Api-Key": API_KEY},
    timeout=30,
)
resp.raise_for_status()
payload = resp.json()

print("columns:", payload["metadata"]["columns"])
for row in payload["data"]:
    print(row)`

const RUST_TEMPLATE = `//! MRDCP — fetch market data (Rust).
//! Cargo.toml: reqwest = { version = "0.12", features = ["json", "blocking"] }
//!             serde_json = "1"

use serde_json::{json, Value};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base_url = "http://localhost:8081";
    let api_key = "mrk_your_key_here"; // Users page → Generate API key

    let query = json!({
        "table": "CORP_BOND_PRICE",
        "columns": ["security_code", "issuer_name", "yield_pct", "price"],
        "filters": { "yield_pct": { "op": "gt", "value": 10 } },
        "sort": [{ "column": "yield_pct", "desc": true }],
        "limit": 100
    });

    let resp: Value = reqwest::blocking::Client::new()
        .post(format!("{base_url}/api/data/query"))
        .header("X-Api-Key", api_key)
        .json(&query)
        .send()?
        .error_for_status()?
        .json()?;

    println!("columns: {:?}", resp["metadata"]["columns"]);
    for row in resp["data"].as_array().unwrap_or(&vec![]) {
        println!("{row}");
    }
    Ok(())
}`

const CPP_TEMPLATE = `// MRDCP — fetch market data (C++17, libcurl + nlohmann/json).
// Build: g++ -std=c++17 fetch.cpp -lcurl
#include <curl/curl.h>
#include <nlohmann/json.hpp>
#include <iostream>
#include <string>

using json = nlohmann::json;

static size_t write_cb(char* ptr, size_t size, size_t nmemb, std::string* out) {
    out->append(ptr, size * nmemb);
    return size * nmemb;
}

int main() {
    const std::string base_url = "http://localhost:8081";
    const std::string api_key  = "mrk_your_key_here"; // Users page → Generate API key

    json query = {
        {"table", "CORP_BOND_PRICE"},
        {"columns", {"security_code", "issuer_name", "yield_pct", "price"}},
        {"filters", {{"yield_pct", {{"op", "gt"}, {"value", 10}}}}},
        {"sort", {{{"column", "yield_pct"}, {"desc", true}}}},
        {"limit", 100},
    };
    const std::string body = query.dump();

    CURL* curl = curl_easy_init();
    std::string response;
    curl_slist* headers = nullptr;
    headers = curl_slist_append(headers, "Content-Type: application/json");
    headers = curl_slist_append(headers, ("X-Api-Key: " + api_key).c_str());

    curl_easy_setopt(curl, CURLOPT_URL, (base_url + "/api/data/query").c_str());
    curl_easy_setopt(curl, CURLOPT_POSTFIELDS, body.c_str());
    curl_easy_setopt(curl, CURLOPT_HTTPHEADER, headers);
    curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, write_cb);
    curl_easy_setopt(curl, CURLOPT_WRITEDATA, &response);

    if (curl_easy_perform(curl) != CURLE_OK) { std::cerr << "request failed\\n"; return 1; }
    curl_slist_free_all(headers);
    curl_easy_cleanup(curl);

    json payload = json::parse(response);
    std::cout << "columns: " << payload["metadata"]["columns"] << "\\n";
    for (const auto& row : payload["data"]) std::cout << row << "\\n";
    return 0;
}`

const CODE_TEMPLATES: { id: string; label: string; note: string; code: string }[] = [
  { id: 'python', label: 'Python', note: 'requests — pip install requests', code: PY_TEMPLATE },
  { id: 'rust', label: 'Rust', note: 'reqwest (blocking) + serde_json', code: RUST_TEMPLATE },
  { id: 'cpp', label: 'C++', note: 'libcurl + nlohmann/json', code: CPP_TEMPLATE },
]

function CodeTemplatesTab() {
  const [lang, setLang] = useState('python')
  const [copied, setCopied] = useState(false)
  const active = CODE_TEMPLATES.find((t) => t.id === lang)!

  function exportPdf() {
    downloadPdf(
      'mrdcp-code-templates.pdf',
      'MRDCP — Client Code Templates',
      'Fetching market data via POST /api/data/query with an API key',
      CODE_TEMPLATES.map((t) => ({ title: `${t.label} (${t.note})`, code: t.code })),
    )
  }

  return (
    <>
      <p className="muted">
        Ready-to-adapt clients for the generic data query API. Generate a key on the{' '}
        <strong>Users</strong> page, swap in your table + columns (see the <strong>Query Reference</strong>{' '}
        tab), and go. Authentication: <code>X-Api-Key</code> header or <code>Authorization: Bearer mrk_…</code>.
      </p>
      <div className="controls">
        <div className="run-tabs" style={{ margin: 0 }}>
          {CODE_TEMPLATES.map((t) => (
            <button key={t.id} className={t.id === lang ? 'tab active' : 'tab'} onClick={() => { setLang(t.id); setCopied(false) }}>
              {t.label}
            </button>
          ))}
        </div>
        <button
          className="ghost"
          onClick={() => {
            navigator.clipboard.writeText(active.code)
            setCopied(true)
            setTimeout(() => setCopied(false), 1500)
          }}
        >
          {copied ? 'Copied ✓' : 'Copy'}
        </button>
        <button onClick={exportPdf}>Download PDF</button>
        <span className="muted small">{active.note}</span>
      </div>
      <pre>{active.code}</pre>
    </>
  )
}
