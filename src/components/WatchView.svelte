<script lang="ts">
  import { copyToClipboard, openExternalUrl } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type { WatchItem, WatchResponse } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import ItemThumb from "./ItemThumb.svelte";
  import Pagination from "./Pagination.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  type Item = WatchItem;
  type Watch = WatchResponse;
  type FilterMode = "all" | "hit" | "active" | "paused";

  let query = $state("");
  let results = $state<Item[]>([]);
  let highlightIdx = $state(0);
  let selected = $state<Item | null>(null);
  let price = $state(10);
  let rank = $state(0);

  let watches = $state<Watch[]>([]);
  let loading = $state(true);
  let error = $state("");
  let busy = $state(false);

  let filter = $state<FilterMode>("all");
  let tableQuery = $state("");
  let page = $state(1);
  let pageSize = $state(20);
  let frozenWatchIds = $state<string[] | null>(null);

  $effect(() => {
    void store.setActiveQueueScope("watch");
  });

  let editingId = $state<number | null>(null);
  let editPrice = $state(10);
  let editRank = $state(0);

  function isHit(w: Watch): boolean {
    return w.enabled && w.price !== null && w.price <= w.max_price;
  }

  let summary = $derived.by(() => {
    let hit = 0;
    let active = 0;
    let paused = 0;
    for (const w of watches) {
      if (!w.enabled) paused += 1;
      else active += 1;
      if (isHit(w)) hit += 1;
    }
    return { total: watches.length, hit, active, paused };
  });

  $effect(() => {
    store.watchTriggeredCount = summary.hit;
  });

  let sortedWatches = $derived.by(() => {
    const q = tableQuery.trim().toLowerCase();
    return watches
      .filter((w) => {
        if (filter === "hit" && !isHit(w)) return false;
        if (filter === "active" && !w.enabled) return false;
        if (filter === "paused" && w.enabled) return false;
        if (!q) return true;
        return (
          w.label.toLowerCase().includes(q) ||
          w.slug.toLowerCase().includes(q) ||
          (w.seller ?? "").toLowerCase().includes(q)
        );
      })
      .sort((a, b) => Number(isHit(b)) - Number(isHit(a)) || Number(b.enabled) - Number(a.enabled));
  });

  let filteredWatches = $derived(
    stabilizeOrderOnHover(sortedWatches, (w) => String(w.id), frozenWatchIds),
  );

  $effect(() => {
    void filter;
    void tableQuery;
    page = 1;
    frozenWatchIds = null;
  });

  let pagedWatches = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(filteredWatches.length / pageSize));
    const safePage = Math.max(1, Math.min(page, totalPages));
    const start = (safePage - 1) * pageSize;
    return filteredWatches.slice(start, start + pageSize);
  });

  $effect(() => {
    const q = query.trim();
    results = [];
    highlightIdx = 0;
    if (q.length < 2 || selected) return;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const items = await store.client.watchSearch(q);
        if (active) {
          results = items.slice(0, 8);
          highlightIdx = 0;
        }
      } catch (err) {
        if (active) error = String(err);
      }
    }, 220);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  $effect(() => {
    void store.watchRevision;
    let active = true;
    async function load() {
      try {
        const data = await store.client.watchlist();
        if (active) {
          watches = data;
          error = "";
          store.backfillWatchlist(data, false);
        }
      } catch (err) {
        if (active) error = String(err);
      } finally {
        if (active) loading = false;
      }
    }
    void load();
    return () => {
      active = false;
    };
  });

  function pickResult(item: Item): void {
    selected = item;
    query = item.label;
    rank = 0;
    results = [];
  }

  function onQueryKeydown(event: KeyboardEvent): void {
    if (results.length === 0) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      highlightIdx = (highlightIdx + 1) % results.length;
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      highlightIdx = (highlightIdx - 1 + results.length) % results.length;
    } else if (event.key === "Enter" && !selected) {
      event.preventDefault();
      const target = results[highlightIdx];
      if (target) pickResult(target);
    } else if (event.key === "Escape") {
      results = [];
    }
  }

  async function mutate(action: () => Promise<unknown>): Promise<void> {
    busy = true;
    error = "";
    try {
      await action();
      store.watchRevision++;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  function startEdit(w: Watch): void {
    editingId = w.id;
    editPrice = w.max_price;
    editRank = w.min_rank;
  }

  async function saveEdit(w: Watch): Promise<void> {
    await mutate(async () => {
      await store.client.watchAdd(w.slug, Math.max(1, Number(editPrice) || 1), Math.max(0, Number(editRank) || 0));
      editingId = null;
      store.pushToast(`Порог для «${w.label}» обновлён.`);
    });
  }
</script>

<div class="page">
  <div class="row wrap" style="margin-bottom: 14px;">
    <div>
      <h2 class="page-title">Желаемое (снайпер цен)</h2>
      <p class="page-sub">
        Отслеживает продавцов в игре 24/7 и присылает уведомление при падении цены до вашего порога.
      </p>
    </div>
    <div class="spacer"></div>
    <button
      class="sm"
      disabled={busy}
      onclick={() => {
        store.watchRevision++;
      }}
    >
      <Icon name="refresh" size={13} />
      <span>Обновить</span>
    </button>
  </div>

  <div class="metrics-strip" style="margin-bottom: 14px;">
    <div class="metric-cell">
      <div class="metric-label">Всего в списке</div>
      <div class="metric-value">{summary.total}</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">Цель достигнута</div>
      <div class={`metric-value ${summary.hit > 0 ? "positive" : ""}`}>{summary.hit}</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">Активных</div>
      <div class="metric-value">{summary.active}</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">На паузе</div>
      <div class="metric-value muted">{summary.paused}</div>
    </div>
  </div>

  <form
    class="panel add-panel"
    onsubmit={(event) => {
      event.preventDefault();
      const item = selected;
      if (!item) return;
      void mutate(async () => {
        await store.client.watchAdd(item.slug, Math.max(1, Number(price) || 1), Math.max(0, Number(rank) || 0));
        query = "";
        selected = null;
        store.pushToast(`Добавлено в «Желаемое»: ${item.label}`);
      });
    }}
  >
    <div class="add-row">
      <div class="autocomplete-wrap">
        <div class="search-box">
          <Icon name="search" size={14} />
          <input
            placeholder="Найти предмет (RU / EN)…"
            maxlength="100"
            bind:value={query}
            oninput={() => (selected = null)}
            onkeydown={onQueryKeydown}
          />
          {#if selected}
            <span class="pill high">Выбрано</span>
          {/if}
        </div>

        {#if results.length > 0 && !selected}
          <div class="dropdown" role="listbox">
            {#each results as item, idx (item.slug)}
              <button
                type="button"
                class="dropdown-item"
                class:highlighted={idx === highlightIdx}
                onclick={() => pickResult(item)}
              >
                <ItemThumb src={item.image_url} alt={item.label} size={22} />
                <span>{item.label}</span>
                <span class="spacer"></span>
                {#if item.max_rank}
                  <span class="pill">до R{item.max_rank}</span>
                {/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>

      <label class="inline-num">
        <span class="muted">До</span>
        <input type="number" required min="1" max="900000" bind:value={price} />
        <span class="muted">пл.</span>
      </label>

      {#if selected?.max_rank}
        <label class="inline-num">
          <span class="muted">Ранг ≥</span>
          <input type="number" required min="0" max={selected.max_rank} bind:value={rank} style="width: 64px;" />
        </label>
      {/if}

      <button type="submit" class="primary" disabled={busy || !selected}>
        <Icon name="plus" size={14} />
        <span>Отслеживать</span>
      </button>
    </div>
  </form>

  {#if error}
    <div class="err-banner">{error}</div>
  {/if}

  <div class="row wrap" style="margin: 14px 0 12px 0; gap: 8px;">
    <div class="segmented">
      <button class="seg-btn" class:active={filter === "all"} onclick={() => (filter = "all")}>
        Все ({summary.total})
      </button>
      <button class="seg-btn" class:active={filter === "hit"} onclick={() => (filter = "hit")}>
        Сработавшие ({summary.hit})
      </button>
      <button class="seg-btn" class:active={filter === "active"} onclick={() => (filter = "active")}>
        Активные ({summary.active})
      </button>
      <button class="seg-btn" class:active={filter === "paused"} onclick={() => (filter = "paused")}>
        Пауза ({summary.paused})
      </button>
    </div>

    <div class="spacer"></div>

    <button
      class="sm ghost"
      disabled={busy || watches.length === 0 || Boolean(store.scopeProgress("watch"))}
      onclick={() => {
        store.backfillWatchlist(watches, true);
      }}
    >
      <Icon name="refresh" size={13} />
      <span>
        {#if store.scopeProgress("watch")}
          Проверка {store.scopeProgress("watch")!.done}/{store.scopeProgress("watch")!.total}…
        {:else}
          Проверить сейчас
        {/if}
      </span>
    </button>

    <div class="search-box" style="width: 240px;">
      <Icon name="search" size={13} />
      <input
        type="search"
        data-page-search
        placeholder="Фильтр по списку…"
        bind:value={tableQuery}
      />
    </div>
  </div>

  <WfmQueueBar scope="watch" label="Проверка продавцов из списка желаемого" />

  {#if loading}
    <div class="skeleton-stack">
      <div class="skeleton-line"></div>
      <div class="skeleton-line"></div>
      <div class="skeleton-line"></div>
    </div>
  {:else if filteredWatches.length === 0}
    <div class="empty-state">
      {#if watches.length === 0}
        Список пуст. Выберите предмет выше, укажите максимальную цену в платине и нажмите «Отслеживать».
      {:else}
        Нет позиций под выбранный фильтр.
      {/if}
    </div>
  {:else}
    <div
      class="table-box"
      role="region"
      aria-label="Список желаемого"
      onmouseenter={() => {
        frozenWatchIds = sortedWatches.map((w) => String(w.id));
      }}
      onmouseleave={() => {
        frozenWatchIds = null;
      }}
    >
      <table>
        <thead>
          <tr>
            <th>Предмет</th>
            <th>Цель</th>
            <th>Мин. ранг</th>
            <th>Лучшее в игре</th>
            <th style="text-align: right;">Действия</th>
          </tr>
        </thead>
        <tbody>
          {#each pagedWatches as w (w.id)}
            {@const hit = isHit(w)}
            {@const isQueued = w.enabled && store.wfmQueuedSlugs.has(w.slug)}
            {@const cellState = resolveCellPriceState({
              hasValue: w.price !== null,
              priceUpdatedAt: w.price_updated_at,
              isQueued,
            })}
            <tr class:hit-row={hit} class:paused-row={!w.enabled}>
              <td>
                <div class="row" style="gap: 9px;">
                  <ItemThumb src={w.image_url} alt={w.label} size={32} />
                  <div style="min-width: 0;">
                    <div class="row wrap" style="gap: 6px;">
                      <strong style="font-weight: 500;">{w.label}</strong>
                      {#if hit}
                        <span class="pill high">Цель достигнута</span>
                      {:else if !w.enabled}
                        <span class="pill">Пауза</span>
                      {/if}
                    </div>
                    <div class="muted mono" style="font-size: 11px;">{w.slug}</div>
                  </div>
                </div>
              </td>

              <td class="num">
                {#if editingId === w.id}
                  <input
                    type="number"
                    min="1"
                    max="900000"
                    bind:value={editPrice}
                    style="width: 82px; padding: 3px 6px;"
                  />
                {:else}
                  <strong>≤ {w.max_price} пл.</strong>
                {/if}
              </td>

              <td class="num">
                {#if editingId === w.id}
                  <input
                    type="number"
                    min="0"
                    max="10"
                    bind:value={editRank}
                    style="width: 58px; padding: 3px 6px;"
                  />
                {:else if w.min_rank > 0}
                  <span class="pill">R{w.min_rank}+</span>
                {:else}
                  <span class="muted">Любой</span>
                {/if}
              </td>

              <td class="num">
                {#if cellState === "loading"}
                  <span class="cell-skeleton"></span>
                {:else if w.price !== null}
                  <div
                    class={hit ? "positive" : ""}
                    class:stale-val={cellState === "refreshing_stale"}
                    style="font-weight: 600;"
                  >
                    {w.price} пл.
                    {#if w.price > w.max_price}
                      <span class="muted" style="font-weight: 400; font-size: 11px;">
                        (+{w.price - w.max_price})
                      </span>
                    {/if}
                    {#if cellState === "refreshing_stale"}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </div>
                  {#if w.seller}
                    <div class="muted" style="font-size: 11px;">{w.seller}</div>
                  {/if}
                {:else if cellState === "empty_checked"}
                  <span class="muted">Нет в игре</span>
                {:else}
                  <span class="muted">—</span>
                {/if}
              </td>

              <td style="text-align: right;">
                <div class="row" style="justify-content: flex-end; gap: 5px;">
                  {#if editingId === w.id}
                    <button
                      class="primary sm"
                      disabled={busy}
                      onclick={() => void saveEdit(w)}
                    >
                      <Icon name="check" size={12} />
                      <span>Сохранить</span>
                    </button>
                    <button class="sm ghost" onclick={() => (editingId = null)}>
                      Отмена
                    </button>
                  {:else}
                    <button
                      class={`sm ${hit ? "primary" : ""}`}
                      disabled={!w.whisper}
                      title={w.whisper || "Нет активного продавца в игре"}
                      onclick={() =>
                        void mutate(async () => {
                          await copyToClipboard(w.whisper!);
                          store.pushToast("Команда /w скопирована.");
                        })}
                    >
                      <Icon name="copy" size={12} />
                      <span>/w</span>
                    </button>
                    <button
                      class="icon-btn ghost"
                      title="Изменить порог цены или ранг"
                      aria-label="Изменить порог"
                      onclick={() => startEdit(w)}
                    >
                      <Icon name="edit" size={13} />
                    </button>
                    <button
                      class="icon-btn ghost"
                      title="Открыть на Warframe Market"
                      aria-label="Открыть на Warframe Market"
                      onclick={() =>
                        void openExternalUrl(`https://warframe.market/items/${encodeURIComponent(w.slug)}`)}
                    >
                      <Icon name="external" size={13} />
                    </button>
                    <button
                      class="sm ghost"
                      disabled={busy}
                      onclick={() => mutate(() => store.client.watchUpdate(w.id, !w.enabled))}
                    >
                      {w.enabled ? "Пауза" : "Включить"}
                    </button>
                    <button
                      class="icon-btn danger"
                      title="Удалить из «Желаемого»"
                      aria-label="Удалить"
                      disabled={busy}
                      onclick={() => mutate(() => store.client.watchUpdate(w.id))}
                    >
                      <Icon name="trash" size={13} />
                    </button>
                  {/if}
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>

      <Pagination
        total={filteredWatches.length}
        bind:page
        bind:pageSize
      />
    </div>
  {/if}
</div>

<style>
  .add-panel {
    position: relative;
  }

  .add-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .autocomplete-wrap {
    position: relative;
    flex: 1;
    min-width: 260px;
  }

  .dropdown {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 4px);
    z-index: 20;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.55);
    max-height: 260px;
    overflow: auto;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .dropdown-item {
    width: 100%;
    justify-content: flex-start;
    border: none;
    background: transparent;
    padding: 7px 10px;
    text-align: left;
    font-size: 12px;
  }

  .dropdown-item:hover,
  .dropdown-item.highlighted {
    background: var(--bg-hover);
  }

  .inline-num {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }

  .inline-num input {
    width: 88px;
  }

  .err-banner {
    margin-top: 10px;
    padding: 9px 12px;
    border-radius: var(--radius);
    border: 1px solid rgba(248, 113, 113, 0.35);
    background: rgba(248, 113, 113, 0.08);
    color: var(--negative);
    font-size: 12px;
  }

  tr.hit-row {
    background: rgba(52, 211, 153, 0.06);
  }

  tr.hit-row:hover {
    background: rgba(52, 211, 153, 0.1);
  }

  tr.paused-row {
    opacity: 0.62;
  }
</style>
