import { api } from './client'

export type QueryRequest = Record<string, unknown> & { table: string }

export async function runQuery(req: QueryRequest) {
  return (await api.post('/data/query', req)).data as {
    metadata: { query_id: number; execution_ms: number; total_records: number | null; returned_records: number }
    data: Record<string, unknown>[]
  }
}

export async function savedQueries() {
  return (await api.get('/queries')).data as {
    query_id: number
    name: string
    description: string | null
    query_payload: string
    created_by: string
    created_at: string
  }[]
}

export async function saveQuery(name: string, description: string, payload: QueryRequest) {
  return (await api.post('/queries', { name, description, query_payload: payload })).data
}

export async function runSaved(id: number) {
  return (await api.post(`/queries/${id}/run`)).data
}

export async function deleteSaved(id: number) {
  await api.delete(`/queries/${id}`)
}
