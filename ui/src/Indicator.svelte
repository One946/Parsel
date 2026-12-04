<script lang="ts">
  // The Indicatore (#25). The window is resident and hidden at rest; hidden,
  // this renders nothing and runs no timer, so WebView2 stays idle (#7).
  import { onMount } from 'svelte'

  import { events, type IndicatorUpdate_Serialize as Update } from './lib/bindings'
  import { text, tone } from './lib/indicator'

  let update = $state<Update | null>(null)
  /** When the current recording started, by this page's clock. */
  let since = $state(0)
  let now = $state(0)
  let timer: ReturnType<typeof setInterval> | undefined

  function receive(next: Update) {
    const listening = next.view?.kind === 'listening'
    if (listening && timer === undefined) {
      since = performance.now()
      now = since
      timer = setInterval(() => (now = performance.now()), 100)
    } else if (!listening) {
      stopTimer()
    }
    update = next
    document.documentElement.lang = next.lang
  }

  function stopTimer() {
    clearInterval(timer)
    timer = undefined
  }

  onMount(() => {
    const unlisten = events.indicatorUpdate.listen((e) => receive(e.payload))
    return () => {
      stopTimer()
      void unlisten.then((f) => f())
    }
  })
</script>

{#if update?.view}
  <div class="pill {tone(update.view)}" role="status">
    <span class="dot"></span>
    {text(update.view, now - since, update.lang, update.paste_hint)}
  </div>
{/if}

<style>
  :global(html),
  :global(body) {
    margin: 0;
    height: 100%;
    overflow: hidden;
    background: transparent;
    user-select: none;
    cursor: default;
  }

  :global(#app) {
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }

  /* Dark on any theme: it floats over whatever app is in front. */
  .pill {
    display: flex;
    align-items: center;
    gap: 8px;
    box-sizing: border-box;
    max-width: 100%;
    margin-bottom: 4px;
    padding: 7px 16px;
    border-radius: 999px;
    border: 1px solid rgb(255 255 255 / 0.15);
    background: rgb(20 22 28 / 0.92);
    color: #fff;
    font: 13px/1.3 system-ui, 'Segoe UI', -apple-system, 'Ubuntu', sans-serif;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dot {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #e5484d;
  }

  .rec .dot {
    animation: pulse 1.2s ease-in-out infinite;
  }
  .busy .dot {
    background: #f5a623;
  }
  .ok .dot {
    background: #30a46c;
  }
  .info .dot {
    background: #8a93a6;
  }
  .err .dot {
    background: #e5484d;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .rec .dot {
      animation: none;
    }
  }
</style>
