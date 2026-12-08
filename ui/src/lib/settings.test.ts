import { describe, expect, it } from 'vitest'

import { character, fromEvent, keyLabel, label, losesCharacter, parse } from './hotkey'
import { texts } from './i18n'
import { addSpoken, orderLanguages, removeSpoken } from './languages'
import { estimateTokens, MAX_TOKENS } from './vocabulary'

const key = (code: string, mods: Partial<Record<'ctrl' | 'alt' | 'shift' | 'meta', boolean>> = {}) => ({
  code,
  ctrlKey: !!mods.ctrl,
  altKey: !!mods.alt,
  shiftKey: !!mods.shift,
  metaKey: !!mods.meta,
})

describe('hotkey', () => {
  it('is the physical code, with modifiers in a fixed order', () => {
    expect(fromEvent(key('Pause'))).toBe('Pause')
    expect(fromEvent(key('KeyD', { shift: true, ctrl: true }))).toBe('Control+Shift+KeyD')
    expect(fromEvent(key('F13', { meta: true, alt: true }))).toBe('Alt+Super+F13')
  })

  it('waits for a key after modifiers', () => {
    expect(fromEvent(key('ControlLeft', { ctrl: true }))).toBeNull()
    expect(fromEvent(key('ShiftRight', { shift: true }))).toBeNull()
    expect(fromEvent(key('MetaLeft', { meta: true }))).toBeNull()
  })

  it('parses what it writes, and the Rust spellings', () => {
    expect(parse('Control+Shift+KeyD')).toEqual({ mods: ['Control', 'Shift'], code: 'KeyD' })
    expect(parse('ctrl+super+Pause')).toEqual({ mods: ['Control', 'Super'], code: 'Pause' })
    expect(parse('Pause')).toEqual({ mods: [], code: 'Pause' })
  })

  it('reads well in each language and OS', () => {
    const it_ = texts('it').keys
    const en = texts('en').keys
    expect(label('Pause', 'windows', it_)).toBe('Pausa')
    expect(label('Pause', 'windows', en)).toBe('Pause')
    expect(label('Shift+Control+KeyD', 'windows', it_)).toBe('Ctrl + Maiusc + D')
    expect(label('Super+Digit1', 'linux', en)).toBe('Super + 1')
    expect(label('Control+Shift+KeyD', 'macos', en)).toBe('⌃ ⇧ D')
    expect(label('CapsLock', 'macos', it_)).toBe('Bloc Maiusc')
    expect(keyLabel('ArrowUp', en)).toBe('↑')
    expect(keyLabel('Numpad5', en)).toBe('Num 5')
  })

  it("names a key by what it types in the user's layout", () => {
    const italian = new Map([
      ['Semicolon', 'ò'],
      ['KeyD', 'd'],
    ])
    expect(label('Semicolon', 'windows', texts('it').keys, italian)).toBe('Ò')
    expect(character('Semicolon', italian)).toBe('ò')
    expect(character('Pause', italian)).toBeNull()
  })

  it('falls back to the key that was pressed without a layout map', () => {
    expect(character('Semicolon', undefined, { code: 'Semicolon', key: 'ò' })).toBe('ò')
    expect(character('Semicolon', undefined, { code: 'KeyA', key: 'a' })).toBeNull()
    expect(character('Pause', undefined, { code: 'Pause', key: 'Pause' })).toBeNull()
  })

  it('warns only when the character is lost', () => {
    expect(losesCharacter('Semicolon', 'ò')).toBe(true)
    expect(losesCharacter('Shift+Semicolon', 'ò')).toBe(true)
    expect(losesCharacter('Control+Semicolon', 'ò')).toBe(false)
    expect(losesCharacter('Pause', null)).toBe(false)
  })
})

describe('vocabulary', () => {
  it('counts nothing for nothing', () => {
    expect(estimateTokens('')).toBe(0)
    expect(estimateTokens('   \n')).toBe(0)
  })

  it('counts words and punctuation', () => {
    expect(estimateTokens('Tauri')).toBe(2)
    expect(estimateTokens('Tauri, Svelte')).toBe(5)
    expect(estimateTokens('a b c')).toBe(3)
  })

  it('grows with the text', () => {
    const terms = 'Kubernetes, pull request, Claude Code, Svelte, Tauri, '
    const short = estimateTokens(terms)
    expect(estimateTokens(terms.repeat(2))).toBeGreaterThan(short)
    expect(estimateTokens(terms.repeat(20))).toBeGreaterThan(MAX_TOKENS)
  })

  it('counts accented letters as the bytes they take', () => {
    expect(estimateTokens('perché')).toBeGreaterThanOrEqual(estimateTokens('perche'))
  })
})

describe('languages', () => {
  it('puts Italian and English first, then the rest by name', () => {
    const ordered = orderLanguages(['en', 'zh', 'de', 'it', 'fr'], 'it')
    expect(ordered.map((l) => l.code)).toEqual(['it', 'en', 'zh', 'fr', 'de'])
    expect(ordered[0].name).toBe('Italiano')
    expect(ordered[2].name).toBe('Cinese')
  })

  it('names them in the interface language', () => {
    const ordered = orderLanguages(['en', 'de', 'it'], 'en')
    expect(ordered.map((l) => l.name)).toEqual(['Italian', 'English', 'German'])
  })

  it('keeps codes Intl does not know', () => {
    const ordered = orderLanguages(['it', 'en', 'jw', 'xx'], 'en')
    expect(ordered.find((l) => l.code === 'jw')?.name).toBe('Javanese')
    expect(ordered.find((l) => l.code === 'xx')?.name).toBe('xx')
  })
})

describe('spoken languages', () => {
  it('adds a language once, at the end', () => {
    expect(addSpoken(['it', 'en'], 'de')).toEqual(['it', 'en', 'de'])
    expect(addSpoken(['it', 'en'], 'en')).toEqual(['it', 'en'])
  })

  it('removes a language, but never the last one', () => {
    expect(removeSpoken(['it', 'en'], 'it')).toEqual(['en'])
    expect(removeSpoken(['en'], 'en')).toEqual(['en'])
  })
})
