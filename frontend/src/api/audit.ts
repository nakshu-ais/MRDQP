import { api } from './client'

export async function feedAudit(feedId: string) {
  return (await api.get(`/feeds/${feedId}/audit`)).data as {
    audit_id: number
    feed_id: string
    action: string
    actor: string
    action_at: string
    details: string | null
  }[]
}

export async function feedLineage(feedId: string, params: Record<string, number> = {}) {
  return (await api.get(`/feeds/${feedId}/lineage`, { params })).data
}

export async function lineageByTarget(target_schema: string, target_table: string, target_record_key: string) {
  return (await api.get('/lineage/target', {
    params: { target_schema, target_table, target_record_key },
  })).data
}

export async function search(params: Record<string, string | number | undefined>) {
  return (await api.get('/audit/search', { params })).data as {
    feeds: any[]
    target_records: any[]
  }
}
