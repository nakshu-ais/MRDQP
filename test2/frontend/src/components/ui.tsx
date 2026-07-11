// ============================================================================
// ui.tsx — shadcn-style primitives on Radix UI, styled by the "Soft Clay"
// design system in index.css (clay-select-*, clay-dialog-*, clay-overlay).
// These replace native <select>, window.confirm and window.prompt so every
// interaction is portal-rendered and theme-consistent instead of relying on
// browser chrome.
// ============================================================================
import { useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import * as Select from '@radix-ui/react-select'
import * as Dialog from '@radix-ui/react-dialog'
import * as AlertDialog from '@radix-ui/react-alert-dialog'

// Radix Select forbids items with value="" (it is reserved for "no selection"),
// but several pickers legitimately use '' as an option ("all", "— pick a … —").
// Map '' to a sentinel on the way in and back to '' on the way out.
const EMPTY = '__clay_empty__'

export type ClayOption = { value: string; label: string }

export function ClaySelect({
  value,
  onChange,
  options,
  placeholder,
  disabled,
}: {
  value: string
  onChange: (value: string) => void
  options: ClayOption[]
  placeholder?: string
  disabled?: boolean
}) {
  const hasEmptyOption = options.some((o) => o.value === '')
  const radixValue = value === '' && hasEmptyOption ? EMPTY : value
  return (
    <Select.Root
      value={radixValue}
      onValueChange={(v) => onChange(v === EMPTY ? '' : v)}
      disabled={disabled}
    >
      <Select.Trigger className="clay-select-trigger">
        <Select.Value placeholder={placeholder ?? 'Select…'} />
        <Select.Icon className="clay-select-icon">▾</Select.Icon>
      </Select.Trigger>
      <Select.Portal>
        <Select.Content className="clay-select-content" position="popper" sideOffset={6}>
          <Select.Viewport className="clay-select-viewport">
            {options.map((o) => (
              <Select.Item
                key={o.value === '' ? EMPTY : o.value}
                value={o.value === '' ? EMPTY : o.value}
                className="clay-select-item"
              >
                <Select.ItemText>{o.label}</Select.ItemText>
                <Select.ItemIndicator className="clay-select-check">✓</Select.ItemIndicator>
              </Select.Item>
            ))}
          </Select.Viewport>
        </Select.Content>
      </Select.Portal>
    </Select.Root>
  )
}

// Replacement for `if (window.confirm(...)) { … }` — wrap the action button:
//   <Confirm trigger={<button className="danger">Delete</button>}
//            title="Delete feed" description="…" confirmLabel="Delete"
//            tone="danger" onConfirm={doDelete} />
export function Confirm({
  trigger,
  title,
  description,
  confirmLabel = 'Confirm',
  cancelLabel = 'Cancel',
  tone,
  onConfirm,
}: {
  trigger: ReactElement
  title: string
  description?: ReactNode
  confirmLabel?: string
  cancelLabel?: string
  tone?: 'danger' | 'default'
  onConfirm: () => void | Promise<void>
}) {
  return (
    <AlertDialog.Root>
      <AlertDialog.Trigger asChild>{trigger}</AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="clay-overlay" />
        <AlertDialog.Content className="clay-dialog">
          <AlertDialog.Title className="clay-dialog-title">{title}</AlertDialog.Title>
          {description != null ? (
            <AlertDialog.Description className="clay-dialog-desc">{description}</AlertDialog.Description>
          ) : null}
          <div className="clay-dialog-actions">
            <AlertDialog.Cancel asChild>
              <button type="button" className="ghost">
                {cancelLabel}
              </button>
            </AlertDialog.Cancel>
            <AlertDialog.Action asChild>
              <button
                type="button"
                className={tone === 'danger' ? 'danger' : undefined}
                onClick={() => {
                  onConfirm()
                }}
              >
                {confirmLabel}
              </button>
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  )
}

// Replacement for `const v = window.prompt(...); if (!v) return; …` — a Dialog
// with a single text input. onSubmit only fires with a non-blank value
// (mirrors the null / empty-string guard every window.prompt call site had).
export function PromptDialog({
  trigger,
  title,
  label,
  placeholder,
  confirmLabel = 'Submit',
  cancelLabel = 'Cancel',
  tone,
  onSubmit,
}: {
  trigger: ReactElement
  title: string
  label?: string
  placeholder?: string
  confirmLabel?: string
  cancelLabel?: string
  tone?: 'danger' | 'default'
  onSubmit: (value: string) => void | Promise<void>
}) {
  const [open, setOpen] = useState(false)
  const [value, setValue] = useState('')

  function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!value.trim()) return
    setOpen(false)
    onSubmit(value)
  }

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        setOpen(o)
        if (o) setValue('')
      }}
    >
      <Dialog.Trigger asChild>{trigger}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="clay-overlay" />
        <Dialog.Content className="clay-dialog" aria-describedby={undefined}>
          <Dialog.Title className="clay-dialog-title">{title}</Dialog.Title>
          <form onSubmit={submit}>
            <label>
              {label}
              <input
                autoFocus
                value={value}
                placeholder={placeholder}
                onChange={(e) => setValue(e.target.value)}
              />
            </label>
            <div className="clay-dialog-actions">
              <Dialog.Close asChild>
                <button type="button" className="ghost">
                  {cancelLabel}
                </button>
              </Dialog.Close>
              <button type="submit" className={tone === 'danger' ? 'danger' : undefined} disabled={!value.trim()}>
                {confirmLabel}
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
