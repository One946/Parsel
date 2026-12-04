import { describe, expect, it } from 'vitest'

import { seconds, text, tone } from './indicator'

const listening = (latched: boolean, seconds_left: number | null = null) =>
  ({ kind: 'listening', latched, seconds_left }) as const

describe('indicator', () => {
  it('counts the seconds in the language', () => {
    expect(seconds(3000, 'it')).toBe('3,0 s')
    expect(seconds(12_345, 'en')).toBe('12.3 s')
  })

  it('says how to finish and cancel while listening (#6)', () => {
    expect(text(listening(false), 3000, 'it', 'Ctrl+V')).toBe('In ascolto 3,0 s · Esc annulla')
    expect(text(listening(true), 3000, 'it', 'Ctrl+V')).toBe(
      'In ascolto 3,0 s · ripremi per finire, Esc annulla',
    )
    expect(text(listening(true, 10), 50_000, 'it', 'Ctrl+V')).toBe(
      'In ascolto 50,0 s · 10 s rimasti · ripremi per finire, Esc annulla',
    )
    expect(text(listening(false), 1500, 'en', 'Ctrl+V')).toBe('Listening 1.5 s · Esc cancels')
  })

  it('names the paste shortcut in the Fallback appunti', () => {
    expect(text({ kind: 'copied' }, 0, 'it', 'Ctrl+V')).toBe(
      'Copiato negli appunti · incolla con Ctrl+V',
    )
    expect(text({ kind: 'copied' }, 0, 'en', '⌘V')).toBe('Copied to the clipboard · paste with ⌘V')
  })

  it('has a text and a tone for every outcome', () => {
    expect(text({ kind: 'inserted' }, 0, 'it', '')).toBe('✓ Inserito')
    expect(text({ kind: 'silence' }, 0, 'it', '')).toBe('Non ho sentito niente')
    expect(text({ kind: 'error', error: 'no-microphone' }, 0, 'it', '')).toBe(
      'Nessun microfono disponibile',
    )
    expect(tone({ kind: 'waiting-for-engine' })).toBe('busy')
    expect(tone({ kind: 'too-short' })).toBe('info')
    expect(tone({ kind: 'error', error: 'engine-failed' })).toBe('err')
  })
})
