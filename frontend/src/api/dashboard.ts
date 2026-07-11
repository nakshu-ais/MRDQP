import { api } from './client'

export async function dashboard() {
  return (await api.get('/dashboard')).data as {
    files_uploaded_today: number
    successful_loads_today: number
    failed_loads_today: number
    reverted_feeds_today: number
    pending_validation: number
    records_loaded_today: number
    validation_errors_today: number
    validation_warnings_today: number
    active_feeds_total: number
    last_activity: string | null
  }
}

export async function metrics() {
  return (await api.get('/admin/metrics')).data
}
