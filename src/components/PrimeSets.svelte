<script lang="ts">
  import { openExternalUrl } from "../lib/desktop";
  import { formatSigned } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import type { PrimeSetResponse } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import ItemThumb from "./ItemThumb.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  type PrimeSet = PrimeSetResponse;
  type SetFilter = "all" | "complete" | "profitable";

  let sets = $state<PrimeSet[]>([]);
  let loading = $state(true);
  let error = $state("");
  let refresh = $state(0);
  let forceRefresh = $state(false);
  let filter = $state<SetFilter>("all");
  let query = $state("");
  let frozenSlugs = $state<string[] | null>(null);

  let publishing = $state<PrimeSet | null>(null);
  let publishPrice = $state(10);
  let publishQty = $state(1);
  let publishVisible = $state(true);

  $effect(() => {
    void refresh;
    void store.setsRevision;
    void store.inventoryItems;
    let active = true;
    if (sets.length === 0) {
      loading = true;
    }
    error = "";
    const shouldForce = forceRefresh;
    forceRefresh = false;
    store.client
      .inventorySets(shouldForce)
      .then((data) => {
        if (active) sets = data;
      })
      .catch((err) => {
        if (active) error = String(err);
      })
      .finally(() => {
        if (active) loading = false;
      });
    return () => {
      active = false;
    };
  });

  let summary = $derived.by(() => {
    let complete = 0;
    let profitable = 0;
    for (const s of sets) {
      if (s.have === s.total) complete += 1;
      if ((s.delta ?? 0) > 0) profitable += 1;
    }
    return { total: sets.length, complete, profitable };
  });

  let sortedSets = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return sets.filter((s) => {
      if (filter === "complete" && s.have < s.total) return false;
      if (filter === "profitable" && (s.delta ?? 0) <= 0) return false;
      if (!q) return true;
      return (
        s.label.toLowerCase().includes(q) ||
        s.slug.toLowerCase().includes(q) ||
        s.parts.some((p) => p.label.toLowerCase().includes(q))
      );
    });
  });

  let visibleSets = $derived(
    stabilizeOrderOnHover(sortedSets, (s) => s.slug, frozenSlugs),
  );

  $effect(() => {
    void filter;
    void query;
    frozenSlugs = null;
  });

  function open(slug: string): void {
    void openExternalUrl("https://warframe.market/items/" + encodeURIComponent(slug));
  }

  function openPublish(set: PrimeSet): void {
    publishing = set;
    publishPrice = set.price && set.price > 0 ? set.price : 10;
    publishQty = 1;
    publishVisible = true;
  }

  async function confirmPublish(event: Event): Promise<void> {
    event.preventDefault();
    if (!publishing) return;
    const ok = await store.createWfmSellOrder({
      slug: publishing.slug,
      name: publishing.label,
      platinum: Math.max(1, Number(publishPrice) || 1),
      quantity: Math.max(1, Number(publishQty) || 1),
      visible: publishVisible,
    });
    if (ok) publishing = null;
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && publishing) publishing = null;
  }}
/>

