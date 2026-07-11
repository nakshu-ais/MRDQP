import { api } from './client'

export type User = {
  user_id: number
  username: string
  email: string
  display_name: string | null
  roles: string[]
}

export type LoginResponse = {
  token: string
  expires_at: string
  user: User
}

export async function login(username: string, password: string): Promise<LoginResponse> {
  const { data } = await api.post<LoginResponse>('/auth/login', { username, password })
  return data
}

export async function logout(): Promise<void> {
  await api.post('/auth/logout')
}

export async function me(): Promise<User> {
  const { data } = await api.get<User>('/auth/me')
  return data
}
