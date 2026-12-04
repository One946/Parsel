// Hotkeys as the settings write them: a physical key code (KeyboardEvent.code)
// with optional modifiers, joined by "+": "Pause", "Control+Shift+KeyD".

import type { Os } from './bindings'

export const MODIFIERS = ['Control', 'Alt', 'Shift', 'Super'] as const
export type Modifier = (typeof MODIFIERS)[number]

const MODIFIER_CODES = new Set([
  'ControlLeft',
  'ControlRight',
  'AltLeft',
  'AltRight',
  'ShiftLeft',
  'ShiftRight',
  'MetaLeft',
  'MetaRight',
  'OSLeft',
  'OSRight',
])

export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code)
}

type KeyLike = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>

/** The hotkey a key press makes, or null for a modifier alone. */
export function fromEvent(e: KeyLike): string | null {
  if (!e.code || isModifierCode(e.code)) return null
  const mods: Modifier[] = []
  if (e.ctrlKey) mods.push('Control')
  if (e.altKey) mods.push('Alt')
  if (e.shiftKey) mods.push('Shift')
  if (e.metaKey) mods.push('Super')
  return [...mods, e.code].join('+')
}

export function parse(hotkey: string): { mods: Modifier[]; code: string } {
  const parts = hotkey.split('+').map((p) => p.trim())
  const code = parts.pop() ?? ''
  const mods = parts
    .map((p): Modifier | null => {
      switch (p.toLowerCase()) {
        case 'control':
        case 'ctrl':
          return 'Control'
        case 'alt':
        case 'option':
          return 'Alt'
        case 'shift':
          return 'Shift'
        case 'super':
        case 'cmd':
        case 'command':
        case 'meta':
          return 'Super'
        default:
          return null
      }
    })
    .filter((m): m is Modifier => m !== null)
  return { mods, code }
}

const MAC_MODIFIERS: Record<Modifier, string> = {
  Control: '⌃',
  Alt: '⌥',
  Shift: '⇧',
  Super: '⌘',
}

function modifierLabel(m: Modifier, os: Os, names: Record<string, string>): string {
  if (os === 'macos') return MAC_MODIFIERS[m]
  if (m === 'Super') return os === 'windows' ? 'Win' : 'Super'
  return names[m] ?? m
}

const ARROWS: Record<string, string> = {
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
}

/** A readable name for a key code: "KeyD" is "D", "Pause" is "Pausa". */
export function keyLabel(
  code: string,
  names: Record<string, string>,
  layout?: ReadonlyMap<string, string>,
): string {
  // The layout map only has the keys that type characters.
  const typed = layout?.get(code)
  if (typed && typed.trim()) return typed.toUpperCase()
  if (names[code]) return names[code]
  if (ARROWS[code]) return ARROWS[code]
  let m = /^Key([A-Z])$/.exec(code)
  if (m) return m[1]
  m = /^Digit(\d)$/.exec(code)
  if (m) return m[1]
  m = /^Numpad(.+)$/.exec(code)
  if (m) return `Num ${m[1]}`
  return code
}

/** How the settings window shows a hotkey: "Ctrl + Maiusc + D", "⌘ ⇧ D". */
export function label(
  hotkey: string,
  os: Os,
  names: Record<string, string>,
  layout?: ReadonlyMap<string, string>,
): string {
  const { mods, code } = parse(hotkey)
  const parts = [
    ...MODIFIERS.filter((m) => mods.includes(m)).map((m) => modifierLabel(m, os, names)),
    keyLabel(code, names, layout),
  ]
  return parts.join(os === 'macos' ? ' ' : ' + ')
}

/**
 * The character the hotkey's key types in the user's layout, if it types one:
 * from the layout map when the webview has one, else from the key press that
 * set it.
 */
export function character(
  hotkey: string,
  layout?: ReadonlyMap<string, string>,
  pressed?: { code: string; key: string },
): string | null {
  const { code } = parse(hotkey)
  const fromLayout = layout?.get(code)
  if (fromLayout && [...fromLayout].length === 1) return fromLayout
  if (pressed && pressed.code === code && [...pressed.key].length === 1) return pressed.key
  if (code === 'Space') return ' '
  return null
}

/**
 * Whether the hotkey takes a key that types a character: with no modifiers
 * (or Shift alone) the character can no longer be typed.
 */
export function losesCharacter(hotkey: string, char: string | null): boolean {
  if (char === null) return false
  const { mods } = parse(hotkey)
  return mods.every((m) => m === 'Shift')
}
