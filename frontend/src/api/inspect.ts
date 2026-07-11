import { api } from './client'

export type InspectResponse = {
  file_name: string
  file_size_bytes: number
  detected_delimiter: string
  headers: string[]
  sample_rows: string[][]
  total_data_rows: number
}

export async function inspectCsv(file: File): Promise<InspectResponse> {
  const fd = new FormData()
  fd.append('file', file)
  return (await api.post<InspectResponse>('/inspect/csv', fd, {
    headers: { 'Content-Type': 'multipart/form-data' },
  })).data
}
