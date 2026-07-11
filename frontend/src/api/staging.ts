import { api } from './client'

export type PromoteResponse = {
  schema_id: number
  promoted: boolean
  rows_kept: number
}

export type DropResponse = {
  schema_id: number
  target_rows_deleted: number
  lineage_rows_deleted: number
  view_dropped: string
}

export async function promoteSchema(schemaId: number): Promise<PromoteResponse> {
  return (await api.post<PromoteResponse>(`/staging/${schemaId}/promote`)).data
}

export async function dropStaging(schemaId: number): Promise<DropResponse> {
  return (await api.post<DropResponse>(`/staging/${schemaId}/drop`)).data
}
