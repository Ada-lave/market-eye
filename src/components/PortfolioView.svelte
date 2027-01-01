<script lang="ts">
  import { loadStoredJson, saveStoredJson } from "../lib/desktop";
  import { onMount } from "svelte";
  import { openExternalUrl } from "../lib/desktop";
  import { formatDate, formatSigned } from "../lib/format";
  import { store } from "../lib/store.svelte";
  import type { WfmEnrichedOrder } from "../lib/types";
  import { resolveCellPriceState, stabilizeOrderOnHover } from "../lib/wfmQueue";
  import Icon from "./Icon.svelte";
  import Pagination from "./Pagination.svelte";
  import WfmQueueBar from "./WfmQueueBar.svelte";

  type WfmSideFilter = "all" | "sell" | "buy";
  type WfmQuickFilter = "all" | "undercut" | "hidden";
  type WfmSortMode = "default" | "price_desc" | "diff_desc" | "qty_desc";
  type RowMenuState = { kind: "wfm"; id: string; top: number; right: number };

  const viewKey = store.listKey("PortfolioView");
  const saved = loadStoredJson<Partial<{sideFilter: WfmSideFilter; quickFilter: WfmQuickFilter; wfmSort: WfmSortMode; wfmQuery: string; wfmPageSize: number}>>(viewKey, {});
  $effect(() => saveStoredJson(viewKey, { sideFilter, quickFilter, wfmSort, wfmQuery, wfmPageSize }));

  let sideFilter = $state<WfmSideFilter>(saved?.sideFilter ?? "all");
  let quickFilter = $state<WfmQuickFilter>(saved?.quickFilter ?? "all");
  let wfmSort = $state<WfmSortMode>(saved?.wfmSort ?? "default");
  let wfmQuery = $state<string>(saved?.wfmQuery ?? "");
  let openMenu = $state<RowMenuState | null>(null);
  let wfmPage = $state(1);
  let wfmPageSize = $state<number>(saved?.wfmPageSize ?? 20);
  let frozenOrderIds = $state<string[] | null>(null);

  // WFM order edit modal
  let editingOrder = $state<WfmEnrichedOrder | null>(null);
  let editPrice = $state(1);
  let editQty = $state(1);
  let editVisible = $state(true);

  // WFM order close (sold) modal
  let closingOrder = $state<WfmEnrichedOrder | null>(null);
  let closeUnits = $state(1);

  let wfmSummary = $derived.by(() => {
    let sellCount = 0;
    let sellUnits = 0;
    let sellPlat = 0;
    let buyCount = 0;
    let buyUnits = 0;
    let buyPlat = 0;
    let hidden = 0;
    for (const order of store.wfmOrders) {
      if (!order.visible) hidden += 1;
      if (order.type === "sell") {
        sellCount += 1;
        sellUnits += order.quantity;
        sellPlat += order.platinum * order.quantity;
      } else {
        buyCount += 1;
        buyUnits += order.quantity;
        buyPlat += order.platinum * order.quantity;
      }
    }
    return {
      total: store.wfmOrders.length,
      sellCount,
      sellUnits,
      sellPlat,
      buyCount,
      buyUnits,
      buyPlat,
      hidden,
    };
  });

  function isOrderUndercut(order: WfmEnrichedOrder): boolean {
    if (!order.visible) return false;
    if (order.type === "sell") {
      return order.market_ask !== null && order.platinum > order.market_ask;
    }
    return order.market_bid !== null && order.platinum < order.market_bid;
  }

  function quickBeatTarget(order: WfmEnrichedOrder): number | null {
    if (order.type === "sell") {
      if (order.market_ask === null || order.platinum <= order.market_ask) return null;
      const next = Math.max(1, order.market_ask - 1);
      return next < order.platinum ? next : null;
    }
    if (order.market_bid === null || order.platinum >= order.market_bid) return null;
    const next = order.market_bid + 1;
    return next > order.platinum ? next : null;
  }

  let sortedWfmOrders = $derived.by(() => {
    const q = wfmQuery.trim().toLowerCase();
    const filtered = store.wfmOrders.filter((order) => {
      if (sideFilter !== "all" && order.type !== sideFilter) return false;
      if (quickFilter === "undercut" && !isOrderUndercut(order)) return false;
      if (quickFilter === "hidden" && order.visible) return false;
      if (!q) return true;
      return (
        order.name.toLowerCase().includes(q) ||
        order.russian_name.toLowerCase().includes(q) ||
        order.slug.toLowerCase().includes(q)
      );
    });
    if (wfmSort === "default") return filtered;
    return [...filtered].sort((a, b) => {
      if (wfmSort === "price_desc") return b.platinum - a.platinum;
      if (wfmSort === "qty_desc") return b.quantity - a.quantity || b.platinum - a.platinum;
      const diffA = a.type === "sell"
        ? (a.market_ask !== null ? a.platinum - a.market_ask : -999999)
        : (a.market_bid !== null ? a.market_bid - a.platinum : -999999);
      const diffB = b.type === "sell"
        ? (b.market_ask !== null ? b.platinum - b.market_ask : -999999)
        : (b.market_bid !== null ? b.market_bid - b.platinum : -999999);
      return diffB - diffA;
    });
  });

  let visibleWfmOrders = $derived(
    stabilizeOrderOnHover(sortedWfmOrders, (o) => o.id, frozenOrderIds),
  );

  $effect(() => {
    void sideFilter;
    void quickFilter;
    void wfmSort;
    void wfmQuery;
    wfmPage = 1;
    openMenu = null;
    frozenOrderIds = null;
  });

  let pagedWfmOrders = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(visibleWfmOrders.length / wfmPageSize));
    const safePage = Math.max(1, Math.min(wfmPage, totalPages));
    const start = (safePage - 1) * wfmPageSize;
    return visibleWfmOrders.slice(start, start + wfmPageSize);
  });

  let activeMenuOrder = $derived.by(() => {
    if (openMenu?.kind !== "wfm") return null;
    return visibleWfmOrders.find((o) => o.id === openMenu?.id) ?? null;
  });

  function toggleWfmMenu(event: MouseEvent, orderId: string): void {
    event.stopPropagation();
    if (openMenu?.kind === "wfm" && openMenu.id === orderId) {
      openMenu = null;
      return;
    }
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const menuHeight = 132;
    const openUpward = window.innerHeight - rect.bottom < menuHeight + 16;
    openMenu = {
      kind: "wfm",
      id: orderId,
      top: openUpward ? Math.max(8, rect.top - menuHeight - 6) : rect.bottom + 6,
      right: Math.max(8, window.innerWidth - rect.right),
    };
  }

  onMount(() => {
    void store.setActiveQueueScope("portfolio");
    if (store.wfmConnected && store.wfmOrders.length === 0 && !store.wfmLoading) {
      void store.refreshWfmOrders(true);
    } else if (store.wfmOrders.length > 0) {
      store.backfillPortfolioIfNeeded(false);
    }
  });

  function openEditOrder(order: WfmEnrichedOrder): void {
    editingOrder = order;
    editPrice = order.platinum;
    editQty = order.quantity;
    editVisible = order.visible;
  }

  function menuEditOrder(order: WfmEnrichedOrder): void {
    openMenu = null;
    openEditOrder(order);
  }

  function menuToggleOrderVisibility(order: WfmEnrichedOrder): void {
    openMenu = null;
    void store.updateWfmOrder(order.id, { visible: !order.visible });
  }

  function menuOpenExternal(url: string): void {
    openMenu = null;
    void openExternalUrl(url);
  }

  async function confirmEditOrder(event: Event): Promise<void> {
    event.preventDefault();
    if (!editingOrder) return;
    const order = editingOrder;
    const nextPrice = Number(editPrice);
    const nextQty = Number(editQty);
    const orderChanged =
      nextPrice !== order.platinum || nextQty !== order.quantity || editVisible !== order.visible;

    let ok = true;
    if (orderChanged) {
      ok = await store.updateWfmOrder(order.id, {
        platinum: nextPrice,
        quantity: nextQty,
        visible: editVisible,
      });
    }
    if (!ok) return;
    editingOrder = null;
  }

  function openCloseOrder(order: WfmEnrichedOrder): void {
    closingOrder = order;
    closeUnits = 1;
  }

  async function confirmCloseOrder(event: Event): Promise<void> {
    event.preventDefault();
    if (!closingOrder) return;
    const order = closingOrder;
    const units = Math.max(1, Math.min(order.quantity, Math.trunc(Number(closeUnits)) || 1));
    const ok = await store.closeWfmOrder(order, units);
    if (!ok) return;
    closingOrder = null;
  }

  async function refreshActive(): Promise<void> {
    if (store.wfmConnected) {
      await store.refreshWfmOrders(false);
    }
  }
