<script lang="ts">
  // The hotkey field (#15): click, press a key. Esc cancels. While capturing,
  // the app lets the current hotkey through so the window can see it; a key
  // another app holds leaves the previous hotkey in place.

  import { onDestroy } from 'svelte'
  import { commands, type HotkeyError, type Os, type SettingsView_Serialize } from './lib/bindings'
  import { character, fromEvent, label, losesCharacter } from './lib/hotkey'
  import type { Texts } from './lib/i18n'

  let {
    hotkey,
    defaultHotkey,
    registerError,
    os,
    t,
    layout,
    onchange,
  }: {
    hotkey: string
    defaultHotkey: string
    registerError: HotkeyError | null
    os: Os
    t: Texts
    layout: ReadonlyMap<string, string> | undefined
    onchange: (view: SettingsView_Serialize) => void
  } = $props()

  let capturing = $state(false)
  let busy = $state(false)
  let error = $state<string | null>(null)
  /** The press that set the hotkey, for its character without a layout map. */
  let pressed = $state<{ code: string; key: string } | undefined>()

  const shown = $derived(label(hotkey, os, t.keys, layout))
  const char = $derived(character(hotkey, layout, pressed))
  const loses = $derived(losesCharacter(hotkey, char))

  async function start() {
    if (capturing || busy) return
    error = null
    capturing = true
    await commands.captureHotkey(true)
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('blur', cancel)
  }

  function stopListening() {
    capturing = false
    window.removeEventListener('keydown', onKey, true)
    window.removeEventListener('blur', cancel)
  }

  async function cancel() {
    if (!capturing) return
    stopListening()
    await commands.captureHotkey(false)
  }

  async function onKey(e: KeyboardEvent) {
    e.preventDefault()
    e.stopPropagation()
    if (e.repeat) return
    if (e.code === 'Escape') {
      await cancel()
      return
    }
    const next = fromEvent(e)
    if (next === null) return // a modifier: wait for the key
    stopListening()
    await apply(next, { code: e.code, key: e.key })
  }

  async function apply(next: string, press?: { code: string; key: string }) {
    const old = shown
    busy = true
    try {
      // Rejects with a HotkeyError; the previous hotkey is registered again.
      const view = await commands.setHotkey(next)
      error = null
      pressed = press
      onchange(view)
    } catch (e) {
      const reason = e as HotkeyError
      error = reason === 'occupied' ? t.hotkeyOccupied(old) : t.hotkeyInvalid(old)
    } finally {
      busy = false
    }
  }

  async function restoreDefault() {
    error = null
    await commands.captureHotkey(true)
    await apply(defaultHotkey)
  }

  onDestroy(() => {
    if (capturing) void cancel()
  })
</script>

<div class="hotkey">
  <div class="row">
    <button
      type="button"
      class="key"
      class:capturing
      disabled={busy}
      onclick={start}
      aria-live="polite"
    >
      {capturing ? t.hotkeyCapturing : shown}
    </button>
    <button
      type="button"
      class="secondary"
      disabled={busy || capturing || hotkey === defaultHotkey}
      onclick={restoreDefault}
    >
      {t.hotkeyReset}
    </button>
  </div>
  {#if char !== null && char.trim()}
    <p class="hint">
      {t.hotkeyCharacter(char)}{#if loses}. <strong>{t.hotkeyLosesCharacter}</strong>{/if}
    </p>
  {:else}
    <p class="hint">{t.hotkeyHint}</p>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {:else if registerError === 'occupied'}
    <p class="error" role="alert">{t.hotkeyNotRegistered}</p>
  {/if}
</div>

<style>
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .key {
    min-width: 220px;
    font-weight: 600;
    text-align: center;
  }
  .key.capturing {
    border-color: var(--accent);
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    font-weight: 400;
    color: var(--muted);
  }
</style>
