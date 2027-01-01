<script lang="ts">
  import { loadStoredJson, saveStoredJson } from "../lib/desktop";
  import { formatDate } from "../lib/format";
  import { formatHotkeyLabel, openExternalUrl } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type { UserRelicResponse, UserRelicSearchItemResponse } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import Pagination from "./Pagination.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  const TIER_LABELS: Record<string, string> = {
    Lith: "Лит",
    Meso: "Мезо",
    Neo: "Нео",
    Axi: "Акси",
  };

  type TierFilter = "all" | "Lith" | "Meso" | "Neo" | "Axi";
  type SortBy = "ev_radiant" | "ev_intact" | "sealed" | "max_drop" | "name";

  const viewKey = store.listKey("MyRelicsPanel");
  const saved = loadStoredJson<Partial<{tierFilter: TierFilter; vaultedOnly: boolean; sortBy: SortBy; pageSize: number}>>(viewKey, {});
  $effect(() => saveStoredJson(viewKey, { tierFilter, vaultedOnly, sortBy, pageSize }));

  let tierFilter = $state<TierFilter>(saved?.tierFilter ?? "all");
  let vaultedOnly = $state<boolean>(saved?.vaultedOnly ?? false);
  let sortBy = $state<SortBy>(saved?.sortBy ?? "ev_radiant");
  let page = $state(1);
  let pageSize = $state<number>(saved?.pageSize ?? 20);
  let frozenSlugs = $state<string[] | null>(null);

  $effect(() => {
    void store.setActiveQueueScope("relics");
    if (store.userRelics.length > 0) {
      store.backfillUserRelicsIfNeeded();
    }
  });

  let searchQuery = $state("");
  let searchResults = $state<UserRelicSearchItemResponse[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;

  function onSearchInput(value: string): void {
    searchQuery = value;
    if (searchTimer) clearTimeout(searchTimer);
    if (!value.trim()) {
      searchResults = [];
      return;
    }
    searchTimer = setTimeout(async () => {
      try {
        searchResults = await store.client.searchUserRelics(value, 10);
      } catch {
        searchResults = [];
      }
    }, 180);
  }

  async function addRelicFromSearch(item: UserRelicSearchItemResponse): Promise<void> {
    searchQuery = "";
    searchResults = [];
    store.selectedUserRelicSlug = item.slug;
    await store.evaluateUserRelicQueries([item.slug], { merge: true });
  }

  async function addRelicFromInput(): Promise<void> {
    const q = searchQuery.trim();
    if (!q) return;
    searchQuery = "";
    searchResults = [];
    const res = await store.evaluateUserRelicQueries([q], { merge: true });
    if (res && res.relics.length > 0) {
      store.selectedUserRelicSlug = res.relics[0].slug;
    } else if (res && res.relics.length === 0) {
      store.pushToast(`Реликвия «${q}» не найдена.`, "error");
    }
  }

  function rarityLabel(rarity: "common" | "uncommon" | "rare"): string {
    if (rarity === "rare") return "Золото";
    if (rarity === "uncommon") return "Серебро";
    return "Бронза";
  }

  function relicTitle(r: { tier: string; code: string }): string {
    return `${TIER_LABELS[r.tier] ?? r.tier} ${r.code}`;
  }

  function relicHasQueuedDrops(r: UserRelicResponse): boolean {
    return r.rewards.some((d) => !d.is_forma && Boolean(d.slug) && store.wfmQueuedSlugs.has(d.slug));
  }

  const sortedRelics = $derived.by(() => {
    const list = store.userRelics.filter((r) => {
      if (tierFilter !== "all" && r.tier !== tierFilter) return false;
      if (vaultedOnly && !r.vaulted) return false;
      return true;
    });

    const sorted = [...list];
    sorted.sort((a, b) => {
      if (sortBy === "ev_radiant") {
        return (b.ev_radiant ?? -1) - (a.ev_radiant ?? -1);
      }
      if (sortBy === "ev_intact") {
        return (b.ev_intact ?? -1) - (a.ev_intact ?? -1);
      }
      if (sortBy === "sealed") {
        return (b.sealed_plat ?? -1) - (a.sealed_plat ?? -1);
      }
      if (sortBy === "max_drop") {
        return (b.max_drop_plat ?? -1) - (a.max_drop_plat ?? -1);
      }
      return `${a.tier} ${a.code}`.localeCompare(`${b.tier} ${b.code}`);
    });
    return sorted;
  });

  const filteredRelics = $derived(
    stabilizeOrderOnHover(sortedRelics, (r) => r.slug, frozenSlugs),
  );

  $effect(() => {
    void tierFilter;
    void vaultedOnly;
    void sortBy;
    page = 1;
    frozenSlugs = null;
  });

  const pagedRelics = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(filteredRelics.length / pageSize));
    const safePage = Math.max(1, Math.min(page, totalPages));
    const start = (safePage - 1) * pageSize;
    return filteredRelics.slice(start, start + pageSize);
  });

  const selectedRelic = $derived.by(() => {
    if (!filteredRelics.length) return null;
    return (
      filteredRelics.find((r) => r.slug === store.selectedUserRelicSlug) ??
      pagedRelics[0] ??
      filteredRelics[0]
    );
  });

  const scanKeyLabel = $derived(formatHotkeyLabel(store.hotkeySettings.scanUserRelics));
