import { api } from './client'

export type ValidationRun = {
  run_id: number
  feed_id: string
  started_at: string
  completed_at: string | null
  duration_ms: number | null
  overall_status: string
  total_records: number
  passed_records: number
  failed_records: number
  warning_records: number
  error_count: number
  warning_count: number
  executed_by: string
}

export type Finding = {
  finding_id: number
  run_id: number
  feed_id: string
  source_row_number: number | null
  schema_id: number | null
  source_column: string | null
  target_column: string | null
  rule_id: number | null
  rule_name: string
  severity: string
  message: string
}

export async function listRuns(feedId: string): Promise<ValidationRun[]> {
  return (await api.get<ValidationRun[]>(`/feeds/${feedId}/validations`)).data
}

export async function runValidation(feedId: string) {
  return (await api.post(`/feeds/${feedId}/validate`)).data as {
    run_id: number
    feed_id: string
    overall_status: string
    duration_ms: number
    summary: ValidationRun
  }
}

export async function findings(runId: number, params: Record<string, string | number> = {}) {
  return (await api.get<{ total: number; findings: Finding[] }>(
    `/validation-runs/${runId}/findings`,
    { params },
  )).data
}

export async function exportFindingsCsvUrl(runId: number): Promise<Blob> {
  const resp = await api.get(`/validation-runs/${runId}/findings.csv`, { responseType: 'blob' })
  return resp.data
}

export type RuleSummaryRow = {
  rule_id: number | null
  rule_name: string
  severity: string
  count: number
}

export async function ruleSummary(runId: number): Promise<RuleSummaryRow[]> {
  return (await api.get<RuleSummaryRow[]>(`/validation-runs/${runId}/rule-summary`)).data
}
