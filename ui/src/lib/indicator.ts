// The Indicatore's texts (#6, #25), in Italian and English (#15). Kept apart
// from the settings window's, so the resident page stays small.

import type { IndicatorError, IndicatorView_Serialize as View, Lang } from './bindings'

/** The dot's colour: recording, working, done, nothing done, error. */
export type Tone = 'rec' | 'busy' | 'ok' | 'info' | 'err'

const it = {
  listening: 'In ascolto',
  latched: 'ripremi per finire, Esc annulla',
  holding: 'Esc annulla',
  left: (s: number) => `${s} s rimasti`,
  transcribing: 'Trascrivo…',
  waiting: 'Attendo il Motore…',
  inserted: '✓ Inserito',
  copied: (keys: string) => `Copiato negli appunti · incolla con ${keys}`,
  cancelled: 'Annullato',
  tooShort: 'Troppo breve',
  silence: 'Non ho sentito niente',
  errors: {
    'model-missing': 'Nessun modello: scaricalo nelle impostazioni',
    'no-microphone': 'Nessun microfono disponibile',
    'mic-unplugged': 'Microfono scollegato',
    'engine-failed': 'Trascrizione non riuscita',
    'insert-failed': 'Inserimento non riuscito',
  } satisfies Record<IndicatorError, string>,
}

const en: typeof it = {
  listening: 'Listening',
  latched: 'press again to finish, Esc cancels',
  holding: 'Esc cancels',
  left: (s) => `${s} s left`,
  transcribing: 'Transcribing…',
  waiting: 'Waiting for the engine…',
  inserted: '✓ Inserted',
  copied: (keys) => `Copied to the clipboard · paste with ${keys}`,
  cancelled: 'Cancelled',
  tooShort: 'Too short',
  silence: "Didn't hear anything",
  errors: {
    'model-missing': 'No model: download it in the settings',
    'no-microphone': 'No microphone available',
    'mic-unplugged': 'Microphone unplugged',
    'engine-failed': 'Transcription failed',
    'insert-failed': 'Insertion failed',
  },
}

/** `ms` as seconds with one decimal: "3,0 s" in Italian, "3.0 s" in English. */
export function seconds(ms: number, lang: Lang): string {
  return `${(Math.max(ms, 0) / 1000).toLocaleString(lang, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  })} s`
}

/**
 * The Indicatore's text. `elapsedMs` is how long it has been listening;
 * `pasteHint` the OS's paste shortcut.
 */
export function text(view: View, elapsedMs: number, lang: Lang, pasteHint: string): string {
  const t = lang === 'it' ? it : en
  switch (view.kind) {
    case 'listening': {
      const parts = [`${t.listening} ${seconds(elapsedMs, lang)}`]
      if (view.seconds_left != null) parts.push(t.left(view.seconds_left))
      parts.push(view.latched ? t.latched : t.holding)
      return parts.join(' · ')
    }
    case 'transcribing':
      return t.transcribing
    case 'waiting-for-engine':
      return t.waiting
    case 'inserted':
      return t.inserted
    case 'copied':
      return t.copied(pasteHint)
    case 'cancelled':
      return t.cancelled
    case 'too-short':
      return t.tooShort
    case 'silence':
      return t.silence
    case 'error':
      return t.errors[view.error]
  }
}

export function tone(view: View): Tone {
  switch (view.kind) {
    case 'listening':
      return 'rec'
    case 'transcribing':
    case 'waiting-for-engine':
      return 'busy'
    case 'inserted':
    case 'copied':
      return 'ok'
    case 'cancelled':
    case 'too-short':
    case 'silence':
      return 'info'
    case 'error':
      return 'err'
  }
}
