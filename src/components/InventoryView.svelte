<script lang="ts">
  import { loadStoredJson, openExternalUrl, saveStoredJson } from "../lib/desktop";
  import { formatDate } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import type { InventoryItemResponse } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import PrimeSets from "./PrimeSets.svelte";
  let showSets = $state(false);
  import BulkListing from "./BulkListing.svelte";
  import Pagination from "./Pagination.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  type FilterMode = "all" | "sell_plat" | "ducats";
  type SortMode = "plat" | "ducats" | "ratio";

  const viewKey = store.listKey("InventoryView");
  const saved = loadStoredJson<Partial<{filter: FilterMode; sortBy: SortMode; pageSize: number}>>(viewKey, {});
  $effect(() => saveStoredJson(viewKey, { filter, sortBy, pageSize }));

  let filter = $state<FilterMode>(saved?.filter ?? "all");
  let sortBy = $state<SortMode>(saved?.sortBy ?? "plat");
  let query = $state("");
  let manualInput = $state("");
  let page = $state(1);
  let pageSize = $state<number>(saved?.pageSize ?? 25);
  let frozenSlugs = $state<string[] | null>(null);

  $effect(() => {
    const scope = showSets ? "sets" : "inventory";
    void store.setActiveQueueScope(scope);
    if (!showSets && store.inventoryItems.length > 0) {
      store.backfillInventoryIfNeeded();
    }
  });

  function classify(item: InventoryItemResponse): "sell_plat" | "ducats" | "unknown" {
    if (item.platinum === null) return "unknown";
    if (
      item.platinum >= store.inventoryMinPlat ||
      (item.plat_per_100_ducats !== null &&
        item.plat_per_100_ducats >= store.inventoryMinPlatPer100)
    ) {
      return "sell_plat";
    }
    return "ducats";
  }

  let sortedItems = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const filtered = store.inventoryItems.filter((item) => {
      if (filter !== "all" && classify(item) !== filter) return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        (item.russian_name?.toLowerCase().includes(q) ?? false) ||
        item.slug.toLowerCase().includes(q)
      );
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "ducats") {
        return b.ducats - a.ducats || (b.platinum ?? -1) - (a.platinum ?? -1);
      }
      if (sortBy === "ratio") {
        return (b.plat_per_100_ducats ?? -1) - (a.plat_per_100_ducats ?? -1);
      }
      return (b.platinum ?? -1) - (a.platinum ?? -1) || b.ducats - a.ducats;
    });
  });

  let visibleItems = $derived(
    stabilizeOrderOnHover(sortedItems, (it) => it.slug, frozenSlugs),
  );

  $effect(() => {
    void filter;
    void sortBy;
    void query;
    page = 1;
    frozenSlugs = null;
  });

  let pagedItems = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(visibleItems.length / pageSize));
    const safePage = Math.max(1, Math.min(page, totalPages));
    const start = (safePage - 1) * pageSize;
    return visibleItems.slice(start, start + pageSize);
  });

  let summary = $derived.by(() => {
    let sellCount = 0;
    let sellPlat = 0;
    let ducatCount = 0;
    let ducatTotal = 0;
    let totalPlat = 0;
    for (const item of store.inventoryItems) {
      const rec = classify(item);
      totalPlat += item.platinum ?? 0;
      if (rec === "sell_plat") {
        sellCount += 1;
        sellPlat += item.platinum ?? 0;
      } else if (rec === "ducats") {
        ducatCount += 1;
        ducatTotal += item.ducats;
      }
    }
    return {
      sellCount,
      sellPlat,
      ducatCount,
      ducatTotal,
      totalPlat,
    };
  });

  let selected = $state<string[]>([]);
  let batch = $state<InventoryItemResponse[]>([]);
  let available = $derived(store.inventoryItems.filter(item =>
    item.platinum && item.quantity > 0 && !store.wfmSellBySlug.has(item.slug)));
  let selection = $derived(available.filter(item => selected.includes(item.slug)));

  let publishItem = $state<InventoryItemResponse | null>(null);
  let publishPrice = $state(10);
  let publishQty = $state(1);
  let publishVisible = $state(true);

  function openPublish(item: InventoryItemResponse): void {
    publishItem = item;
    publishPrice = item.platinum && item.platinum > 0 ? item.platinum : 10;
    publishQty = Math.max(1, item.quantity || 1);
    publishVisible = true;
  }

  async function confirmPublish(event: Event): Promise<void> {
    event.preventDefault();
    if (!publishItem) return;
    const ok = await store.createWfmSellOrder({
      itemId: publishItem.item_id,
      slug: publishItem.slug,
      name: publishItem.russian_name || publishItem.name,
      platinum: Number(publishPrice),
      quantity: Number(publishQty),
      visible: publishVisible,
    });
    if (ok) publishItem = null;
  }

  async function evaluateManual(): Promise<void> {
    const lines = manualInput
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    if (lines.length === 0) {
      store.pushToast("Введите хотя бы одно название предмета.", "error");
      return;
    }
    await store.evaluateInventoryQueries(lines, true);
    manualInput = "";
  }
