import { api } from './client'

// ---- GET /docs/manual ------------------------------------------------------

export type ManualItem = {
  name: string
  description: string
}

export type ManualSection = {
  title: string
  content_md: string
  items?: ManualItem[]
}

export type ManualResponse = {
  app_name: string
  generated_at: string
  sections: ManualSection[]
}

// ---- GET /docs/query ---------------------------------------------------------

export type SystemTableDoc = {
  table: string
  description: string
  columns: string[]
}

export type TargetColumnDoc = {
  name: string
  data_type: string
  mandatory: boolean
  is_metadata: boolean
}

export type CandidateKeyDoc = {
  name: string
  columns: string[]
}

export type QueryExample = {
  label: string
  body: unknown
}

export type TargetTableDoc = {
  target_schema: string
  target_table: string
  view_name: string
  source_system: string
  feed_type: string
  columns: TargetColumnDoc[]
  primary_key: string[]
  candidate_keys: CandidateKeyDoc[]
  examples: QueryExample[]
}

export type ReferenceSection = {
  title: string
  content_md: string
}

export type QueryDocsResponse = {
  endpoint: string
  system_tables: SystemTableDoc[]
  target_tables: TargetTableDoc[]
  request_schema: ReferenceSection[]
}

export async function getManual(): Promise<ManualResponse> {
  return (await api.get<ManualResponse>('/docs/manual')).data
}

export async function getQueryDocs(): Promise<QueryDocsResponse> {
  return (await api.get<QueryDocsResponse>('/docs/query')).data
}
