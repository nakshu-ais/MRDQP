import { api } from './client'

export type ScanNew = {
  source_system: string
  feed_type: string
  file_name: string
  feed_id: string
  business_date: string
  staged_rows: number
}

export type ScanSkipped = {
  source_system: string
  feed_type: string
  file_name: string
  reason: string
}

export type ScanError = {
  source_system: string
  feed_type: string
  file_name: string
  error: string
}

export type ScanReport = {
  scanned_at: string
  feeds_scanned: number
  new: ScanNew[]
  skipped_duplicate: ScanSkipped[]
  skipped_unmatched: ScanSkipped[]
  errors: ScanError[]
}

export async function scan(): Promise<ScanReport> {
  const { data } = await api.post<ScanReport>('/ingestion/scan')
  return data
}