</script>

<svelte:window
  onclick={() => (openMenu = null)}
  onkeydown={(e) => {
    if (e.key === "Escape") {
      openMenu = null;
      editingOrder = null;
      closingOrder = null;
    }
  }}
/>

<div class="page" onscroll={() => (openMenu = null)}>
  <div class="row wrap" style="margin-bottom: 14px; gap: 10px;">
    <h2 class="page-title">Ордера WFM</h2>
    <div class="spacer"></div>
    {#if store.wfmUpdatedAt}
      <span class="muted num" style="font-size: 11px;">
        Обновлено {formatDate(store.wfmUpdatedAt)}
      </span>
    {/if}
    <button
      class="sm"
      disabled={store.wfmLoading}
      onclick={() => void refreshActive()}
    >
      <Icon name="refresh" size={13} />
      <span>{store.wfmLoading ? "Обновление…" : "Обновить"}</span>
    </button>
  </div>

  {#if true}
    {#if !store.wfmProfile}
      <div class="panel connect-card">
        <div style="font-weight: 600; font-size: 14px; margin-bottom: 6px;">
          Подключите Warframe Market (JWT)
        </div>
        <p class="muted" style="margin: 0 0 12px 0; font-size: 12px; max-width: 560px;">
          После подключения здесь отобразятся ваши текущие ордера с Warframe Market с ценами конкурентов,
          быстрым редактированием и закрытием продаж.
        </p>
        {#if store.wfmError}
          <div class="wfm-error" style="margin-bottom: 12px;">{store.wfmError}</div>
        {/if}
        <div class="row wrap" style="gap: 8px;">
          <button class="primary sm" onclick={() => (store.activeTab = "settings")}>
            Подключить JWT в Настройках
          </button>
        </div>
      </div>
    {:else}
      <div class="metrics-strip" style="margin-bottom: 14px;">
        <div class="metric-cell">
          <div class="metric-label">Аккаунт WFM</div>
          <div class="metric-value">{store.wfmProfile.ingameName}</div>
          <div class="muted" style="font-size: 11px;">
            ордеров: {wfmSummary.total}{wfmSummary.hidden > 0 ? ` · скрыто: ${wfmSummary.hidden}` : ""}
          </div>
        </div>
        <div class="metric-cell">
          <div class="metric-label">На продаже (sell)</div>
          <div class="metric-value positive">{wfmSummary.sellPlat} пл.</div>
          <div class="muted" style="font-size: 11px;">
            {wfmSummary.sellCount} поз. · {wfmSummary.sellUnits} шт.
          </div>
        </div>
        <div class="metric-cell">
          <div class="metric-label">Запросы покупки (buy)</div>
          <div class="metric-value gold">{wfmSummary.buyPlat} пл.</div>
          <div class="muted" style="font-size: 11px;">
            {wfmSummary.buyCount} поз. · {wfmSummary.buyUnits} шт.
          </div>
        </div>
        <div class="metric-cell">
          <div class="metric-label">Перебиты</div>
          <div class="metric-value">{store.wfmUndercutCount}</div>
          <div class="muted" style="font-size: 11px;">
            инвентарь: {store.inventoryItems.length} поз.
          </div>
        </div>
      </div>

      {#if store.wfmError}
        <div class="wfm-error" style="margin-bottom: 12px;">{store.wfmError}</div>
      {/if}

      <WfmQueueBar scope="portfolio" label="Загрузка цен конкурентов WFM" />

      <div class="row wrap" style="margin-bottom: 12px; gap: 8px;">
        <div class="segmented">
          <button
            class="seg-btn"
            class:active={sideFilter === "all"}
            onclick={() => (sideFilter = "all")}
          >
            Все ({wfmSummary.total})
          </button>
          <button
            class="seg-btn"
            class:active={sideFilter === "sell"}
            onclick={() => (sideFilter = "sell")}
          >
            Продажа ({wfmSummary.sellCount})
          </button>
          <button
            class="seg-btn"
            class:active={sideFilter === "buy"}
            onclick={() => (sideFilter = "buy")}
          >
            Покупка ({wfmSummary.buyCount})
          </button>
        </div>

        <button
          type="button"
          class="chip"
          class:active-gold={quickFilter === "undercut"}
          onclick={() => (quickFilter = quickFilter === "undercut" ? "all" : "undercut")}
          title="Показать видимые ордера, у которых конкурент предлагает лучшую цену"
        >
          <span>Перебитые</span>
          {#if store.wfmUndercutCount > 0}
            <span class="num">({store.wfmUndercutCount})</span>
          {/if}
        </button>

        {#if wfmSummary.hidden > 0}
          <button
            type="button"
            class="chip"
            class:active={quickFilter === "hidden"}
            onclick={() => (quickFilter = quickFilter === "hidden" ? "all" : "hidden")}
          >
            Скрытые ({wfmSummary.hidden})
          </button>
        {/if}
        <div class="spacer"></div>
        <select bind:value={wfmSort} aria-label="Сортировка ордеров">
          <option value="default">Сорт: По умолчанию</option>
          <option value="diff_desc">Сорт: Отклонение ↓</option>
          <option value="price_desc">Сорт: Цена ↓</option>
          <option value="qty_desc">Сорт: Кол-во ↓</option>
        </select>
        <input
          type="search"
          data-page-search
          placeholder="Фильтр по названию…"
          bind:value={wfmQuery}
          style="width: 200px;"
        />
      </div>

      {#if store.wfmLoading && store.wfmOrders.length === 0}
        <div class="empty-state">Загрузка ордеров Warframe Market…</div>
      {:else if visibleWfmOrders.length === 0}
        <div class="empty-state">
          {#if store.wfmOrders.length === 0}
            На Warframe Market нет активных ордеров. Вы можете выставить предметы прямо из вкладки «Инвентарь».
          {:else}
            Нет ордеров под выбранный фильтр.
          {/if}
        </div>
      {:else}
        <div
          class="table-box"
          role="region"
          aria-label="Таблица ордеров WFM"
          onmouseenter={() => {
            frozenOrderIds = sortedWfmOrders.map((o) => o.id);
          }}
          onmouseleave={() => {
            frozenOrderIds = null;
          }}
        >
          <table>
            <thead>
              <tr>
                <th>Предмет</th>
                <th>Цена WFM</th>
                <th>Рынок</th>
                <th style="text-align: right;">Действия</th>
              </tr>
            </thead>
            <tbody>
              {#each pagedWfmOrders as order (order.id)}
                {@const marketRef = order.type === "sell" ? order.market_ask : order.market_bid}
                {@const diff = marketRef !== null ? order.platinum - marketRef : null}
                {@const busy = store.wfmMutatingId === order.id}
                {@const beatPrice = quickBeatTarget(order)}
                {@const isQueued = Boolean(order.slug && store.wfmQueuedSlugs.has(order.slug))}
                {@const cellState = resolveCellPriceState({
                  hasValue: marketRef !== null,
                  priceUpdatedAt: order.price_updated_at,
                  isQueued,
                })}
                <tr class:hidden-order={!order.visible}>
                  <td>
                    <div class="row wrap" style="gap: 6px;">
                      <span class={`pill ${order.type === "sell" ? "high" : "mid"}`}>
                        {order.type === "sell" ? "Sell" : "Buy"}
                      </span>
                      <strong style="font-weight: 500;">{order.russian_name || order.name}</strong>
                      {#if order.rank !== undefined && order.rank !== null}
                        <span class="pill">R{order.rank}</span>
                      {/if}
                      {#if order.vaulted}
                        <span class="pill mid">Vault</span>
                      {/if}
                      {#if !order.visible}
                        <span class="pill">Скрыт</span>
                      {/if}
                    </div>
                    {#if order.russian_name}
                      <div class="muted" style="font-size: 11px;">{order.name}</div>
                    {/if}
                  </td>
                  <td class="num">
                    <strong>{order.platinum} пл.</strong>
                    <span class="muted"> × {order.quantity}</span>
                    {#if order.quantity > 1}
                      <div class="muted" style="font-size: 11px;">
                        сумма {order.platinum * order.quantity} пл.
                      </div>
                    {/if}
                  </td>
                  <td class="num">
                    {#if cellState === "loading"}
                      <span class="cell-skeleton" title="В очереди на загрузку с Warframe Market"></span>
                    {:else if marketRef !== null}
                      <div class:stale-val={cellState === "refreshing_stale"}>
                        <span class="muted" style="font-size: 11px;">
                          {order.type === "sell" ? "мин. ask" : "макс. bid"}:
                        </span>
                        <strong>{marketRef} пл.</strong>
                        {#if diff !== null && diff !== 0}
                          <span
                            class={order.type === "sell"
                              ? diff > 0
                                ? "negative"
                                : "positive"
                              : diff < 0
                                ? "negative"
                                : "positive"}
                            style="font-size: 11px; margin-left: 4px;"
                          >
                            {formatSigned(diff)}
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
                      </div>
                    {:else if cellState === "empty_checked"}
                      <span class="muted" style="font-size: 11px;">Нет в игре</span>
                    {:else}
                      <span class="muted" style="font-size: 11px;">—</span>
                    {/if}
                  </td>
                  <td style="text-align: right;">
                    <div class="row" style="justify-content: flex-end; gap: 6px;">
                      {#if beatPrice !== null}
                        <button
                          class="sm"
                          disabled={busy}
                          title={order.type === "sell"
                            ? `Поставить ${beatPrice} пл. (на 1 пл. дешевле конкурента)`
                            : `Поставить ${beatPrice} пл. (на 1 пл. выше конкурента)`}
                          onclick={() => void store.updateWfmOrder(order.id, { platinum: beatPrice })}
                        >
                          {beatPrice} пл.
                        </button>
                      {/if}
                      <button
                        class="sm sold-btn"
                        title={order.type === "sell" ? "Продано / закрыть ордер" : "Куплено / закрыть ордер"}
                        disabled={busy}
                        onclick={() => openCloseOrder(order)}
                      >
                        <Icon name="check" size={13} />
                        <span>{order.type === "sell" ? "Продано" : "Куплено"}</span>
                      </button>
                      <button
                        class="icon-btn danger"
                        title="Удалить ордер с WFM"
                        disabled={busy}
                        onclick={() => void store.deleteWfmOrder(order)}
                      >
                        <Icon name="trash" size={14} />
                      </button>
                      <button
                        class="icon-btn ghost menu-trigger"
                        class:active={openMenu?.kind === "wfm" && openMenu.id === order.id}
                        title="Ещё действия"
                        disabled={busy}
                        onclick={(e) => toggleWfmMenu(e, order.id)}
                      >
                        ⋯
                      </button>
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
          <Pagination
            total={visibleWfmOrders.length}
            bind:page={wfmPage}
            bind:pageSize={wfmPageSize}
            onPageChange={() => (openMenu = null)}
          />
        </div>
      {/if}
    {/if}
  {/if}
</div>

{#if openMenu?.kind === "wfm" && activeMenuOrder}
  {@const order = activeMenuOrder}
  {@const busy = store.wfmMutatingId === order.id}
  <div
    class="row-menu"
    role="menu"
    tabindex="-1"
    style={`top: ${openMenu.top}px; right: ${openMenu.right}px;`}
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => {
      if (e.key === "Escape") openMenu = null;
    }}
  >
    <button
      type="button"
      class="row-menu-item"
      role="menuitem"
      disabled={busy}
      onclick={() => menuEditOrder(order)}
    >
      <Icon name="edit" size={14} />
      <span>Изменить</span>
    </button>
    <button
      type="button"
      class="row-menu-item"
      role="menuitem"
      disabled={busy}
      onclick={() => menuToggleOrderVisibility(order)}
    >
      <Icon name={order.visible ? "eye-off" : "eye"} size={14} />
      <span>{order.visible ? "Скрыть на WFM" : "Показать на WFM"}</span>
    </button>
    {#if order.item_url}
      <button
        type="button"
        class="row-menu-item"
        role="menuitem"
        onclick={() => menuOpenExternal(order.item_url)}
      >
        <Icon name="external" size={14} />
        <span>Открыть на WFM</span>
      </button>
    {/if}
  </div>
{/if}

{#if editingOrder}
  {@const marketRef = editingOrder.type === "sell" ? editingOrder.market_ask : editingOrder.market_bid}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) editingOrder = null;
    }}
  >
    <form class="modal" onsubmit={confirmEditOrder}>
      <div class="row" style="margin-bottom: 14px;">
        <strong style="font-size: 14px;">
          Изменить ордер · {editingOrder.russian_name || editingOrder.name}
        </strong>
        <div class="spacer"></div>
        <button type="button" class="icon-btn ghost" onclick={() => (editingOrder = null)}>
          <Icon name="close" size={14} />
        </button>
      </div>
      <div style="display: flex; flex-direction: column; gap: 12px;">
        <label class="field">
          <span class="muted">Цена (пл.)</span>
          <input type="number" min="1" max="900000" bind:value={editPrice} required />
        </label>
        {#if marketRef !== null}
          <div class="row wrap" style="gap: 6px;">
            <span class="muted" style="font-size: 11px;">Рынок: {marketRef} пл.</span>
            {#if marketRef > 1}
              <button
                type="button"
                class="sm"
                onclick={() => (editPrice = Math.max(1, marketRef - 1))}
              >
                -1 пл. ({marketRef - 1})
              </button>
            {/if}
            <button type="button" class="sm" onclick={() => (editPrice = marketRef)}>
              Рынок ({marketRef})
            </button>
            <button type="button" class="sm" onclick={() => (editPrice = marketRef + 1)}>
              +1 пл. ({marketRef + 1})
            </button>
          </div>
        {/if}
        <label class="field">
          <span class="muted">Количество</span>
          <input type="number" min="1" max="999" bind:value={editQty} required />
        </label>
        <label class="check-row">
          <input type="checkbox" bind:checked={editVisible} />
          <span>Видим на Warframe Market</span>
        </label>
        <div class="row" style="justify-content: flex-end; margin-top: 4px;">
          <button type="button" class="ghost" onclick={() => (editingOrder = null)}>Отмена</button>
          <button type="submit" class="primary" disabled={store.wfmMutatingId === editingOrder.id}>
            {store.wfmMutatingId === editingOrder.id ? "Сохранение…" : "Сохранить"}
          </button>
        </div>
      </div>
    </form>
  </div>
{/if}

{#if closingOrder}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) closingOrder = null;
    }}
  >
    <form class="modal" onsubmit={confirmCloseOrder}>
      <div class="row" style="margin-bottom: 14px;">
        <strong style="font-size: 14px;">
          Закрыть ордер · {closingOrder.russian_name || closingOrder.name}
        </strong>
        <div class="spacer"></div>
        <button type="button" class="icon-btn ghost" onclick={() => (closingOrder = null)}>
          <Icon name="close" size={14} />
        </button>
      </div>
      <div style="display: flex; flex-direction: column; gap: 12px;">
        <div class="muted" style="font-size: 12px;">
          Цена ордера: <strong style="color: var(--text);">{closingOrder.platinum} пл.</strong>
          · доступно {closingOrder.quantity} шт.
        </div>
        <label class="field">
          <span class="muted">Сколько штук закрыть</span>
          <input
            type="number"
            min="1"
            max={closingOrder.quantity}
            bind:value={closeUnits}
            required
          />
        </label>
        <div class="row" style="justify-content: flex-end; margin-top: 4px;">
          <button type="button" class="ghost" onclick={() => (closingOrder = null)}>Отмена</button>
          <button type="submit" class="primary" disabled={store.wfmMutatingId === closingOrder.id}>
            {store.wfmMutatingId === closingOrder.id ? "Закрытие…" : "Подтвердить"}
          </button>
        </div>
      </div>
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
    margin: 0;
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

  .connect-card {
    padding: 18px;
  }

  .wfm-error {
    font-size: 12px;
    color: var(--negative);
    background: rgba(248, 113, 113, 0.1);
    border: 1px solid rgba(248, 113, 113, 0.35);
    border-radius: var(--radius);
    padding: 7px 10px;
  }

  .table-box {
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    overflow: hidden;
  }

  tr.hidden-order {
    opacity: 0.65;
  }

  .sold-btn {
    color: var(--positive);
    border-color: rgba(52, 211, 153, 0.3);
    background: rgba(52, 211, 153, 0.08);
  }

  .sold-btn:hover:not(:disabled) {
    background: rgba(52, 211, 153, 0.16);
    border-color: rgba(52, 211, 153, 0.5);
  }

  .menu-trigger {
    font-size: 16px;
    line-height: 1;
    letter-spacing: 0.02em;
  }

  .menu-trigger.active {
    background: var(--bg-active);
    color: var(--text);
  }

  .row-menu {
    position: fixed;
    z-index: 60;
    min-width: 210px;
    padding: 4px;
    background: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.55);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-menu-item {
    width: 100%;
    justify-content: flex-start;
    gap: 8px;
    padding: 7px 10px;
    border: none;
    background: transparent;
    color: var(--text);
    font-size: 12px;
    font-weight: 400;
    border-radius: 4px;
  }

  .row-menu-item:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 13px;
  }
</style>
