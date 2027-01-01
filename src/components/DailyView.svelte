<script lang="ts">
  import { loadStoredJson, openExternalUrl, saveStoredJson } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type { DailyResponse } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import ItemThumb from "./ItemThumb.svelte";
  import Pagination from "./Pagination.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  type DailyTab = "syndicates" | "vosfor" | "aya";
  type StandingSort = "value" | "price" | "volume";

  const labels: Record<string, string> = {
    SM: "Стальной Меридиан",
    AH: "Арбитры Гексиса",
    CS: "Цефалон Суда",
    PS: "Последовательность Перрина",
    RV: "Красная Вуаль",
    NL: "Новая Лока",
  };
  const packs: Record<string, string> = {
    eidolon: "Эйдолон",
    duviri: "Дувири",
    cavia: "Кавия",
    necralisk: "Некралиск",
    holdfasts: "Неукротимые",
    hollvania: "Хёльвания",
    ostron: "Острон",
    solaris: "Солярис",
    steel: "Стальной Путь",
  };

  const key = store.listKey("syndicates");
  let selected = $state(loadStoredJson<string[]>(key, []));
  let tab = $state<DailyTab>("syndicates");
  let data = $state<DailyResponse | null>(null);
  let loading = $state(true);
  let error = $state("");
  let refresh = $state(0);

  let syndicateQuery = $state("");
  let standingSort = $state<StandingSort>("value");
  let standingPage = $state(1);
  let standingPageSize = $state(25);
  let frozenStandingSlugs = $state<string[] | null>(null);
  let frozenPackKeys = $state<string[] | null>(null);
  let frozenAyaSlugs = $state<string[] | null>(null);

  $effect(() => {
    void store.setActiveQueueScope("daily");
  });

  $effect(() => {
    void refresh;
    void store.dailyRevision;
    saveStoredJson(key, selected);
    let active = true;
    const factions = [...selected];
    async function load() {
      try {
        const next = await store.client.daily(factions, false);
        if (active) {
          data = next;
          error = "";
        }
      } catch (err) {
        if (active) error = String(err);
      } finally {
        if (active) loading = false;
      }
    }
    void load();
    const timer = setInterval(load, 60000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  });

  $effect(() => {
    const curTab = tab;
    const curData = data;
    if (!curData) return;
    store.enqueueDailySubtab(curTab, curData, false);
  });

  function toggleFaction(id: string): void {
    if (selected.includes(id)) {
      selected = selected.filter((f) => f !== id);
    } else {
      selected = [...selected, id];
    }
  }

  let sortedStanding = $derived.by(() => {
    const rows = data?.standing ?? [];
    const q = syndicateQuery.trim().toLowerCase();
    const filtered = q
      ? rows.filter(
          (item) =>
            item.label.toLowerCase().includes(q) ||
            item.slug.toLowerCase().includes(q) ||
            item.factions.some((f) => (labels[f] ?? f).toLowerCase().includes(q)),
        )
      : rows;
    return [...filtered].sort((a, b) => {
      const av = a.value ?? -1;
      const bv = b.value ?? -1;
      const ap = a.price ?? -1;
      const bp = b.price ?? -1;
      const avol = a.volume ?? -1;
      const bvol = b.volume ?? -1;
      if (standingSort === "price") return bp - ap || bv - av || a.label.localeCompare(b.label);
      if (standingSort === "volume") return bvol - avol || bv - av || a.label.localeCompare(b.label);
      return bv - av || bvol - avol || a.label.localeCompare(b.label);
    });
  });

  let filteredStanding = $derived(
    stabilizeOrderOnHover(sortedStanding, (it) => it.slug, frozenStandingSlugs),
  );

  $effect(() => {
    void syndicateQuery;
    void standingSort;
    standingPage = 1;
    frozenStandingSlugs = null;
  });

  let pagedStanding = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(filteredStanding.length / standingPageSize));
    const safePage = Math.max(1, Math.min(standingPage, totalPages));
    const start = (safePage - 1) * standingPageSize;
    return filteredStanding.slice(start, start + standingPageSize);
  });

  let rawSortedPacks = $derived.by(() => {
    return [...(data?.packs ?? [])].sort((a, b) => (b.ev ?? -1) - (a.ev ?? -1));
  });

  let sortedPacks = $derived(
    stabilizeOrderOnHover(rawSortedPacks, (p) => p.key, frozenPackKeys),
  );

  let bestPackKey = $derived(rawSortedPacks.find((p) => p.ev !== null)?.key ?? null);

  let rawSortedAya = $derived.by(() => {
    return [...(data?.aya ?? [])].sort(
      (a, b) => Math.max(b.price ?? -1, b.ev ?? -1) - Math.max(a.price ?? -1, a.ev ?? -1),
    );
  });

  let sortedAya = $derived(
    stabilizeOrderOnHover(rawSortedAya, (r) => r.slug, frozenAyaSlugs),
  );

  let bestAyaSlug = $derived(
    rawSortedAya.find((r) => r.price !== null || r.ev !== null)?.slug ?? null,
  );

  function open(slug: string): void {
    void openExternalUrl("https://warframe.market/items/" + encodeURIComponent(slug));
  }
