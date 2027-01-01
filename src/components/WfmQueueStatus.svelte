<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { QUEUE_SCOPE_LABELS, formatQueueEta } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";

  let open = $state(false);

  let q = $derived(store.wfmQueue);
  let active = $derived(q.remaining > 0 || q.cooldown_secs > 0);
  let visible = $derived(active || store.wfmQueueDoneFlash);
  let pct = $derived(
    q.total > 0 ? Math.min(100, Math.round((q.done / Math.max(1, q.total)) * 100)) : 0,
  );

  $effect(() => {
    if (!visible) {
      open = false;
    }
  });

  function onWindowClick(): void {
    open = false;
  }

  function onWindowKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape" && open) {
      open = false;
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

{#if visible}
  <div class="wfm-q-host">
    {#if active}
      <button
        type="button"
        class="wfm-q-pill"
        class:cooldown={q.cooldown_secs > 0}
        class:paused={q.paused}
        title="Показать детали очереди запросов Warframe Market"
        onclick={(e) => {
          e.stopPropagation();
          open = !open;
        }}
      >
        {#if q.cooldown_secs > 0}
          <span class="mini-spin warn"></span>
          <span>Лимит WFM · пауза {q.cooldown_secs} с ({q.done}/{q.total})</span>
        {:else if q.paused}
          <span class="mini-spin paused"></span>
          <span>WFM на паузе · {q.done}/{q.total}</span>
        {:else}
          <span class="mini-spin"></span>
          <span>WFM · {q.done}/{q.total} ({formatQueueEta(q.eta_secs)})</span>
        {/if}
      </button>
    {:else}
      <span class="wfm-q-done">
        <Icon name="check" size={11} />
        <span>WFM · цены загружены</span>
      </span>
    {/if}

    {#if open && active}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="wfm-q-popover" onclick={(e) => e.stopPropagation()}>
        <div class="row" style="margin-bottom: 8px;">
          <strong style="font-size: 12px;">Очередь Warframe Market</strong>
          <div class="spacer"></div>
          <span class="pill mono" style="font-size: 10px;">~2.5 запр./с</span>
        </div>

        {#if q.cooldown_secs > 0}
          <div class="cooldown-note">
            WFM ограничил частоту запросов (HTTP 429). Автоматическое продолжение через
            <strong class="mono">{q.cooldown_secs} с</strong>.
          </div>
        {/if}

        {#if q.current_label && !q.paused && q.cooldown_secs === 0}
          <div class="current-line muted">
            Сейчас: <strong style="color: var(--text); font-weight: 500;">{q.current_label}</strong>
          </div>
        {/if}

        <div class="row" style="font-size: 11px; margin-bottom: 4px;">
          <span class="muted">Общий прогресс</span>
          <div class="spacer"></div>
          <span class="mono num">
            {q.done}/{q.total}
            {#if !q.paused && q.remaining > 0}
              · {formatQueueEta(q.eta_secs)}
            {/if}
          </span>
        </div>
        <div class="pop-track" style="margin-bottom: 10px;">
          <div
            class="pop-fill"
            class:warn={q.cooldown_secs > 0}
            class:paused={q.paused}
            style={`width: ${pct}%;`}
          ></div>
        </div>

        {#if q.scopes.length > 0}
          <div class="scopes-list">
            {#each q.scopes as sc (sc.scope)}
              {@const scPct = Math.min(100, Math.round((sc.done / Math.max(1, sc.total)) * 100))}
              {@const isPriority = sc.scope === q.active_scope && sc.done < sc.total}
              <div class="scope-row">
                <div class="row" style="font-size: 11px; margin-bottom: 3px;">
                  <span>{QUEUE_SCOPE_LABELS[sc.scope] ?? sc.scope}</span>
                  {#if isPriority}
                    <span class="prio-tag">приоритет</span>
                  {/if}
                  <div class="spacer"></div>
                  <span class="mono num muted">{sc.done}/{sc.total}</span>
                </div>
                <div class="pop-track sm">
                  <div class="pop-fill" style={`width: ${scPct}%;`}></div>
                </div>
              </div>
            {/each}
          </div>
        {/if}

        <div class="row" style="margin-top: 10px; justify-content: flex-end; gap: 6px;">
          <button
            type="button"
            class="sm"
            onclick={() => void store.toggleQueuePaused()}
          >
            {q.paused ? "Продолжить" : "Пауза"}
          </button>
          <button
            type="button"
            class="sm danger"
            onclick={() => {
              open = false;
              void store.clearWfmQueue(false);
            }}
          >
            Очистить очередь
          </button>
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .wfm-q-host {
    position: relative;
    display: inline-flex;
    align-items: center;
  }

  .wfm-q-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 1px 8px;
    height: 20px;
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    border-radius: 999px;
    border: 1px solid rgba(122, 184, 255, 0.35);
    background: rgba(122, 184, 255, 0.1);
    color: var(--info);
  }

  .wfm-q-pill:hover {
    background: rgba(122, 184, 255, 0.18);
    border-color: rgba(122, 184, 255, 0.55);
  }

  .wfm-q-pill.cooldown {
    border-color: rgba(217, 181, 102, 0.45);
    background: rgba(217, 181, 102, 0.12);
    color: var(--gold);
  }

  .wfm-q-pill.paused {
    border-color: var(--border-strong);
    background: var(--bg-surface);
    color: var(--text-muted);
  }

  .wfm-q-done {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--positive);
  }

  .wfm-q-popover {
    position: absolute;
    left: 0;
    bottom: calc(100% + 8px);
    width: 300px;
    padding: 12px 14px;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.6);
    z-index: 60;
    color: var(--text);
  }

  .cooldown-note {
    padding: 7px 9px;
    margin-bottom: 8px;
    border-radius: var(--radius);
    border: 1px solid rgba(217, 181, 102, 0.35);
    background: rgba(217, 181, 102, 0.08);
    color: var(--gold);
    font-size: 11px;
    line-height: 1.35;
  }

  .current-line {
    font-size: 11px;
    margin-bottom: 8px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pop-track {
    height: 5px;
    border-radius: 999px;
    background: var(--bg-surface);
    overflow: hidden;
  }

  .pop-track.sm {
    height: 3px;
  }

  .pop-fill {
    height: 100%;
    background: var(--info);
    border-radius: 999px;
    transition: width 0.25s ease;
  }

  .pop-fill.warn {
    background: var(--gold);
  }

  .pop-fill.paused {
    background: var(--text-subtle);
  }

  .scopes-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }

  .prio-tag {
    font-size: 10px;
    padding: 0 5px;
    border-radius: 3px;
    color: var(--info);
    background: rgba(122, 184, 255, 0.12);
    border: 1px solid rgba(122, 184, 255, 0.28);
  }
</style>
