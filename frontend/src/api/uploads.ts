import { api } from './client'

export type FeedUpload = {
  feed_id: string
  parent_feed_id: string | null
  source_system: string
  feed_type: string
  source_file_name: string
  business_date: string
  comments: string | null
  upload_timestamp: string
  uploaded_by: string
  file_size_bytes: number
  checksum_sha256: string
  status: string
  storage_path: string
}

export type UploadResponse = {
  feed: FeedUpload
  parsed_record_count: number
  headers: string[]
}

export async function listUploads(params: Record<string, string | number | undefined> = {}) {
  const { data } = await api.get<FeedUpload[]>('/uploads', { params })
  return data
}

export async function getUpload(feedId: string) {
  const { data } = await api.get<FeedUpload>(`/uploads/${feedId}`)
  return data
}

export async function uploadFile(form: FormData): Promise<UploadResponse> {
  const { data } = await api.post<UploadResponse>('/uploads', form, {
    headers: { 'Content-Type': 'multipart/form-data' },
  })
  return data
}

export async function getStaging(feedId: string, params: Record<string, number> = {}) {
  const { data } = await api.get<{
    total: number
    records: { source_row_number: number; payload: Record<string, unknown> }[]
  }>(`/uploads/${feedId}/staging`, { params })
  return data
}

export async function preview(feedId: string) {
  const { data } = await api.post(`/feeds/${feedId}/preview`)
  return data as {
    feed_id: string
    schemas: {
      schema_id: number
      target_schema: string
      target_table: string
      target_columns: string[]
      primary_key: { name: string; columns: string[] } | null
      candidate_keys: { name: string; columns: string[] }[]
      rows: {
        source_row_number: number
        values: Record<string, unknown>
        errors: { message: string; target_column?: string; source_column?: string }[]
        primary_key_value: string | null
      }[]
    }[]
  }
}

export async function validateFeed(feedId: string) {
  const { data } = await api.post(`/feeds/${feedId}/validate`)
  return data
}

export async function loadFeed(feedId: string, ignoreRuleIds: number[] = []) {
  const body = ignoreRuleIds.length ? { ignore_rule_ids: ignoreRuleIds } : {}
  const { data } = await api.post(`/feeds/${feedId}/load`, body)
  return data
}

export async function revertFeed(feedId: string, reason: string) {
  const { data } = await api.post(`/feeds/${feedId}/revert`, { reason })
  return data
}

export async function certifyFeed(feedId: string) {
  await api.post(`/feeds/${feedId}/certify`)
}

export async function consumeFeed(feedId: string) {
  await api.post(`/feeds/${feedId}/consume`)
}

export async function statusHistory(feedId: string) {
  const { data } = await api.get(`/feeds/${feedId}/status-history`)
  return data
}

export async function deleteFeed(feedId: string) {
  const { data } = await api.delete(`/uploads/${feedId}`)
  return data as { feed_id: string; status_was: string; file_removed: boolean }
}
