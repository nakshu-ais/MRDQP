import type { ReactNode } from 'react'

const TONE: Record<string, string> = {
  UPLOADED: 'tone-info',
  VALIDATING: 'tone-info',
  VALIDATED: 'tone-good',
  VALIDATION_FAILED: 'tone-bad',
  LOADING: 'tone-info',
  LOAD_FAILED: 'tone-bad',
  LOADED: 'tone-good',
  CERTIFIED: 'tone-good',
  CONSUMED: 'tone-good',
  REVERTING: 'tone-warn',
  REVERTED: 'tone-bad',
  RELOADING: 'tone-info',
  RELOADED: 'tone-good',
  ARCHIVED: 'tone-mute',
  PASSED: 'tone-good',
  WARNING: 'tone-warn',
  FAILED: 'tone-bad',
  ERROR: 'tone-bad',
  ok: 'tone-good',
}

type Tone = 'good' | 'bad' | 'warn' | 'info' | 'mute'

export function Badge({
  value,
  children,
  tone,
}: {
  value?: string | null
  children?: ReactNode
  tone?: Tone
}) {
  const v = value ?? ''
  const cls = tone ? `tone-${tone}` : (TONE[v] ?? 'tone-mute')
  return <span className={`badge ${cls}`}>{children ?? v}</span>
}
