import type { ReactNode } from 'react'

type Column<T> = {
  key: string
  header: string
  render?: (row: T) => ReactNode
  width?: string | number
}

export function DataTable<T>({ rows, columns, empty }: { rows: T[]; columns: Column<T>[]; empty?: string }) {
  if (!rows.length) {
    return <div className="empty">{empty ?? 'No data'}</div>
  }
  return (
    <div className="table-wrap">
      <table className="data-table">
        <thead>
          <tr>
            {columns.map((c) => (
              <th key={c.key} style={c.width ? { width: c.width } : undefined}>
                {c.header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={i}>
              {columns.map((c) => (
                <td key={c.key}>
                  {c.render ? c.render(r) : ((r as Record<string, unknown>)[c.key] as ReactNode) ?? ''}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
