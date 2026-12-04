// The Modello section's logic (#14, #27): which buttons a model gets, and
// how sizes and speeds read.

import type { Lang, ModelState } from './bindings'

export type Action = 'download' | 'resume' | 'retry' | 'redownload' | 'cancel' | 'use' | 'delete'

/**
 * The buttons of a model in the list. `busy`: another model is downloading,
 * so starting one is not possible.
 */
export function actions(state: ModelState, active: boolean, busy: boolean): Action[] {
  const start = (a: Action): Action[] => (busy ? [] : [a])
  switch (state.kind) {
    case 'missing':
      return start('download')
    case 'partial':
      return [...start('resume'), 'cancel']
    case 'downloading':
      return ['cancel']
    case 'verifying':
      return []
    case 'ready':
      // Delete stays on the active model, disabled: see `disabled`.
      return active ? ['delete'] : ['use', 'delete']
    case 'corrupt':
      return start('redownload')
    case 'failed':
      return [...start('retry'), ...(state.bytes > 0 ? (['cancel'] as Action[]) : [])]
  }
}

/** The active model cannot be deleted: switch to another first. */
export function disabled(action: Action, active: boolean): boolean {
  return action === 'delete' && active
}

/** Some model is downloading. */
export function downloading(states: ModelState[]): boolean {
  return states.some((s) => s.kind === 'downloading')
}

/** How far a download got, 0–100. */
export function percent(bytes: number, size: number): number {
  return size > 0 ? Math.min(100, Math.floor((bytes * 100) / size)) : 0
}

const MB = 1_000_000

/** "886 MB", "1,2 GB": decimal units, as Hugging Face shows them. */
export function formatSize(bytes: number, lang: Lang): string {
  const n = new Intl.NumberFormat(lang, { maximumFractionDigits: 1 })
  if (bytes >= 1000 * MB) return `${n.format(bytes / (1000 * MB))} GB`
  if (bytes >= 10 * MB) return `${Math.round(bytes / MB)} MB`
  return `${n.format(bytes / MB)} MB`
}

/** "12,3 MB/s". */
export function formatSpeed(bytesPerSecond: number, lang: Lang): string {
  const n = new Intl.NumberFormat(lang, { maximumFractionDigits: 1, minimumFractionDigits: 1 })
  return `${n.format(bytesPerSecond / MB)} MB/s`
}
