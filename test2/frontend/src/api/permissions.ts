import { api } from './client'

export type TablePermission = {
  permission_id: number
  role_id: number
  role_name: string
  target_schema: string
  target_table: string
  can_read: number
  can_write: number
  row_filter: string | null
}

export type Role = {
  role_id: number
  role_name: string
  description: string | null
}

export async function listTablePermissions() {
  return (await api.get<TablePermission[]>('/permissions/tables')).data
}

export async function listRoles() {
  return (await api.get<Role[]>('/permissions/roles')).data
}

export async function upsertTablePermission(body: {
  role_id: number
  target_schema: string
  target_table: string
  can_read: number
  can_write: number
  row_filter?: string | null
}) {
  return (await api.post<TablePermission>('/permissions/tables', body)).data
}

export async function deleteTablePermission(id: number) {
  await api.delete(`/permissions/tables/${id}`)
}
