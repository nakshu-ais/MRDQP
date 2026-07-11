import { api } from './client'

export type FeedTypeConfig = {
  feed_config_id: number
  source_system: string
  feed_type: string
  file_format: string
  delimiter: string | null
  header_row_number: number
  naming_pattern: string | null
  max_file_size_bytes: number | null
  max_record_count: number | null
  duplicate_load_mode: string
  allow_reload: number
  allow_feed_id_reuse: number
  retention_days: number
  downstream_consumption: number
  active_flag: number
  created_at: string
  created_by: string | null
  drop_folder_path: string | null
  auto_ingest_mode: string
}

export type TargetSchemaConfig = {
  schema_id: number
  source_system: string
  feed_type: string
  target_schema: string
  target_table: string
  load_sequence: number
  active_flag: number
  effective_date: string
  expiry_date: string | null
  is_staging: number
}

export type FieldMappingConfig = {
  mapping_id: number
  source_system: string
  feed_type: string
  schema_id: number
  mapping_group: string
  source_column: string
  target_column: string
  data_type: string
  mandatory_flag: number
  default_value: string | null
  transformation_rule: string | null
  effective_date: string
  expiry_date: string | null
  mapping_version: number
  active_flag: number
}

export type KeyMappingConfig = {
  key_mapping_id: number
  schema_id: number
  key_type: string
  key_name: string
  column_name: string
  key_sequence: number
  active_flag: number
  effective_date: string
}

export type ValidationRuleConfig = {
  rule_id: number
  source_system: string
  feed_type: string
  rule_name: string
  scope: string
  rule_type: string
  parameters: string | null
  severity: string
  schema_id: number | null
  version: number
  active_flag: number
}

const crud = <T>(path: string) => ({
  list: async (params?: Record<string, string | number | undefined>): Promise<T[]> =>
    (await api.get<T[]>(path, { params })).data,
  get: async (id: number): Promise<T> => (await api.get<T>(`${path}/${id}`)).data,
  create: async (body: Partial<T>): Promise<T> => (await api.post<T>(path, body)).data,
  update: async (id: number, body: Partial<T>): Promise<T> => (await api.put<T>(`${path}/${id}`, body)).data,
  deactivate: async (id: number): Promise<void> => {
    await api.delete(`${path}/${id}`)
  },
})

export const feedTypesApi = crud<FeedTypeConfig>('/configs/feed-types')
export const targetSchemasApi = crud<TargetSchemaConfig>('/configs/target-schemas')
export const fieldMappingsApi = crud<FieldMappingConfig>('/configs/field-mappings')
export const keyMappingsApi = crud<KeyMappingConfig>('/configs/key-mappings')
export const validationRulesApi = crud<ValidationRuleConfig>('/configs/validation-rules')
