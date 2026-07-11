import { api } from './client'

export type ColumnEntry = {
  name: string
  data_type: string
  mandatory: boolean
  source_column: string
  transformation_rule: string | null
}

export type CandidateKey = {
  name: string
  columns: string[]
}

export type TableEntry = {
  schema_id: number
  source_system: string
  feed_type: string
  target_table: string
  view_name: string
  active_flag: number
  is_staging: number
  columns: ColumnEntry[]
  primary_key: string[]
  candidate_keys: CandidateKey[]
  active_rows: number
  reverted_rows: number
  total_rows: number
}

export type SchemaEntry = {
  target_schema: string
  tables: TableEntry[]
}

export type OverviewResponse = {
  schemas: SchemaEntry[]
  totals: {
    schema_count: number
    table_count: number
    active_target_rows: number
    reverted_target_rows: number
    lineage_rows: number
    staging_rows: number
  }
}

export async function getDbOverview(): Promise<OverviewResponse> {
  return (await api.get<OverviewResponse>('/db/overview')).data
}
