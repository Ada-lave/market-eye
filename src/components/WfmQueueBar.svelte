<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { formatQueueEta } from "../lib/wfmQueue";

  interface Props {
    scope: string;
    label?: string;
  }

  let { scope, label = "Загрузка цен Warframe Market" }: Props = $props();

  let progress = $derived(store.scopeProgress(scope));
  let pct = $derived(
    progress ? Math.min(100, Math.round((progress.done / Math.max(1, progress.total)) * 100)) : 0,
  );
  let scopeRemaining = $derived(progress ? Math.max(0, progress.total - progress.done) : 0);
  let scopeEtaSecs = $derived(
    Math.ceil((scopeRemaining * 450) / 1000) + store.wfmQueue.cooldown_secs,
  );
</script>

{#if progress}
  <div
    class="wfm-tab-bar panel"
    class:cooldown={store.wfmQueue.cooldown_secs > 0}
    class:paused={store.wfmQueue.paused}
  >
    <div class="row wrap" style="gap: 8px; font-size: 12px; margin-bottom: 6px;">
      {#if store.wfmQueue.cooldown_secs > 0}
        <span class="mini-spin warn"></span>
        <span class="gold">
          Лимит запросов WFM (HTTP 429) · пауза {store.wfmQueue.cooldown_secs} с, затем загрузка
          продолжится
        </span>
      {:else if store.wfmQueue.paused}
        <span class="mini-spin paused"></span>
        <span class="muted">Очередь загрузки цен на паузе</span>
        <button class="sm" type="button" onclick={() => void store.toggleQueuePaused()}>
          Продолжить
        </button>
      {:else}
        <span class="mini-spin"></span>
        <span class="muted">
          {label}
          {#if store.wfmQueue.current_label && store.wfmQueue.active_scope === scope}
            · <strong style="color: var(--text); font-weight: 500;">{store.wfmQueue.current_label}</strong>
          {/if}
        </span>
      {/if}
      <div class="spacer"></div>
      <span class="num mono muted" style="font-size: 11px;">
        {progress.done}/{progress.total}
        {#if !store.wfmQueue.paused && scopeRemaining > 0}
          · {formatQueueEta(scopeEtaSecs)}
        {/if}
      </span>
    </div>
    <div class="track">
      <div
        class="fill"
        class:warn={store.wfmQueue.cooldown_secs > 0}
        class:paused={store.wfmQueue.paused}
        style={`width: ${pct}%;`}
      ></div>
    </div>
  </div>
{/if}

<style>
  .wfm-tab-bar {
    padding: 9px 12px;
    margin-bottom: 12px;
  }

  .wfm-tab-bar.cooldown {
    border-color: rgba(217, 181, 102, 0.4);
  }

  .track {
    height: 4px;
    border-radius: 999px;
    background: var(--bg-surface);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    background: var(--info);
    border-radius: 999px;
    transition: width 0.25s ease;
  }

  .fill.warn {
    background: var(--gold);
  }

  .fill.paused {
    background: var(--text-subtle);
  }
</style>
