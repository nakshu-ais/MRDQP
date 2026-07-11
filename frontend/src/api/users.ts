import { api } from './client'

export type AppUser = {
  user_id: number
  username: string
  email: string
  display_name: string | null
  is_active: boolean
  locked_until: string | null
  last_login_at: string | null
  created_at: string
  roles: string[]
}

export async function listUsers() {
  return (await api.get<AppUser[]>('/users')).data
}

export async function createUser(body: {
  username: string
  email: string
  display_name?: string
  password: string
  roles: string[]
}) {
  return (await api.post<AppUser>('/users', body)).data
}

export async function updateUser(id: number, body: Partial<AppUser> & { roles?: string[] }) {
  return (await api.put<AppUser>(`/users/${id}`, body)).data
}

export async function resetPassword(id: number, new_password: string) {
  await api.post(`/users/${id}/password-reset`, { new_password })
}

export async function changeMyPassword(current_password: string, new_password: string) {
  await api.post('/users/me/password', { current_password, new_password })
}