<div class="row wrap" style="margin: 0 0 12px 0; gap: 8px;">
  <div class="segmented">
    <button class="seg-btn" class:active={filter === "all"} onclick={() => (filter = "all")}>
      Все ({summary.total})
    </button>
    <button
      class="seg-btn"
      class:active={filter === "complete"}
      onclick={() => (filter = "complete")}
    >
      Собранные ({summary.complete})
    </button>
    <button
      class="seg-btn"
      class:active={filter === "profitable"}
      onclick={() => (filter = "profitable")}
    >
      Выгодные ({summary.profitable})
    </button>
  </div>

  <div class="search-box" style="width: 220px;">
    <Icon name="search" size={13} />
    <input
      type="search"
      data-page-search
      placeholder="Поиск сета или детали…"
      bind:value={query}
    />
  </div>

  <div class="spacer"></div>

  <button
    class="sm"
    disabled={loading || Boolean(store.scopeProgress("sets"))}
    onclick={() => {
      forceRefresh = true;
      refresh++;
    }}
  >
    <Icon name="refresh" size={13} />
    <span>
      {#if store.scopeProgress("sets")}
        Цены: {store.scopeProgress("sets")!.done}/{store.scopeProgress("sets")!.total}
      {:else if loading}
        Обновление…
      {:else}
        Обновить цены
      {/if}
    </span>
  </button>
</div>

<WfmQueueBar scope="sets" label="Загрузка составов и цен Прайм-сетов" />

<p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
  Показывает собранные сеты и сеты, которым не хватает 1–2 деталей. Выгода считается как цена сета минус стоимость своих деталей и докупки.
</p>

{#if loading}
  <div class="skeleton-stack">
    <div class="skeleton-line"></div>
    <div class="skeleton-line"></div>
    <div class="skeleton-line"></div>
  </div>
{:else if error}
  <div class="err-banner">{error}</div>
{:else if visibleSets.length === 0}
  <div class="empty-state">
    {#if sets.length === 0}
      Пока нет сетов, которым не хватает двух деталей или меньше. Отсканируйте инвентарь через <span class="kbd">F10</span>.
    {:else}
      Нет сетов под выбранный фильтр.
    {/if}
  </div>
{:else}
  <div
    class="sets-list"
    role="region"
    aria-label="Список Прайм-сетов"
    onmouseenter={() => {
      frozenSlugs = sortedSets.map((s) => s.slug);
    }}
    onmouseleave={() => {
      frozenSlugs = null;
    }}
  >
    {#each visibleSets as set (set.slug)}
      {@const complete = set.have === set.total}
      {@const delta = set.delta}
      {@const listed = store.wfmSellBySlug.get(set.slug)}
      {@const setQueued = store.wfmQueuedSlugs.has(set.slug)}
      {@const anyPartQueued = set.parts.some((p) => store.wfmQueuedSlugs.has(p.slug))}
      {@const setPriceState = resolveCellPriceState({
        hasValue: set.price !== null,
        priceSource: set.price_source,
        priceUpdatedAt: set.price_updated_at,
        isQueued: setQueued,
      })}
      <div class="panel set-card" class:complete-card={complete}>
        <div class="row wrap" style="gap: 8px;">
          <ItemThumb src={set.image_url} alt={set.label} size={38} />
          <strong style="font-size: 13px;">{set.label}</strong>
          <span class={`pill ${complete ? "high" : "mid"}`}>
            {complete ? `Собран · ${set.have}/${set.total}` : `${set.have}/${set.total}`}
          </span>
          {#if listed}
            <span class="pill high">На WFM: {listed.platinum} пл.</span>
          {/if}
          <div class="spacer"></div>
          {#if complete && store.wfmConnected}
            <button
              class="primary sm"
              disabled={store.wfmMutatingId === set.slug}
              onclick={() => openPublish(set)}
            >
              <Icon name="tag" size={12} />
              <span>Выставить сет</span>
            </button>
          {/if}
          <button class="sm" onclick={() => open(set.slug)}>
            <Icon name="external" size={12} />
            <span>WFM</span>
          </button>
        </div>

        <div class="set-metrics num">
          <div class="set-stat">
            <span class="muted">Свои детали</span>
            {#if set.separate === null && anyPartQueued}
              <span class="cell-skeleton sm"></span>
            {:else}
              <strong>{set.separate !== null ? `${set.separate} пл.` : "—"}</strong>
            {/if}
          </div>
          <div class="set-stat">
            <span class="muted">Докупить</span>
            {#if set.cost === null && anyPartQueued}
              <span class="cell-skeleton sm"></span>
            {:else}
              <strong>{set.cost !== null ? `${set.cost} пл.` : complete ? "0 пл." : "—"}</strong>
            {/if}
          </div>
          <div class="set-stat">
            <span class="muted">Цена сета</span>
            {#if setPriceState === "loading"}
              <span class="cell-skeleton sm"></span>
            {:else if set.price !== null}
              <strong class="gold" class:stale-val={setPriceState === "refreshing_stale"}>
                {set.price} пл.
                {#if set.price_source === "stats_48h"}
                  <span class="tag-48h" title="Медиана сделок за 48ч">48ч</span>
                {/if}
                {#if setPriceState === "refreshing_stale"}
                  <span
                    class="mini-spin"
                    class:paused={store.wfmQueue.paused}
                    class:warn={store.wfmQueue.cooldown_secs > 0}
                  ></span>
                {/if}
              </strong>
            {:else if setPriceState === "empty_checked"}
              <span class="muted" style="font-size: 11px;">Нет сделок</span>
            {:else}
              <strong class="gold">—</strong>
            {/if}
          </div>
          <div class="set-stat">
            <span class="muted">Выгода сборки</span>
            {#if delta === null && (setQueued || anyPartQueued)}
              <span class="cell-skeleton sm"></span>
            {:else}
              <strong
                class={delta === null ? "muted" : delta > 0 ? "positive" : delta < 0 ? "negative" : ""}
              >
                {delta !== null ? `${formatSigned(delta)} пл.` : "—"}
              </strong>
            {/if}
          </div>
        </div>

        <div class="parts-grid">
          {#each set.parts as part}
            {@const missing = part.owned < part.needed}
            {@const partState = resolveCellPriceState({
              hasValue: part.price !== null,
              priceSource: part.price_source,
              priceUpdatedAt: part.price_updated_at,
              isQueued: store.wfmQueuedSlugs.has(part.slug),
            })}
            <button
              type="button"
              class="part-chip"
              class:missing
              onclick={() => open(part.slug)}
              title={missing ? "Открыть на WFM для докупки" : "Открыть на WFM"}
            >
              <span class="part-status">{missing ? "Купить" : "✓"}</span>
              <ItemThumb src={part.image_url} alt={part.label} size={18} />
              <span class="part-label">{part.label}</span>
              <span class="num muted">{part.owned}/{part.needed}</span>
              <span class="num part-price">
                {#if partState === "loading"}
                  <span class="cell-skeleton sm"></span>
                {:else if part.price !== null}
                  <span class:stale-val={partState === "refreshing_stale"}>
                    {part.price} пл.
                    {#if part.price_source === "stats_48h"}
                      <span class="tag-48h">48ч</span>
                    {/if}
                    {#if partState === "refreshing_stale"}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </span>
                {:else if partState === "empty_checked"}
                  <span class="muted">нет</span>
                {:else}
                  —
                {/if}
              </span>
            </button>
          {/each}
        </div>
      </div>
    {/each}
  </div>
{/if}

{#if publishing}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) publishing = null;
    }}
  >
    <form class="modal" onsubmit={confirmPublish}>
      <div class="row" style="margin-bottom: 12px;">
        <strong style="font-size: 14px;">Выставить сет на WFM</strong>
        <div class="spacer"></div>
        <button
          type="button"
          class="icon-btn ghost"
          aria-label="Закрыть"
          onclick={() => (publishing = null)}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
      <div class="muted" style="font-size: 12px; margin-bottom: 12px;">
        {publishing.label}
      </div>
      <div class="modal-fields">
        <label class="field">
          <span class="muted">Цена (пл.)</span>
          <input type="number" min="1" max="900000" required bind:value={publishPrice} />
        </label>
        <label class="field">
          <span class="muted">Количество</span>
          <input type="number" min="1" max="99" required bind:value={publishQty} />
        </label>
      </div>
      <label class="row" style="margin: 12px 0; font-size: 12px; cursor: pointer;">
        <input type="checkbox" bind:checked={publishVisible} />
        <span>Видимый ордер</span>
      </label>
      <div class="row" style="justify-content: flex-end; gap: 8px;">
        <button type="button" class="ghost" onclick={() => (publishing = null)}>Отмена</button>
        <button type="submit" class="primary" disabled={store.wfmMutatingId === publishing.slug}>
          Опубликовать
        </button>
      </div>
    </form>
  </div>
{/if}

<style>
  .sets-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .set-card.complete-card {
    border-color: rgba(52, 211, 153, 0.35);
  }

  .set-metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 8px;
    margin: 10px 0;
  }

  .set-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 10px;
    border-radius: var(--radius);
    background: var(--bg);
    border: 1px solid var(--border);
    font-size: 12px;
  }

  .parts-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .part-chip {
    font-size: 11px;
    padding: 4px 8px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    gap: 6px;
  }

  .part-chip.missing {
    border-color: rgba(217, 181, 102, 0.4);
    background: rgba(217, 181, 102, 0.08);
  }

  .part-status {
    font-weight: 600;
    color: var(--positive);
  }

  .part-chip.missing .part-status {
    color: var(--gold);
  }

  .part-price {
    font-weight: 600;
  }

  .err-banner {
    padding: 10px 12px;
    border-radius: var(--radius);
    border: 1px solid rgba(248, 113, 113, 0.35);
    background: rgba(248, 113, 113, 0.08);
    color: var(--negative);
    font-size: 12px;
  }

  .modal-fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
  }
</style>
