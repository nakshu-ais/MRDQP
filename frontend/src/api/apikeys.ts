import { api } from './client'

export type ApiKeyRow = {
  key_id: number
  user_id: number
  username: string
  name: string
  key_prefix: string
  created_at: string
  last_used_at: string | null
  revoked: number
}

export type GeneratedKey = {
  key_id: number
  name: string
  api_key: string
  key_prefix: string
}

export async function listApiKeys() {
  return (await api.get<ApiKeyRow[]>('/apikeys')).data
}

export async function generateApiKey(name: string) {
  return (await api.post<GeneratedKey>('/apikeys', { name })).data
}

export async function revokeApiKey(keyId: number) {
  await api.delete(`/apikeys/${keyId}`)
}
