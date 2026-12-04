<script lang="ts">
  // The Modello section (#14, #15, #27): the welcome box on the first run,
  // the catalog with each model's state and buttons, the Motore's backend,
  // "Libera la VRAM dopo" and the models folder. The app pushes every change
  // (and a download's progress) as a `models-view` event.

  import { onMount } from 'svelte'
  import {
    commands,
    events,
    type Failure,
    type ModelState,
    type ModelView,
    type ModelsView_Serialize,
    type Settings,
    type SettingsView_Serialize,
    type UnloadAfter,
  } from './lib/bindings'
  import { label } from './lib/hotkey'
  import type { Texts } from './lib/i18n'
  import {
    actions,
    disabled,
    downloading,
    formatSize,
    formatSpeed,
    percent,
    type Action,
  } from './lib/models'

  let {
    view,
    t,
    layout,
    change,
    onsettings,
  }: {
    view: SettingsView_Serialize
    t: Texts
    layout: ReadonlyMap<string, string> | undefined
    change: (edit: (s: Settings) => void) => Promise<void>
    onsettings: (view: SettingsView_Serialize) => void
  } = $props()

  let models = $state<ModelsView_Serialize | null>(null)
  let error = $state<string | null>(null)

  const lang = $derived(view.lang)
  const s = $derived(view.settings)
  const busy = $derived(!!models && downloading(models.models.map((m) => m.state)))
  const active = $derived(models?.models.find((m) => m.active))
  const hotkey = $derived(label(s.dictation.hotkey, view.os, t.keys, layout))
  const welcomeCanDownload = $derived(
    !!active && !busy && ['missing', 'partial', 'failed', 'corrupt'].includes(active.state.kind),
  )

  async function act(action: Action, model: ModelView) {
    error = null
    try {
      switch (action) {
        case 'download':
        case 'resume':
        case 'retry':
        case 'redownload':
          models = await commands.downloadModel(model.id)
          break
        case 'cancel':
          models = await commands.cancelDownload(model.id)
          break
        case 'use':
          models = await commands.useModel(model.id)
          break
        case 'delete':
          models = await commands.deleteModel(model.id)
          break
      }
    } catch (e) {
      error = String(e)
    }
  }

  async function finish() {
    onsettings(await commands.finishOnboarding())
  }

  async function openFolder() {
    error = null
    try {
      await commands.openModelsFolder()
    } catch (e) {
      error = String(e)
    }
  }

  function status(model: ModelView): string {
    const st: ModelState = model.state
    switch (st.kind) {
      case 'missing':
        return t.modelStates.missing
      case 'partial':
        return t.modelStates.partial(percent(st.bytes, model.size))
      case 'downloading':
        return t.modelStates.downloading(percent(st.bytes, model.size))
      case 'verifying':
        return t.modelStates.verifying
      case 'ready':
        return t.modelStates.ready
      case 'corrupt':
        return t.modelStates.corrupt
      case 'failed':
        return t.modelStates.failed
    }
  }

  function failure(f: Failure): string {
    switch (f.kind) {
      case 'no-space':
        return t.failures.noSpace(
          formatSize(f.needed_mb * 1_000_000, lang),
          formatSize(f.available_mb * 1_000_000, lang),
        )
      case 'network':
        return t.failures.network(f.message)
      case 'hash':
        return t.failures.hash
      case 'disk':
        return t.failures.disk(f.message)
    }
  }

  onMount(() => {
    void commands.getModels().then((m) => (models = m))
    const unlisten = events.modelsView.listen((e) => (models = e.payload))
    return () => void unlisten.then((f) => f())
  })
</script>

