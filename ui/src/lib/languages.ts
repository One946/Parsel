// The transcription languages for the menu: Italian and English first, then
// the rest of Whisper's in alphabetical order, named in the interface's
// language.

import type { Lang } from './bindings'

export const FIRST = ['it', 'en']

/** Codes Whisper uses that are not the BCP 47 ones Intl knows. */
const BCP47: Record<string, string> = { jw: 'jv' }

export function languageName(code: string, lang: Lang): string {
  let name: string | undefined
  try {
    name = new Intl.DisplayNames([lang], { type: 'language' }).of(BCP47[code] ?? code)
  } catch {
    name = undefined
  }
  if (!name || name === code) return code
  return name.charAt(0).toLocaleUpperCase(lang) + name.slice(1)
}

export function orderLanguages(codes: string[], lang: Lang): { code: string; name: string }[] {
  const named = codes.map((code) => ({ code, name: languageName(code, lang) }))
  const first = FIRST.flatMap((c) => named.filter((l) => l.code === c))
  const rest = named
    .filter((l) => !FIRST.includes(l.code))
    .sort((a, b) => a.name.localeCompare(b.name, lang))
  return [...first, ...rest]
}