</script>

<div class="my-relics-toolbar panel">
  <div class="row wrap" style="gap: 8px;">
    <button
      class="primary"
      disabled={store.userRelicsScanning || store.userRelicsEvaluating}
      onclick={() => void store.triggerUserRelicsScan()}
    >
      <Icon name="scan" size={14} />
      <span>
        {store.userRelicsScanning
          ? "Сканирование…"
          : `Сканировать консоль (${scanKeyLabel})`}
      </span>
    </button>

    <div class="add-wrap">
      <input
        type="text"
        placeholder="Добавить реликвию (например: Акси S15, Лит A1)…"
        value={searchQuery}
        oninput={(e) => onSearchInput((e.target as HTMLInputElement).value)}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            void addRelicFromInput();
          }
        }}
      />
      {#if searchResults.length > 0}
        <div class="suggestions">
          {#each searchResults as item (item.slug)}
            <button
              class="suggestion-item"
              type="button"
              onclick={() => void addRelicFromSearch(item)}
            >
              <span>{relicTitle(item)}</span>
              <span class="row" style="gap: 6px;">
                {#if item.vaulted}
                  <span class="pill">Vault</span>
                {/if}
                <span class="muted" style="font-size: 11px;">{item.name}</span>
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div class="spacer"></div>

    <button
      class="sm"
      disabled={store.userRelicsEvaluating || Boolean(store.userRelicsPriceProgress) || store.userRelics.length === 0}
      onclick={() => void store.refreshUserRelicPrices()}
    >
      {#if store.userRelicsPriceProgress}
        Цены: {store.userRelicsPriceProgress.done}/{store.userRelicsPriceProgress.total}
      {:else if store.userRelicsEvaluating}
        Обновление…
      {:else}
        Обновить цены
      {/if}
    </button>

    {#if store.userRelics.length > 0}
      <button
        class="sm danger"
        disabled={store.userRelicsEvaluating}
        onclick={() => void store.clearAllUserRelics()}
      >
        Удалить всё
      </button>
    {/if}
  </div>

  <div class="row wrap filters-row">
    <div class="seg">
      {#each [
        ["all", "Все"],
        ["Lith", "Лит"],
        ["Meso", "Мезо"],
        ["Neo", "Нео"],
        ["Axi", "Акси"],
      ] as [id, label]}
        <button
          class={`sm ${tierFilter === id ? "primary" : ""}`}
          type="button"
          onclick={() => (tierFilter = id as TierFilter)}
        >
          {label}
        </button>
      {/each}
    </div>

    <label class="check-row" style="font-size: 12px;">
      <input type="checkbox" bind:checked={vaultedOnly} />
      <span>Только Vaulted</span>
    </label>

    <div class="spacer"></div>

    <label class="row" style="gap: 6px; font-size: 12px;">
      <span class="muted">Сортировка:</span>
      <select
        value={sortBy}
        onchange={(e) => (sortBy = (e.currentTarget as HTMLSelectElement).value as SortBy)}
        style="width: auto;"
      >
        <option value="ev_radiant">EV Сияющей</option>
        <option value="ev_intact">EV Нетронутой</option>
        <option value="sealed">Цена запеч.</option>
        <option value="max_drop">Макс. дроп</option>
        <option value="name">По названию</option>
      </select>
    </label>
  </div>
</div>

<WfmQueueBar scope="relics" label="Загрузка цен реликвий и наград" />

{#if store.userRelics.length === 0}
  <div class="panel empty-state">
    <div style="font-weight: 500; margin-bottom: 6px;">Список реликвий пуст</div>
    <p class="muted" style="margin: 0; font-size: 12px; max-width: 520px;">
      Откройте в игре консоль «Реликвии Бездны» и нажмите <span class="kbd">{scanKeyLabel}</span> —
      приложение распознает видимые реликвии, загрузит живые цены самих реликвий и всех 6 наград и
      посчитает EV для Нетронутой и Сияющей. Либо добавьте любую реликвию вручную через поиск выше.
    </p>
  </div>
{:else}
  <div class="my-relics-split">
    <div
      class="panel table-panel"
      role="region"
      aria-label="Таблица моих реликвий"
      onmouseenter={() => {
        frozenSlugs = sortedRelics.map((r) => r.slug);
      }}
      onmouseleave={() => {
        frozenSlugs = null;
      }}
    >
      <table class="relics-table">
        <thead>
          <tr>
            <th>Реликвия</th>
            <th class="num">Запеч.</th>
            <th class="num">EV Нетр.</th>
            <th class="num">EV Сияющ.</th>
            <th class="num">Макс. дроп</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each pagedRelics as relic (relic.slug)}
            {@const sealedQueued = store.wfmQueuedSlugs.has(relic.slug)}
            {@const dropsQueued = relicHasQueuedDrops(relic)}
            {@const sealedState = resolveCellPriceState({
              hasValue: relic.sealed_plat !== null,
              priceSource: relic.sealed_source,
              priceUpdatedAt: relic.sealed_updated_at,
              isQueued: sealedQueued,
            })}
            <tr
              class:selected={selectedRelic?.slug === relic.slug}
              onclick={() => (store.selectedUserRelicSlug = relic.slug)}
            >
              <td>
                <div class="row" style="gap: 6px;">
                  <span style="font-weight: 500;">{relicTitle(relic)}</span>
                  {#if relic.vaulted}
                    <span class="pill">V</span>
                  {/if}
                </div>
              </td>
              <td class="num mono">
                {#if sealedState === "loading"}
                  <span class="cell-skeleton sm"></span>
                {:else if relic.sealed_plat !== null}
                  <span class:stale-val={sealedState === "refreshing_stale"}>
                    {relic.sealed_plat} пл.
                    {#if relic.sealed_source === "stats_48h"}
                      <span class="tag-48h">48ч</span>
                    {/if}
                    {#if sealedState === "refreshing_stale"}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </span>
                {:else if sealedState === "empty_checked"}
                  <span class="muted" style="font-size: 11px;">нет</span>
                {:else}
                  —
                {/if}
              </td>
              <td class="num mono">
                {#if relic.ev_intact === null && dropsQueued}
                  <span class="cell-skeleton sm"></span>
                {:else if relic.ev_intact !== null}
                  <span class:stale-val={dropsQueued}>
                    {relic.ev_intact.toFixed(1)}
                    {#if dropsQueued}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </span>
                {:else}
                  —
                {/if}
              </td>
              <td class="num mono" style="font-weight: 600;">
                {#if relic.ev_radiant === null && dropsQueued}
                  <span class="cell-skeleton sm"></span>
                {:else if relic.ev_radiant !== null}
                  <span class:stale-val={dropsQueued}>
                    {relic.ev_radiant.toFixed(1)}
                    {#if dropsQueued}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </span>
                {:else}
                  —
                {/if}
              </td>
              <td class="num mono">
                {#if relic.max_drop_plat === null && dropsQueued}
                  <span class="cell-skeleton sm"></span>
                {:else}
                  {relic.max_drop_plat !== null ? `${relic.max_drop_plat} пл.` : "—"}
                {/if}
              </td>
              <td class="actions-cell">
                <button
                  class="icon-btn"
                  type="button"
                  title="Удалить реликвию"
                  onclick={(e) => {
                    e.stopPropagation();
                    void store.removeUserRelic(relic.slug);
                  }}
                >
                  ×
                </button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      <Pagination
        total={filteredRelics.length}
        bind:page
        bind:pageSize
        compact={true}
      />
      {#if store.userRelicsLastEvaluatedAt}
        <div class="muted mono" style="font-size: 11px; margin-top: 8px;">
          Показано {filteredRelics.length} из {store.userRelics.length} · обновлено
          {formatDate(store.userRelicsLastEvaluatedAt)}
        </div>
      {/if}
    </div>

    {#if selectedRelic}
      {@const gain =
        selectedRelic.ev_radiant !== null && selectedRelic.ev_intact !== null
          ? selectedRelic.ev_radiant - selectedRelic.ev_intact
          : null}
      <div class="panel inspector-panel">
        <div class="row wrap" style="gap: 8px; margin-bottom: 10px;">
          <div>
            <div class="row" style="gap: 6px;">
              <h3 class="section-title" style="margin: 0;">{relicTitle(selectedRelic)}</h3>
              {#if selectedRelic.vaulted}
                <span class="pill">Vaulted</span>
              {/if}
            </div>
            <div class="muted" style="font-size: 11px;">{selectedRelic.name}</div>
          </div>
          <div class="spacer"></div>
          <button
            class="sm"
            type="button"
            disabled={store.userRelicsEvaluating}
            onclick={() =>
              void store.evaluateUserRelicQueries([selectedRelic.slug], {
                merge: true,
                forceRefresh: true,
              })}
          >
            Обновить
          </button>
          {#if selectedRelic.item_url}
            <button
              class="sm"
              type="button"
              onclick={() => void openExternalUrl(selectedRelic.item_url)}
            >
              WFM
            </button>
          {/if}
        </div>

        <div class="kpi-grid">
          <div class="kpi-box">
            <span class="muted">Запечатанная</span>
            <strong class="mono">
              {selectedRelic.sealed_plat !== null ? `${selectedRelic.sealed_plat} пл.` : "—"}
            </strong>
          </div>
          <div class="kpi-box">
            <span class="muted">EV Нетронутая</span>
            <strong class="mono">
              {selectedRelic.ev_intact !== null ? `${selectedRelic.ev_intact.toFixed(1)} пл.` : "—"}
            </strong>
          </div>
          <div class="kpi-box">
            <span class="muted">EV Сияющая</span>
            <strong class="mono">
              {selectedRelic.ev_radiant !== null
                ? `${selectedRelic.ev_radiant.toFixed(1)} пл.`
                : "—"}
            </strong>
          </div>
          <div class="kpi-box">
            <span class="muted">Прирост заточки</span>
            <strong class="mono">
              {gain !== null ? `${gain >= 0 ? "+" : ""}${gain.toFixed(1)} пл.` : "—"}
            </strong>
          </div>
        </div>

        <div class="section-title" style="margin-top: 12px;">6 наград из реликвии</div>
        {#if selectedRelic.rewards.length === 0}
          <div class="muted" style="font-size: 12px;">
            Таблица дропов для этой реликвии ещё не загружена.
          </div>
        {:else}
          <div class="drops-list">
            {#each selectedRelic.rewards as drop, idx (idx)}
              {@const dropState = resolveCellPriceState({
                hasValue: drop.is_forma || drop.platinum !== null,
                priceSource: drop.price_source,
                priceUpdatedAt: drop.price_updated_at,
                isQueued: !drop.is_forma && Boolean(drop.slug) && store.wfmQueuedSlugs.has(drop.slug),
              })}
              <div class={`drop-row rarity-${drop.rarity}`}>
                <div class="drop-main">
                  <div class="row" style="gap: 6px;">
                    <span class={`rarity-dot rarity-${drop.rarity}`}></span>
                    <span class="drop-name">{drop.russian_name || drop.name}</span>
                    {#if drop.vaulted}
                      <span class="pill">V</span>
                    {/if}
                  </div>
                  <div class="muted mono" style="font-size: 11px;">
                    {rarityLabel(drop.rarity)} · {drop.intact_chance}% → {drop.radiant_chance}%
                    {#if drop.ducats > 0}
                      · {drop.ducats} дук.
                    {/if}
                  </div>
                </div>
                <div class="row" style="gap: 6px;">
                  <span class="mono" style="font-weight: 600;">
                    {#if drop.is_forma}
                      Форма
                    {:else if dropState === "loading"}
                      <span class="cell-skeleton sm"></span>
                    {:else if drop.platinum !== null}
                      <span class:stale-val={dropState === "refreshing_stale"}>
                        {drop.platinum} пл.
                        {#if drop.price_source === "stats_48h"}
                          <span class="tag-48h">48ч</span>
                        {/if}
                        {#if dropState === "refreshing_stale"}
                          <span
                            class="mini-spin"
                            class:paused={store.wfmQueue.paused}
                            class:warn={store.wfmQueue.cooldown_secs > 0}
                          ></span>
                        {/if}
                      </span>
                    {:else if dropState === "empty_checked"}
                      <span class="muted" style="font-size: 11px;">Нет сделок</span>
                    {:else}
                      —
                    {/if}
                  </span>
                  {#if drop.item_url}
                    <button
                      class="sm"
                      type="button"
                      onclick={() => void openExternalUrl(drop.item_url)}
                    >
                      WFM
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .my-relics-toolbar {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 12px;
  }

  .add-wrap {
    position: relative;
    min-width: 260px;
    flex: 1 1 280px;
    max-width: 420px;
  }

  .suggestions {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    z-index: 30;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    overflow: hidden;
    box-shadow: 0 12px 24px rgba(0, 0, 0, 0.55);
  }

  .suggestion-item {
    width: 100%;
    border: none;
    border-bottom: 1px solid var(--border);
    border-radius: 0;
    background: transparent;
    justify-content: space-between;
    padding: 7px 10px;
    font-size: 12px;
  }

  .suggestion-item:last-child {
    border-bottom: none;
  }

  .suggestion-item:hover {
    background: var(--bg-hover);
  }

  .filters-row {
    gap: 10px;
    align-items: center;
  }

  .seg {
    display: inline-flex;
    gap: 4px;
  }

  .empty-state {
    padding: 24px 18px;
  }

  .my-relics-split {
    display: grid;
    grid-template-columns: minmax(420px, 1.35fr) minmax(320px, 1fr);
    gap: 12px;
    align-items: start;
  }

  .table-panel {
    overflow-x: auto;
  }

  .relics-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }

  .relics-table th,
  .relics-table td {
    padding: 7px 8px;
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }

  .relics-table th.num,
  .relics-table td.num {
    text-align: right;
  }

  .relics-table tbody tr {
    cursor: pointer;
  }

  .relics-table tbody tr:hover {
    background: var(--bg-hover);
  }

  .relics-table tbody tr.selected {
    background: var(--bg-subtle);
  }

  .actions-cell {
    width: 28px;
    text-align: right;
  }

  .icon-btn {
    border: none;
    background: transparent;
    color: var(--text-muted);
    padding: 2px 6px;
    font-size: 14px;
    line-height: 1;
  }

  .icon-btn:hover {
    color: var(--text);
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .kpi-box {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-subtle);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11px;
  }

  .kpi-box strong {
    font-size: 14px;
  }

  .drops-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 8px;
  }

  .drop-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-subtle);
  }

  .drop-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .drop-name {
    font-size: 12px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .rarity-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .rarity-dot.rarity-rare {
    background: #eab308;
  }

  .rarity-dot.rarity-uncommon {
    background: #94a3b8;
  }

  .rarity-dot.rarity-common {
    background: #b45309;
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }

  .check-row input {
    width: auto;
  }

  @media (max-width: 980px) {
    .my-relics-split {
      grid-template-columns: 1fr;
    }
  }
</style>
