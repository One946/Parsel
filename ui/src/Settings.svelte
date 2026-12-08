<script lang="ts" module>
  function pasteLabel(keys: string): string {
    switch (keys) {
      case 'ctrl+v':
        return 'Ctrl + V'
      case 'ctrl+shift+v':
        return 'Ctrl + Shift + V'
      case 'shift+insert':
        return 'Shift + Ins'
      case 'cmd+v':
        return '⌘V'
      default:
        return keys
    }
  }
</script>

<script lang="ts">
  // The settings window (#15, #26). Every change is saved and applied at
  // once; the hotkey when its capture is confirmed, the vocabulary when its
  // field loses focus.

  import { onMount } from 'svelte'
  import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
  import {
    commands,
    type InsertMode,
    type Mode,
    type PasteKeys,
    type Settings,
    type SettingsView_Serialize,
    type UiLanguage,
  } from './lib/bindings'
  import HotkeyField from './HotkeyField.svelte'
  import ModelSection from './ModelSection.svelte'
  import { texts } from './lib/i18n'
  import { addSpoken, languageName, orderLanguages, removeSpoken } from './lib/languages'
  import { estimateTokens, MAX_TOKENS } from './lib/vocabulary'

  type Section = 'dictation' | 'insertion' | 'model' | 'general'
  const SECTIONS: Section[] = ['dictation', 'insertion', 'model', 'general']
  const SYSTEM_MIC = 'system-default'

  let view = $state<SettingsView_Serialize | null>(null)
  let section = $state<Section>(sectionFrom(location.hash) ?? 'dictation')
  let microphones = $state<string[]>([])
  let version = $state('')
  let layout = $state<ReadonlyMap<string, string> | undefined>()
  let vocabulary = $state('')
  let spokenToAdd = $state('')
  let confirmingReset = $state(false)
  let actionError = $state<string | null>(null)

  const t = $derived(texts(view?.lang ?? 'en'))
  const languages = $derived(view ? orderLanguages(view.languages, view.lang) : [])
  const tokens = $derived(estimateTokens(vocabulary))
  const pastePresets = $derived<PasteKeys[]>(
    view?.os === 'macos' ? ['cmd+v'] : ['ctrl+v', 'ctrl+shift+v', 'shift+insert'],
  )
  const micMissing = $derived(
    !!view &&
      view.settings.dictation.microphone !== SYSTEM_MIC &&
      !microphones.includes(view.settings.dictation.microphone),
  )

  function sectionFrom(hash: string): Section | null {
    const s = hash.replace('#', '') as Section
    return SECTIONS.includes(s) ? s : null
  }

  function show(next: SettingsView_Serialize) {
    view = next
    vocabulary = next.settings.dictation.vocabulary
    document.documentElement.lang = next.lang
  }

  async function refresh() {
    show(await commands.getSettings())
    microphones = await commands.listMicrophones()
  }

  /** Saves a change to the settings. */
  async function change(edit: (s: Settings) => void) {
    if (!view) return
    const next = $state.snapshot(view.settings) as Settings
    edit(next)
    show(await commands.saveSettings(next))
  }

  function saveVocabulary() {
    if (view && vocabulary !== view.settings.dictation.vocabulary) {
      void change((s) => (s.dictation.vocabulary = vocabulary))
    }
  }

  async function reset() {
    confirmingReset = false
    show(await commands.resetSettings())
  }

  async function run(action: () => Promise<unknown>) {
    actionError = null
    try {
      await action()
    } catch (e) {
      actionError = String(e)
    }
  }

  onMount(() => {
    void refresh()
    void commands.appVersion().then((v) => (version = v))
    const keyboard = (navigator as { keyboard?: { getLayoutMap?: () => Promise<ReadonlyMap<string, string>> } }).keyboard
    keyboard?.getLayoutMap?.().then((m) => (layout = m)).catch(() => {})

    const win = getCurrentWebviewWindow()
    const unlisten = [
      win.listen<string>('show-section', (e) => {
        section = sectionFrom(e.payload) ?? section
      }),
      // Back from the tray: devices may have come and gone.
      win.onFocusChanged(({ payload: focused }) => {
        if (focused) void refresh()
      }),
    ]
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

{#if view}
  {@const s = view.settings}
  <div class="window">
    <nav>
      {#each SECTIONS as id (id)}
        <button
          type="button"
          class:active={section === id}
          aria-current={section === id ? 'page' : undefined}
          onclick={() => (section = id)}
        >
          {t.sections[id]}
        </button>
      {/each}
    </nav>

    <main>
      {#if view.backup}
        <div class="banner" role="alert">
          <p>{t.backup(view.backup)}</p>
          <button type="button" onclick={() => commands.dismissNotice().then(refresh)}>{t.ok}</button>
        </div>
      {/if}
      {#if view.save_error}
        <div class="banner error" role="alert"><p>{t.saveError(view.save_error)}</p></div>
      {/if}

      <h1>{t.sections[section]}</h1>

      {#if section === 'dictation'}
        <section>
          <h2>{t.hotkey}</h2>
          <HotkeyField
            hotkey={s.dictation.hotkey}
            defaultHotkey={view.defaults.dictation.hotkey}
            registerError={view.hotkey_error}
            os={view.os}
            {t}
            {layout}
            onchange={show}
          />
        </section>

        <section>
          <h2>{t.mode}</h2>
          {#each ['hybrid', 'push-to-talk', 'toggle'] as const as mode (mode)}
            <label class="choice">
              <input
                type="radio"
                name="mode"
                checked={s.dictation.mode === mode}
                onchange={() => change((n) => (n.dictation.mode = mode as Mode))}
              />
              <span><strong>{t.modes[mode][0]}</strong><small>{t.modes[mode][1]}</small></span>
            </label>
          {/each}
        </section>

        <section>
          <h2><label for="language">{t.language}</label></h2>
          <select
            id="language"
            value={s.dictation.language}
            onchange={(e) => change((n) => (n.dictation.language = e.currentTarget.value))}
          >
            <option value="auto">{t.languageAuto}</option>
            {#each languages as l, i (l.code)}
              {#if i === 2}<option disabled>──────────</option>{/if}
              <option value={l.code}>{l.name}</option>
            {/each}
          </select>
          <p class="hint">{t.languageNote}</p>
          {#if s.dictation.language === 'auto'}
            <h3><label for="spoken-add">{t.spoken}</label></h3>
            <div class="chips">
              {#each s.dictation.spoken_languages as code (code)}
                <span class="chip">
                  {languageName(code, view.lang)}
                  <button
                    type="button"
                    aria-label={t.spokenRemove(languageName(code, view.lang))}
                    disabled={s.dictation.spoken_languages.length === 1}
                    onclick={() =>
                      change(
                        (n) =>
                          (n.dictation.spoken_languages = removeSpoken(
                            n.dictation.spoken_languages,
                            code,
                          )),
                      )}>×</button
                  >
                </span>
              {/each}
              <!-- Choosing only selects; the button adds. On Windows a closed
                   select fires `change` on every arrow key, which would add
                   each language passed over. -->
              <select id="spoken-add" bind:value={spokenToAdd}>
                <option value="">{t.spokenChoose}</option>
                {#each languages.filter((l) => !s.dictation.spoken_languages.includes(l.code)) as l (l.code)}
                  <option value={l.code}>{l.name}</option>
                {/each}
              </select>
              <button
                type="button"
                disabled={!spokenToAdd}
                onclick={() => {
                  const code = spokenToAdd
                  spokenToAdd = ''
                  void change(
                    (n) =>
                      (n.dictation.spoken_languages = addSpoken(
                        n.dictation.spoken_languages,
                        code,
                      )),
                  )
                }}>{t.spokenAdd}</button
              >
            </div>
            <p class="hint">{t.spokenHint}</p>
          {/if}
        </section>

        <section>
          <h2><label for="vocabulary">{t.vocabulary}</label></h2>
          <textarea
            id="vocabulary"
            rows="3"
            placeholder={t.vocabularyPlaceholder}
            bind:value={vocabulary}
            onblur={saveVocabulary}
          ></textarea>
          <p class="hint split">
            <span>{t.vocabularyHint}</span>
            <span class:over={tokens > MAX_TOKENS}>{t.vocabularyTokens(tokens, MAX_TOKENS)}</span>
          </p>
          {#if tokens > MAX_TOKENS}
            <p class="warning">{t.vocabularyTooLong(MAX_TOKENS)}</p>
          {/if}
        </section>

        <section>
          <h2><label for="microphone">{t.microphone}</label></h2>
          <select
            id="microphone"
            value={s.dictation.microphone}
            onchange={(e) => change((n) => (n.dictation.microphone = e.currentTarget.value))}
          >
            <option value={SYSTEM_MIC}>{t.microphoneSystem}</option>
            {#each microphones as mic (mic)}
              <option value={mic}>{mic}</option>
            {/each}
            {#if micMissing}
              <option value={s.dictation.microphone}>
                {t.microphoneMissingOption(s.dictation.microphone)}
              </option>
            {/if}
          </select>
          {#if micMissing}
            <p class="warning">{t.microphoneMissing}</p>
          {/if}
        </section>

        <section>
          <h2>{t.sound}</h2>
          <label class="check">
            <input
              type="checkbox"
              checked={s.dictation.sound}
              onchange={(e) => change((n) => (n.dictation.sound = e.currentTarget.checked))}
            />
            {t.soundLabel}
          </label>
        </section>
      {:else if section === 'insertion'}
        <section>
          <h2>{t.insertMode}</h2>
          {#each ['paste', 'type', 'clipboard-only'] as const as mode (mode)}
            <label class="choice">
              <input
                type="radio"
                name="insert-mode"
                checked={s.insertion.mode === mode}
                onchange={() => change((n) => (n.insertion.mode = mode as InsertMode))}
              />
              <span><strong>{t.insertModes[mode][0]}</strong><small>{t.insertModes[mode][1]}</small></span>
            </label>
          {/each}
        </section>

        {#if s.insertion.mode === 'paste'}
          <section>
            <h2><label for="paste-shortcut">{t.pasteShortcut}</label></h2>
            <select
              id="paste-shortcut"
              value={s.insertion.paste_shortcut}
              onchange={(e) =>
                change((n) => (n.insertion.paste_shortcut = e.currentTarget.value as PasteKeys))}
            >
              {#each pastePresets as keys (keys)}
                <option value={keys}>{pasteLabel(keys)}</option>
              {/each}
            </select>
          </section>
        {/if}

        <section>
          <h2>{t.autoEnter}</h2>
          <label class="check">
            <input
              type="checkbox"
              checked={s.insertion.auto_enter}
              onchange={(e) => change((n) => (n.insertion.auto_enter = e.currentTarget.checked))}
            />
            {t.autoEnterLabel}
          </label>
        </section>
      {:else if section === 'model'}
        <ModelSection {view} {t} {layout} {change} onsettings={show} />
      {:else}
        <section>
          <h2>{t.autostart}</h2>
          <label class="check">
            <input
              type="checkbox"
              checked={s.general.autostart}
              onchange={(e) => change((n) => (n.general.autostart = e.currentTarget.checked))}
            />
            {t.autostartLabel}
          </label>
        </section>

        <section>
          <h2><label for="ui-language">{t.uiLanguage}</label></h2>
          <select
            id="ui-language"
            value={s.general.ui_language}
            onchange={(e) =>
              change((n) => (n.general.ui_language = e.currentTarget.value as UiLanguage))}
          >
            {#each ['system', 'it', 'en'] as const as l (l)}
              <option value={l}>{t.uiLanguages[l]}</option>
            {/each}
          </select>
        </section>

        <section>
          <h2>{t.logs}</h2>
          <button type="button" class="secondary" onclick={() => run(commands.openLogs)}>
            {t.openLogs}
          </button>
        </section>

        <section>
          <h2>{t.reset}</h2>
          {#if confirmingReset}
            <div class="confirm" role="alertdialog" aria-label={t.reset}>
              <p>{t.resetConfirm}</p>
              <div class="row">
                <button type="button" class="secondary" onclick={() => (confirmingReset = false)}>
                  {t.cancel}
                </button>
                <button type="button" class="danger" onclick={reset}>{t.resetDo}</button>
              </div>
            </div>
          {:else}
            <button type="button" class="secondary" onclick={() => (confirmingReset = true)}>
              {t.reset}…
            </button>
          {/if}
        </section>

        <section class="about">
          <span>{t.version(version)}</span>
          <button type="button" class="link" onclick={() => run(commands.openRepo)}>{t.repo}</button>
        </section>
        {#if actionError}
          <p class="error" role="alert">{actionError}</p>
        {/if}
      {/if}
    </main>
  </div>
{/if}


<style>
  .window {
    display: grid;
    grid-template-columns: 180px 1fr;
    height: 100vh;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px 8px;
    background: var(--sidebar);
    border-right: 1px solid var(--border);
  }
  nav button {
    text-align: left;
    border: none;
    background: transparent;
    padding: 8px 12px;
    border-radius: 6px;
  }
  nav button:hover {
    background: var(--hover);
  }
  nav button.active {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: 600;
  }
  main {
    overflow-y: auto;
    padding: 20px 28px 32px;
  }
  h1 {
    font-size: 1.35rem;
    margin: 0 0 12px;
  }
  section {
    padding: 14px 0;
    border-bottom: 1px solid var(--border);
  }
  section:last-of-type {
    border-bottom: none;
  }
  h2 {
    font-size: 0.95rem;
    margin: 0 0 8px;
  }
  .choice {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 4px 0;
  }
  .choice span {
    display: flex;
    flex-direction: column;
  }
  .choice small {
    color: var(--muted);
  }
  h3 {
    font-size: 0.9rem;
    font-weight: 600;
    margin: 14px 0 6px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 10px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .chip button {
    border: none;
    background: transparent;
    color: inherit;
    padding: 0 6px;
    border-radius: 999px;
    line-height: 1.4;
  }
  .chip button:hover:not(:disabled) {
    background: var(--hover);
  }
  .chip button:disabled {
    opacity: 0.4;
  }
  .chips select {
    min-width: 0;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  select {
    min-width: 260px;
  }
  textarea {
    width: 100%;
    resize: vertical;
  }
  .split {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .over {
    color: var(--warning);
    font-weight: 600;
  }
  .banner {
    display: flex;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    margin-bottom: 12px;
    border-radius: 8px;
    background: var(--warning-soft);
    border: 1px solid var(--warning);
  }
  .banner.error {
    background: var(--error-soft);
    border-color: var(--error);
  }
  .banner p {
    margin: 0;
  }
  .confirm p {
    margin: 0 0 10px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .about {
    display: flex;
    gap: 16px;
    align-items: center;
    color: var(--muted);
  }
</style>