{#if !s.general.onboarding_done}
  <section class="welcome">
    <h2>{t.welcomeTitle}</h2>
    <p>{t.welcomeHint(hotkey)}</p>
    <label class="check">
      <input
        type="checkbox"
        checked={s.general.autostart}
        onchange={(e) => change((n) => (n.general.autostart = e.currentTarget.checked))}
      />
      {t.autostartLabel}
    </label>
    <div class="row spread">
      {#if active}
        <button
          type="button"
          class="primary"
          disabled={!welcomeCanDownload}
          onclick={() => act('download', active)}
        >
          {t.welcomeDownload(active.name, formatSize(active.size, lang))}
        </button>
      {/if}
      <button type="button" class="secondary" onclick={finish}>{t.done}</button>
    </div>
  </section>
{/if}

{#if models}
  {#if models.cpu_only && active}
    <p class="note">{t.cpuOnly(active.name)}</p>
  {/if}

  <section>
    <h2>{t.models}</h2>
    <ul class="models">
      {#each models.models as model (model.id)}
        {@const st = model.state}
        <li class:current={model.active}>
          <div class="head">
            <span class="name">
              {model.name}
              {#if model.active}<span class="badge">{t.activeModel}</span>{/if}
            </span>
            <span class="size">{formatSize(model.size, lang)}</span>
            <span class="buttons">
              {#each actions(st, model.active, busy) as action (action)}
                <button
                  type="button"
                  class={action === 'delete' || action === 'cancel' ? 'secondary' : 'primary'}
                  disabled={disabled(action, model.active)}
                  title={disabled(action, model.active) ? t.deleteActive : undefined}
                  onclick={() => act(action, model)}
                >
                  {t.modelActions[action]}
                </button>
              {/each}
            </span>
          </div>
          <div class="status">
            <span>{status(model)}</span>
            {#if st.kind === 'downloading'}
              <span class="muted">
                {formatSize(st.bytes, lang)} / {formatSize(model.size, lang)}
                {#if st.speed > 0}· {formatSpeed(st.speed, lang)}{/if}
              </span>
            {/if}
          </div>
          {#if st.kind === 'downloading' || st.kind === 'partial'}
            <progress max={model.size} value={st.bytes}></progress>
          {/if}
          {#if st.kind === 'downloading' && !model.active}
            <p class="hint">{t.switchesWhenDone}</p>
          {/if}
          {#if st.kind === 'failed'}
            <p class="warning">{failure(st.error)}</p>
            {#if st.error.kind === 'network'}
              <p class="hint">{t.manualDownload(model.file)}</p>
              <p class="hint url">{model.url}</p>
            {/if}
          {/if}
        </li>
      {/each}
    </ul>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </section>

  <section>
    <h2>{t.backend}</h2>
    <p>{models.backend ?? t.backendStarting}</p>
    {#if models.cuda_hint}
      <p class="hint">{t.cudaHint}</p>
    {/if}
  </section>

  <section>
    <h2><label for="unload-after">{t.unloadAfter}</label></h2>
    <select
      id="unload-after"
      value={s.model.unload_after}
      onchange={(e) =>
        change((n) => (n.model.unload_after = e.currentTarget.value as UnloadAfter))}
    >
      {#each ['never', '5m', '15m', '1h'] as const as u (u)}
        <option value={u}>{t.unloadOptions[u]}</option>
      {/each}
    </select>
    <p class="hint">{t.unloadHint}</p>
  </section>

  <section>
    <h2>{t.modelsFolder}</h2>
    <p class="hint url">{models.folder}</p>
    <button type="button" class="secondary" onclick={openFolder}>{t.openFolder}</button>
  </section>
{/if}

<style>
  .welcome {
    padding: 14px 16px;
    margin-bottom: 8px;
    border: 1px solid var(--accent);
    border-radius: 8px;
    background: var(--accent-soft);
  }
  .welcome p {
    margin: 0 0 10px;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-bottom: 12px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .spread {
    justify-content: space-between;
  }
  .note {
    margin: 0 0 8px;
    color: var(--muted);
  }
  .models {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .models li {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }
  .models li.current {
    border-color: var(--accent);
  }
  .head {
    display: flex;
    gap: 12px;
    align-items: center;
  }
  .name {
    font-weight: 600;
    flex: 1;
  }
  .badge {
    margin-left: 6px;
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 0.8rem;
    font-weight: 600;
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .size {
    color: var(--muted);
    min-width: 64px;
    text-align: right;
  }
  .buttons {
    display: flex;
    gap: 6px;
  }
  .status {
    display: flex;
    gap: 8px;
    margin-top: 4px;
    font-size: 0.9rem;
  }
  .muted {
    color: var(--muted);
  }
  progress {
    width: 100%;
    margin-top: 6px;
  }
  .url {
    user-select: text;
    word-break: break-all;
  }
  .models p {
    margin: 6px 0 0;
  }
</style>