</script>

<div class="page">
  <div class="row wrap" style="margin-bottom: 14px; gap: 10px;">
    <div>
      <h2 class="page-title">Инвентарь</h2>
      <p class="page-sub">
        {#if showSets}
          Собранные и почти собранные Прайм-сеты из отсканированных деталей.
        {:else}
          Откройте киоск дукатов в реле, отсортируйте по цене и нажмите <span class="kbd">F10</span> — повторные сканы объединяются без дублей.
        {/if}
      </p>
    </div>
    <div class="segmented">
      <button class="seg-btn" class:active={!showSets} onclick={() => (showSets = false)}>
        Предметы ({store.inventoryItems.length})
      </button>
      <button class="seg-btn" class:active={showSets} onclick={() => (showSets = true)}>
        Прайм-сеты
      </button>
    </div>
    <div class="spacer"></div>
    {#if !showSets}
      <button
        class="primary sm"
        disabled={store.inventoryScanning || store.inventoryEvaluating}
        onclick={() => void store.triggerInventoryScan()}
      >
        <Icon name="scan" size={13} />
        <span>
          {store.inventoryScanning
            ? "Сканирование…"
            : store.inventoryEvaluating
              ? "Оценка…"
              : "Сканировать экран (F10)"}
        </span>
      </button>
      <button
        class="sm"
        disabled={store.inventoryItems.length === 0 || store.inventoryScanning || Boolean(store.inventoryPriceProgress)}
        onclick={() => void store.refreshInventoryPrices(false)}
        title="Перезапросить актуальные цены с Warframe Market для текущего списка"
      >
        <Icon name="refresh" size={13} />
        <span>
          {#if store.inventoryPriceProgress}
            Цены: {store.inventoryPriceProgress.done}/{store.inventoryPriceProgress.total}
          {:else}
            Обновить цены
          {/if}
        </span>
      </button>
      <button
        class="danger sm"
        disabled={store.inventoryItems.length === 0}
        onclick={() => store.clearInventory()}
      >
        <Icon name="trash" size={13} />
        <span>Удалить всё</span>
      </button>
    {/if}
  </div>

  {#if showSets}
    <PrimeSets />
  {:else}
  <WfmQueueBar scope="inventory" label="Загрузка цен инвентаря" />

  <div class="metrics-strip" style="margin-bottom: 14px;">
    <div class="metric-cell">
      <div class="metric-label">Распознано</div>
      <div class="metric-value">{store.inventoryItems.length}</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">Продать за пл.</div>
      <div class="metric-value positive">{summary.sellPlat} пл.</div>
      <div class="muted" style="font-size: 11px;">{summary.sellCount} поз.</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">Сдать в дукаты</div>
      <div class="metric-value gold">{summary.ducatTotal} дук.</div>
      <div class="muted" style="font-size: 11px;">{summary.ducatCount} поз.</div>
    </div>
    <div class="metric-cell">
      <div class="metric-label">Общая стоимость</div>
      <div class="metric-value">{summary.totalPlat} пл.</div>
    </div>
  </div>

  <div class="controls row wrap" style="margin-bottom: 12px;">
    <div class="segmented">
      <button class="seg-btn" class:active={filter === "all"} onclick={() => (filter = "all")}>
        Все ({store.inventoryItems.length})
      </button>
      <button
        class="seg-btn"
        class:active={filter === "sell_plat"}
        onclick={() => (filter = "sell_plat")}
      >
        За платину ({summary.sellCount})
      </button>
      <button
        class="seg-btn"
        class:active={filter === "ducats"}
        onclick={() => (filter = "ducats")}
      >
        В дукаты ({summary.ducatCount})
      </button>
    </div>

    <select bind:value={sortBy} aria-label="Сортировка">
      <option value="plat">Сорт: Цена (пл.)</option>
      <option value="ducats">Сорт: Дукаты</option>
      <option value="ratio">Сорт: Пл./100 дук.</option>
    </select>

    <div class="search-box" style="flex: 1; min-width: 180px; max-width: 280px;">
      <Icon name="search" size={13} />
      <input
        type="search"
        data-page-search
        placeholder="Поиск по инвентарю (RU / EN)…"
        bind:value={query}
      />
    </div>

    <div class="spacer"></div>

    <label class="inline-field">
      <span class="muted">Порог пл. ≥</span>
      <input
        type="number"
        min="1"
        max="500"
        bind:value={store.inventoryMinPlat}
        onchange={() => store.saveInventoryThresholds()}
      />
    </label>
    <label class="inline-field">
      <span class="muted">Пл./100д ≥</span>
      <input
        type="number"
        min="1"
        max="500"
        step="1"
        bind:value={store.inventoryMinPlatPer100}
        onchange={() => store.saveInventoryThresholds()}
      />
    </label>
  </div>

  {#if visibleItems.length === 0}
    <div class="empty-state" style="margin-bottom: 14px;">
      {#if store.inventoryItems.length === 0}
        Список пуст. Откройте автомат дукатов в игре и нажмите <span class="kbd">F10</span>, либо
        вставьте названия предметов ниже.
      {:else if query.trim()}
        Ничего не найдено по запросу «{query.trim()}».
      {:else}
        Нет предметов под выбранный фильтр.
      {/if}
    </div>
  {:else}
    {#if store.wfmConnected}
      <div class="row wrap" style="margin-bottom: 8px;">
        <button onclick={() => selected = available.filter(i => classify(i) === "sell_plat").map(i => i.slug)}>Выбрать все за пл. без ордера</button>
        <button disabled={!selected.length} onclick={() => selected = []}>Снять выбор</button>
        <button class="primary" disabled={!selection.length || !!store.wfmMutatingId}
          onclick={() => batch = selection.slice()}>Выставить выбранные ({selection.length})</button>
      </div>
    {/if}
    <div
      class="table-box"
      style="margin-bottom: 14px;"
      role="region"
      aria-label="Таблица инвентаря"
      onmouseenter={() => {
        frozenSlugs = sortedItems.map((i) => i.slug);
      }}
      onmouseleave={() => {
        frozenSlugs = null;
      }}
    >
      <table>
        <thead>
          <tr>
            <th>Предмет</th>
            <th>Цена</th>
            <th>Дукаты</th>
            <th>Пл./100 дук.</th>
            <th>Совет</th>
            <th style="text-align: right;"></th>
          </tr>
        </thead>
        <tbody>
          {#each pagedItems as item (item.slug)}
            {@const rec = classify(item)}
            {@const listed = store.wfmSellBySlug.get(item.slug)}
            {@const isQueued = store.wfmQueuedSlugs.has(item.slug)}
            {@const cellState = resolveCellPriceState({
              hasValue: item.platinum !== null,
              priceSource: item.price_source,
              priceUpdatedAt: item.price_updated_at,
              isQueued,
            })}
            <tr>
              <td>
                <div class="row wrap" style="gap: 6px;">
                  {#if store.wfmConnected}
                    <input type="checkbox" aria-label={item.name} value={item.slug} bind:group={selected} disabled={!!listed || !item.platinum || item.quantity < 1} />
                  {/if}
                  <strong style="font-weight: 500;">{item.russian_name || item.name}</strong>
                  {#if item.vaulted}
                    <span class="pill mid">Vault</span>
                  {/if}
                  {#if listed}
                    <span class="pill high" title="Уже выставлено на Warframe Market">
                      WFM · {listed.platinum} пл.
                    </span>
                  {/if}
                </div>
                {#if item.russian_name}
                  <div class="muted" style="font-size: 11px;">{item.name}</div>
                {/if}
              </td>
              <td class="num">
                {#if cellState === "loading"}
                  <span class="cell-skeleton" title="В очереди на загрузку с Warframe Market"></span>
                {:else if item.platinum !== null}
                  <span class:stale-val={cellState === "refreshing_stale"}>
                    <strong>{item.platinum} пл.</strong>
                    {#if item.price_source === "stats_48h"}
                      <span
                        class="tag-48h"
                        title="Нет продавцов в игре — медиана закрытых сделок за 48ч"
                      >
                        48ч
                      </span>
                    {/if}
                    {#if cellState === "refreshing_stale"}
                      <span
                        class="mini-spin"
                        class:paused={store.wfmQueue.paused}
                        class:warn={store.wfmQueue.cooldown_secs > 0}
                        title="Обновление устаревшей цены в очереди WFM"
                      ></span>
                    {/if}
                  </span>
                {:else if cellState === "empty_checked"}
                  <span class="muted" style="font-size: 11px;">Нет сделок</span>
                {:else}
                  <span class="muted">—</span>
                {/if}
              </td>
              <td class="num gold">
                <strong>{item.ducats}</strong>
              </td>
              <td class="num">
                {#if cellState === "loading"}
                  <span class="cell-skeleton sm"></span>
                {:else}
                  {item.plat_per_100_ducats !== null ? item.plat_per_100_ducats : "—"}
                {/if}
              </td>
              <td>
                {#if cellState === "loading"}
                  <span class="cell-skeleton sm"></span>
                {:else if rec === "sell_plat"}
                  <span class="pill high">Продать за пл.</span>
                {:else if rec === "ducats"}
                  <span class="pill mid">В дукаты</span>
                {:else}
                  <span class="pill">Нет цены</span>
                {/if}
              </td>
              <td style="text-align: right;">
                <div class="row" style="justify-content: flex-end; gap: 4px;">
                  <button
                    class={`icon-btn ${listed ? "listed-icon" : "ghost"}`}
                    title={listed
                      ? `Выставлено на WFM за ${listed.platinum} пл. — создать ещё ордер`
                      : "Выставить на Warframe Market"}
                    aria-label="Выставить на Warframe Market"
                    disabled={store.wfmMutatingId === item.slug}
                    onclick={() => openPublish(item)}
                  >
                    <Icon name="tag" size={14} />
                  </button>
                  <button
                    class="icon-btn ghost"
                    title="Warframe Market"
                    onclick={() => openExternalUrl(item.item_url)}
                  >
                    <Icon name="external" size={14} />
                  </button>
                  <button
                    class="icon-btn ghost"
                    title="Убрать из списка"
                    onclick={() => store.removeInventoryItem(item.slug)}
                  >
                    <Icon name="close" size={13} />
                  </button>
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
      <Pagination
        total={visibleItems.length}
        bind:page
        bind:pageSize
        pageSizeOptions={[15, 25, 50, 100]}
      />
    </div>
  {/if}

  <div class="panel">
    <div class="row" style="margin-bottom: 8px;">
      <h3 class="section-title" style="margin: 0;">Ручная проверка списком (RU / EN)</h3>
      <div class="spacer"></div>
      {#if store.inventoryLastEvaluatedAt}
        <span class="muted num" style="font-size: 11px;">
          Обновлено {formatDate(store.inventoryLastEvaluatedAt)}
        </span>
      {/if}
    </div>
    <textarea
      rows="3"
      placeholder="По одному названию на строку, например:&#10;Чертёж: Эмбер Прайм: Каркас&#10;Брэйтон Прайм: Приклад"
      bind:value={manualInput}
    ></textarea>
    <div class="row" style="margin-top: 8px;">
      <button
        class="primary sm"
        disabled={store.inventoryEvaluating || !manualInput.trim()}
        onclick={() => void evaluateManual()}
      >
        Добавить и оценить
      </button>
      {#if store.inventoryUnmatched.length > 0}
        <span class="muted" style="font-size: 11px;">
          Не распознано строк: {store.inventoryUnmatched.length}
        </span>
      {/if}
    </div>
  </div>
  {/if}
</div>

{#if publishItem}
  {@const existing = store.wfmSellBySlug.get(publishItem.slug)}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) publishItem = null;
    }}
  >
    <form class="modal" onsubmit={confirmPublish}>
      <div class="row" style="margin-bottom: 12px;">
        <strong style="font-size: 14px;">
          Выставить на WFM · {publishItem.russian_name || publishItem.name}
        </strong>
        <div class="spacer"></div>
        <button type="button" class="icon-btn ghost" onclick={() => (publishItem = null)}>
          <Icon name="close" size={14} />
        </button>
      </div>

      {#if !store.wfmConnected}
        <p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
          Чтобы выставлять предметы на Warframe Market, сначала подключите JWT-токен в Настройках.
        </p>
        <div class="row" style="justify-content: flex-end; gap: 8px;">
          <button type="button" class="ghost" onclick={() => (publishItem = null)}>Отмена</button>
          <button
            type="button"
            class="primary"
            onclick={() => {
              publishItem = null;
              store.activeTab = "settings";
            }}
          >
            Открыть Настройки
          </button>
        </div>
      {:else}
        <div style="display: flex; flex-direction: column; gap: 12px;">
          {#if existing}
            <div class="muted" style="font-size: 12px;">
              У вас уже есть активный ордер на этот предмет: <strong style="color: var(--text);">{existing.platinum} пл. × {existing.quantity}</strong>.
            </div>
          {/if}
          <label class="field">
            <span class="muted">Цена продажи (пл.)</span>
            <input type="number" min="1" max="900000" bind:value={publishPrice} required />
          </label>
          {#if publishItem.platinum !== null && publishItem.platinum > 0}
            {@const mkt = publishItem.platinum}
            <div class="row wrap" style="gap: 6px;">
              <span class="muted" style="font-size: 11px;">Рынок: {mkt} пл.</span>
              {#if mkt > 1}
                <button type="button" class="sm" onclick={() => (publishPrice = mkt - 1)}>
                  -1 пл. ({mkt - 1})
                </button>
              {/if}
              <button type="button" class="sm" onclick={() => (publishPrice = mkt)}>
                Рынок ({mkt})
              </button>
              <button type="button" class="sm" onclick={() => (publishPrice = mkt + 1)}>
                +1 пл. ({mkt + 1})
              </button>
            </div>
          {/if}
          <label class="field">
            <span class="muted">Количество</span>
            <input type="number" min="1" max="999" bind:value={publishQty} required />
          </label>
          <label class="check-row">
            <input type="checkbox" bind:checked={publishVisible} />
            <span>Сразу видим на Warframe Market</span>
          </label>
          <div class="row" style="justify-content: flex-end; margin-top: 4px; gap: 8px;">
            <button type="button" class="ghost" onclick={() => (publishItem = null)}>Отмена</button>
            <button
              type="submit"
              class="primary"
              disabled={store.wfmMutatingId === publishItem.slug}
            >
              {store.wfmMutatingId === publishItem.slug ? "Публикация…" : "Выставить на WFM"}
            </button>
          </div>
        </div>
      {/if}
    </form>
  </div>
{/if}

<style>
  .page {
    padding: 16px 18px;
    overflow: auto;
    height: 100%;
  }

  .page-title {
    margin: 0 0 2px 0;
    font-size: 15px;
    font-weight: 600;
  }

  .segmented {
    display: inline-flex;
    padding: 2px;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    gap: 2px;
  }

  .seg-btn {
    border: none;
    background: transparent;
    color: var(--text-muted);
    padding: 3px 9px;
    font-size: 12px;
  }

  .seg-btn.active {
    background: var(--bg-active);
    color: var(--text);
  }

  .inline-field {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }

  .inline-field input {
    width: 64px;
    padding: 4px 7px;
  }

  .table-box {
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    overflow: hidden;
  }

  .listed-icon {
    color: var(--positive);
    border-color: rgba(74, 222, 128, 0.25);
  }

  .listed-icon:hover {
    background: rgba(74, 222, 128, 0.12);
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 13px;
  }

  textarea {
    width: 100%;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 8px 10px;
    color: var(--text);
    font: inherit;
    resize: vertical;
    outline: none;
  }

  textarea:focus {
    border-color: var(--border-strong);
  }
</style>


{#if batch.length}
  <BulkListing items={batch} close={() => { batch = []; selected = []; }} />
{/if}