</script>

<div class="page">
  <div class="row wrap" style="margin-bottom: 14px; gap: 10px;">
    <div>
      <h2 class="page-title">Доход дня</h2>
      <p class="page-sub">
        Живая конвертация ежедневной репутации синдикатов, Восфора (Лойд) и Айи (Варзия) в платину.
      </p>
    </div>
    <div class="spacer"></div>
    <div class="segmented">
      <button
        class="seg-btn"
        class:active={tab === "syndicates"}
        onclick={() => (tab = "syndicates")}
      >
        Синдикаты
      </button>
      <button
        class="seg-btn"
        class:active={tab === "vosfor"}
        onclick={() => (tab = "vosfor")}
      >
        Восфор
      </button>
      <button
        class="seg-btn"
        class:active={tab === "aya"}
        onclick={() => (tab = "aya")}
      >
        Айя
      </button>
    </div>
    <button
      class="sm"
      disabled={Boolean(store.scopeProgress("daily")) || !data}
      onclick={() => {
        if (data) {
          store.enqueueDailySubtab(tab, data, true);
        }
      }}
    >
      <Icon name="refresh" size={13} />
      <span>
        {#if store.scopeProgress("daily")}
          Цены: {store.scopeProgress("daily")!.done}/{store.scopeProgress("daily")!.total}…
        {:else}
          Обновить цены
        {/if}
      </span>
    </button>
  </div>

  <WfmQueueBar scope="daily" label="Загрузка статистики и цен Warframe Market" />

  {#if error}
    <div class="err-banner">{error}</div>
  {:else if loading && !data}
    <div class="skeleton-stack">
      <div class="skeleton-line"></div>
      <div class="skeleton-line"></div>
      <div class="skeleton-line"></div>
      <div class="skeleton-line"></div>
    </div>
  {:else if data && tab === "syndicates"}
    <div class="panel" style="margin-bottom: 14px;">
      <div class="row wrap" style="margin-bottom: 8px;">
        <span class="section-title" style="margin: 0;">Ваши синдикаты</span>
        <span class="muted" style="font-size: 11px;">
          {selected.length === 0 ? "Показаны все 6 фракций" : `Выбрано: ${selected.length}`}
        </span>
        <div class="spacer"></div>
        {#if selected.length > 0}
          <button class="sm ghost" onclick={() => (selected = [])}>Сбросить</button>
        {/if}
      </div>
      <div class="row wrap" style="gap: 6px;">
        {#each Object.entries(labels) as [id, name]}
          <button
            type="button"
            class="chip"
            class:active={selected.includes(id)}
            onclick={() => toggleFaction(id)}
          >
            {#if selected.includes(id)}
              <Icon name="check" size={12} />
            {/if}
            <span>{name}</span>
          </button>
        {/each}
      </div>
    </div>

    <div class="row wrap" style="margin-bottom: 12px; gap: 8px;">
      <div class="search-box" style="flex: 1; min-width: 220px;">
        <Icon name="search" size={13} />
        <input
          type="search"
          data-page-search
          placeholder="Поиск мода или оружия синдикатов…"
          bind:value={syndicateQuery}
        />
      </div>
      <select bind:value={standingSort} aria-label="Сортировка">
        <option value="value">Сорт: Пл. / 25 тыс.</option>
        <option value="price">Сорт: Цена (пл.)</option>
        <option value="volume">Сорт: Продано за 48ч</option>
      </select>
    </div>

    {#if filteredStanding.length === 0}
      <div class="empty-state">
        Ничего не найдено для выбранных синдикатов.
      </div>
    {:else}
      <div
        class="table-box"
        role="region"
        aria-label="Таблица предложений синдикатов"
        onmouseenter={() => {
          frozenStandingSlugs = sortedStanding.map((i) => i.slug);
        }}
        onmouseleave={() => {
          frozenStandingSlugs = null;
        }}
      >
        <table>
          <thead>
            <tr>
              <th>Предмет</th>
              <th>Синдикаты</th>
              <th>Репутация</th>
              <th>Продано (48ч)</th>
              <th>Цена</th>
              <th>Пл. / 25 тыс.</th>
              <th style="text-align: right;"></th>
            </tr>
          </thead>
          <tbody>
            {#each pagedStanding as item, idx (item.slug)}
              {@const isQueued = store.wfmQueuedSlugs.has(item.slug)}
              {@const cellState = resolveCellPriceState({
                hasValue: item.price !== null,
                priceSource: item.price_status === "no_sales" ? "no_sales" : "cache",
                priceUpdatedAt: item.price_updated_at,
                isQueued,
              })}
              <tr>
                <td>
                  <div class="row" style="gap: 8px;">
                    <ItemThumb src={item.image_url} alt={item.label} size={30} />
                    <strong style="font-weight: 500;">{item.label}</strong>
                    {#if standingPage === 1 && idx === 0 && standingSort === "value" && item.value !== null}
                      <span class="pill high">Топ</span>
                    {/if}
                  </div>
                </td>
                <td>
                  <div class="row wrap" style="gap: 4px;">
                    {#each item.factions as fid}
                      <span class="pill">{labels[fid] ?? fid}</span>
                    {/each}
                  </div>
                </td>
                <td class="num muted">{item.cost.toLocaleString("ru")}</td>
                <td class="num">
                  {#if cellState === "loading"}
                    <span class="cell-skeleton sm"></span>
                  {:else if item.volume !== null}
                    {item.volume}
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
                <td class="num">
                  {#if cellState === "loading"}
                    <span class="cell-skeleton"></span>
                  {:else if item.price !== null}
                    <span class:stale-val={cellState === "refreshing_stale"}>
                      <strong>{item.price} пл.</strong>
                      {#if cellState === "refreshing_stale"}
                        <span
                          class="mini-spin"
                          class:paused={store.wfmQueue.paused}
                          class:warn={store.wfmQueue.cooldown_secs > 0}
                        ></span>
                      {/if}
                    </span>
                  {:else if cellState === "empty_checked"}
                    <span class="muted" style="font-size: 11px;">Нет сделок</span>
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
                <td class="num">
                  {#if cellState === "loading"}
                    <span class="cell-skeleton"></span>
                  {:else if item.value !== null}
                    <strong class="gold">{item.value} пл.</strong>
                  {:else}
                    <span class="muted">—</span>
                  {/if}
                </td>
                <td style="text-align: right;">
                  <button
                    class="icon-btn ghost"
                    title="Открыть на Warframe Market"
                    aria-label="Открыть на Warframe Market"
                    onclick={() => open(item.slug)}
                  >
                    <Icon name="external" size={13} />
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <Pagination
          total={filteredStanding.length}
          bind:page={standingPage}
          bind:pageSize={standingPageSize}
        />
      </div>
    {/if}
  {:else if data && tab === "vosfor"}
    <p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
      Три мистификатора за 200 Восфора у Лойда. Отсортировано по ожидаемой стоимости (EV). Покрытие показывает долю вероятности с известной рыночной ценой.
    </p>
    <div
      class="table-box"
      role="region"
      aria-label="Таблица наборов Лойда"
      onmouseenter={() => {
        frozenPackKeys = rawSortedPacks.map((p) => p.key);
      }}
      onmouseleave={() => {
        frozenPackKeys = null;
      }}
    >
      <table>
        <thead>
          <tr>
            <th>Набор Лойда</th>
            <th>Покрытие данных</th>
            <th>Ожидаемая стоимость (EV)</th>
          </tr>
        </thead>
        <tbody>
          {#each sortedPacks as pack (pack.key)}
            {@const isBest = pack.key === bestPackKey}
            {@const packQueued = pack.all_slugs.some((s) => store.wfmQueuedSlugs.has(s))}
            <tr class:best-row={isBest}>
              <td>
                <div class="row" style="gap: 8px;">
                  <ItemThumb src={pack.image_url} alt={packs[pack.key] ?? pack.key} size={30} />
                  <strong style="font-weight: 500;">{packs[pack.key] ?? pack.key}</strong>
                  {#if isBest}
                    <span class="pill high">Лучший EV</span>
                  {/if}
                </div>
              </td>
              <td class="num">
                <div class="coverage-wrap">
                  <div class="coverage-track">
                    <div class="coverage-fill" style={`width: ${Math.min(100, pack.coverage)}%;`}></div>
                  </div>
                  <span class="muted">{pack.coverage}%</span>
                </div>
              </td>
              <td class="num">
                {#if pack.ev === null && packQueued}
                  <span class="cell-skeleton"></span>
                {:else if pack.ev === null}
                  <span class="muted">Нет данных</span>
                {:else}
                  <span class:stale-val={packQueued}>
                    <strong class={isBest ? "positive" : "gold"}>{pack.ev} пл.</strong>
                    {#if pack.coverage < 100}
                      <span class="pill mid" style="margin-left: 6px;">Частично</span>
                    {/if}
                    {#if packQueued}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if data}
    <p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
      Реликвии Варзии за 1 Айю. Сравнение прямой продажи запечатанной реликвии и средней стоимости награды при открытии (нетронутой).
    </p>
    {#if sortedAya.length === 0}
      <div class="empty-state">Нет данных о текущей ротации Варзии.</div>
    {:else}
      <div
        class="aya-grid"
        role="region"
        aria-label="Реликвии Варзии за Айю"
        onmouseenter={() => {
          frozenAyaSlugs = rawSortedAya.map((r) => r.slug);
        }}
        onmouseleave={() => {
          frozenAyaSlugs = null;
        }}
      >
        {#each sortedAya as relic (relic.slug)}
          {@const isBest = relic.slug === bestAyaSlug}
          {@const openBetter = relic.ev !== null && (relic.price === null || relic.ev > relic.price)}
          {@const relicState = resolveCellPriceState({
            hasValue: relic.price !== null,
            priceSource: relic.price_source,
            priceUpdatedAt: relic.price_updated_at,
            isQueued: store.wfmQueuedSlugs.has(relic.slug),
          })}
          {@const dropsQueued = relic.drops.some(
            (d) => !d.is_forma && Boolean(d.slug) && store.wfmQueuedSlugs.has(d.slug),
          )}
          <div class="panel aya-card" class:best-card={isBest}>
            <div class="row wrap" style="margin-bottom: 10px;">
              <ItemThumb src={relic.image_url} alt={relic.label} size={34} />
              <strong style="font-size: 13px;">{relic.label}</strong>
              {#if isBest}
                <span class="pill high">Лучшая за Айю</span>
              {/if}
              <div class="spacer"></div>
              <button
                class="sm ghost"
                onclick={() => open(relic.slug)}
                title="Открыть реликвию на Warframe Market"
              >
                <Icon name="external" size={12} />
                <span>WFM</span>
              </button>
            </div>

            <div class="aya-metrics num">
              <div class="aya-stat" class:highlight-stat={!openBetter && relic.price !== null}>
                <span class="muted">Продать запечатанную</span>
                {#if relicState === "loading"}
                  <span class="cell-skeleton sm"></span>
                {:else if relic.price !== null}
                  <strong class:stale-val={relicState === "refreshing_stale"}>
                    {relic.price} пл.
                    {#if relic.price_source === "stats_48h"}
                      <span class="tag-48h">48ч</span>
                    {/if}
                    {#if relicState === "refreshing_stale"}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </strong>
                {:else if relicState === "empty_checked"}
                  <span class="muted">Нет сделок</span>
                {:else}
                  <strong>—</strong>
                {/if}
              </div>
              <div class="aya-stat" class:highlight-stat={openBetter}>
                <span class="muted">Открыть (сред. EV)</span>
                {#if relic.ev === null && dropsQueued}
                  <span class="cell-skeleton sm"></span>
                {:else if relic.ev !== null}
                  <strong class="gold" class:stale-val={dropsQueued}>
                    {relic.ev} пл.
                    {#if dropsQueued}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                      ></span>
                    {/if}
                  </strong>
                {:else}
                  <strong class="gold">—</strong>
                {/if}
              </div>
            </div>

            <div class="drops-grid">
              {#each relic.drops as d}
                {@const dState = resolveCellPriceState({
                  hasValue: d.is_forma || d.price !== null,
                  priceSource: d.price_source,
                  priceUpdatedAt: d.price_updated_at,
                  isQueued: !d.is_forma && Boolean(d.slug) && store.wfmQueuedSlugs.has(d.slug),
                })}
                <div class="drop-chip">
                  <div class="row" style="gap: 6px; min-width: 0;">
                    <ItemThumb src={d.image_url} alt={d.label} size={20} />
                    <span class="drop-name" title={d.label}>{d.label}</span>
                  </div>
                  <span class="num drop-price">
                    {#if d.is_forma}
                      0 пл.
                    {:else if dState === "loading"}
                      <span class="cell-skeleton sm"></span>
                    {:else if d.price !== null}
                      <span class:stale-val={dState === "refreshing_stale"}>
                        {d.price} пл.
                        {#if d.price_source === "stats_48h"}
                          <span class="tag-48h">48ч</span>
                        {/if}
                        {#if dState === "refreshing_stale"}
                          <span
                            class="mini-spin"
                            class:paused={store.wfmQueue.paused}
                            class:warn={store.wfmQueue.cooldown_secs > 0}
                          ></span>
                        {/if}
                      </span>
                    {:else if dState === "empty_checked"}
                      <span class="muted">нет</span>
                    {:else}
                      —
                    {/if}
                  </span>
                </div>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>

<style>
  .err-banner {
    padding: 10px 12px;
    border-radius: var(--radius);
    border: 1px solid rgba(248, 113, 113, 0.35);
    background: rgba(248, 113, 113, 0.08);
    color: var(--negative);
    font-size: 12px;
  }

  tr.best-row {
    background: rgba(52, 211, 153, 0.06);
  }

  .coverage-wrap {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 140px;
  }

  .coverage-track {
    width: 84px;
    height: 5px;
    border-radius: 999px;
    background: var(--bg-surface);
    overflow: hidden;
  }

  .coverage-fill {
    height: 100%;
    background: var(--info);
    border-radius: 999px;
  }

  .aya-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(360px, 1fr));
    gap: 12px;
  }

  .aya-card.best-card {
    border-color: rgba(52, 211, 153, 0.4);
  }

  .aya-metrics {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-bottom: 10px;
  }

  .aya-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--bg);
    border: 1px solid var(--border);
    font-size: 12px;
  }

  .aya-stat.highlight-stat {
    border-color: rgba(217, 181, 102, 0.38);
  }

  .drops-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 5px;
  }

  .drop-chip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 4px 8px;
    border-radius: 4px;
    background: var(--bg-surface);
    border: 1px solid var(--border);
    font-size: 11px;
  }

  .drop-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted);
  }

  .drop-price {
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
  }
</style>
