<script lang="ts" module>
  import { use } from "echarts/core";
  import { BarChart, LineChart } from "echarts/charts";
  import { DataZoomComponent, LegendComponent } from "echarts/components";

  use([LineChart, BarChart, DataZoomComponent, LegendComponent]);
</script>

<script lang="ts">
  import { openExternalUrl } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type { MarketCatalogItem, MarketOrderbook, MarketPoint } from "../lib/types";
  import EChart, { type Palette } from "./EChart.svelte";
  import Icon from "./Icon.svelte";
  import ItemThumb from "./ItemThumb.svelte";

  let { item, close }: { item: MarketCatalogItem; close: () => void } = $props();

  const PERIODS = [7, 30, 90] as const;
  let days = $state<(typeof PERIODS)[number]>(30);
  let history = $state<MarketPoint[]>([]);
  let historyLoading = $state(true);
  let orderbook = $state<MarketOrderbook | null>(null);
  let ordersLoading = $state(true);
  let watchPrice = $state(10);
  let watchBusy = $state(false);
  let sellPrice = $state(10);
  let sellQty = $state(1);
  let sellBusy = $state(false);

  let owned = $derived(store.inventoryItems.find((i) => i.slug === item.slug && i.quantity > 0));

  $effect(() => {
    const slug = item.slug;
    const d = days;
    let active = true;
    historyLoading = true;
    store.client
      .marketHistory(slug, d)
      .then((rows) => {
        if (active) history = rows;
      })
      .catch(() => {
        if (active) history = [];
      })
      .finally(() => {
        if (active) historyLoading = false;
      });
    return () => {
      active = false;
    };
  });

  $effect(() => {
    const slug = item.slug;
    let active = true;
    ordersLoading = true;
    store.client
      .marketOrders(slug)
      .then((book) => {
        if (!active) return;
        orderbook = book;
        if (book.ask && book.ask > 0) {
          watchPrice = Math.max(1, book.ask - 1);
          sellPrice = book.ask;
        }
      })
      .catch(() => {
        if (active) orderbook = null;
      })
      .finally(() => {
        if (active) ordersLoading = false;
      });
    return () => {
      active = false;
    };
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      close();
    }
  }

  async function addToWatch(event: Event) {
    event.preventDefault();
    watchBusy = true;
    try {
      await store.client.watchAdd(item.slug, Math.max(1, Number(watchPrice) || 1), 0);
      store.watchRevision++;
      store.pushToast(`Добавлено в «Желаемое»: ${item.label} ≤ ${watchPrice} пл.`);
    } catch (error) {
      store.pushToast(
        error instanceof Error ? error.message : "Не удалось сохранить порог",
        "error",
      );
    } finally {
      watchBusy = false;
    }
  }

  async function quickSell(event: Event) {
    event.preventDefault();
    sellBusy = true;
    try {
      await store.createWfmSellOrder({
        slug: item.slug,
        name: item.label,
        platinum: Math.max(1, Number(sellPrice) || 1),
        quantity: Math.max(1, Number(sellQty) || 1),
        visible: true,
      });
    } finally {
      sellBusy = false;
    }
  }

  function whisperBuy(seller: string, platinum: number): void {
    const text = `/w ${seller} Hi! I want to buy ${item.name_en} for ${platinum} platinum. (warframe.market)`;
    void store.copyWhisper(text, "Команда /w");
  }

  function options(rows: MarketPoint[], c: Palette) {
    return {
      legend: { top: 0, textStyle: { color: c.text, fontSize: 11 }, itemWidth: 12 },
      tooltip: { trigger: "axis", confine: true },
      axisPointer: { link: [{ xAxisIndex: "all" }] },
      grid: [
        { top: 40, bottom: "38%", left: 46, right: 20 },
        { top: "68%", bottom: 48, left: 46, right: 20 },
      ],
      xAxis: [0, 1].map((gridIndex) => ({
        type: "time",
        gridIndex,
        axisLabel: { color: c.muted, hideOverlap: true, fontSize: 10 },
      })),
      yAxis: [
        {
          type: "value",
          gridIndex: 0,
          scale: true,
          splitNumber: 3,
          splitLine: { lineStyle: { color: c.border } },
          axisLabel: { color: c.muted, fontSize: 10 },
        },
        {
          type: "value",
          gridIndex: 1,
          splitNumber: 2,
          splitLine: { lineStyle: { color: c.border } },
          axisLabel: { color: c.muted, fontSize: 10 },
        },
      ],
      dataZoom: [
        { type: "inside", xAxisIndex: [0, 1] },
        { type: "slider", xAxisIndex: [0, 1], height: 18, bottom: 6 },
      ],
      series: [
        {
          type: "line",
          name: "Макс.",
          color: c.info,
          xAxisIndex: 0,
          yAxisIndex: 0,
          showSymbol: rows.length < 20,
          data: rows.map((p) => [p.sampled * 1000, p.ask]),
        },
        {
          type: "line",
          name: "Медиана",
          color: c.gold,
          xAxisIndex: 0,
          yAxisIndex: 0,
          showSymbol: rows.length < 20,
          data: rows.map((p) => [p.sampled * 1000, p.mid]),
        },
        {
          type: "line",
          name: "Мин.",
          color: c.positive,
          xAxisIndex: 0,
          yAxisIndex: 0,
          showSymbol: rows.length < 20,
          data: rows.map((p) => [p.sampled * 1000, p.bid]),
        },
        {
          type: "bar",
          name: "Объём",
          color: c.info,
          xAxisIndex: 1,
          yAxisIndex: 1,
          data: rows.map((p) => [p.sampled * 1000, p.volume]),
        },
      ],
    };
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div
  class="drawer-backdrop"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) close();
  }}
>
  <aside class="drawer panel" aria-label={item.label}>
    <div class="row" style="gap: 10px;">
      <ItemThumb src={item.image_url} alt={item.label} size={40} />
      <div style="min-width: 0;">
        <div class="title">{item.label}</div>
        <div class="muted" style="font-size: 12px;">
          {item.category}
          {#if orderbook?.ask}
            · Ask <strong class="gold">{orderbook.ask} пл.</strong>
          {/if}
          {#if orderbook?.bid}
            · Bid <strong class="positive">{orderbook.bid} пл.</strong>
          {/if}
        </div>
      </div>
      <div class="spacer"></div>
      <button class="ghost" onclick={() => void openExternalUrl(item.item_url)}>
        WFM
      </button>
      <button class="icon-btn ghost" aria-label="Закрыть" onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </div>

    <div class="row" style="gap: 8px; margin-top: 12px;">
      <span class="muted" style="font-size: 12px;">История продаж:</span>
      <div class="segmented">
        {#each PERIODS as p}
          <button class="seg-btn" class:active={days === p} onclick={() => (days = p)}>
            {p} дн.
          </button>
        {/each}
      </div>
    </div>

    <div class="chart-box">
      {#if historyLoading}
        <div class="center muted" style="height: 100%;">Загрузка истории…</div>
      {:else if history.length === 0}
        <div class="center muted" style="height: 100%;">Нет данных истории за этот период.</div>
      {:else}
        <EChart height="256px" options={(c) => options(history, c)} />
      {/if}
    </div>

    <div class="grid-two">
      <div class="subpanel">
        <div class="subhead">Продавцы (в игре)</div>
        {#if ordersLoading}
          <div class="muted" style="font-size: 12px;">Загрузка…</div>
        {:else if !orderbook || orderbook.sellers.length === 0}
          <div class="muted" style="font-size: 12px;">Нет активных продавцов</div>
        {:else}
          <div class="ob-list">
            {#each orderbook.sellers.slice(0, 6) as row (row.id)}
              <div class="ob-row">
                <span class="name">{row.seller}</span>
                <span class="num gold">{row.platinum} пл.</span>
                <button
                  class="mini-btn"
                  title="Скопировать /w"
                  onclick={() => whisperBuy(row.seller, row.platinum)}
                >
                  /w
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>

      <div class="subpanel">
        <div class="subhead">Покупатели (в игре)</div>
        {#if ordersLoading}
          <div class="muted" style="font-size: 12px;">Загрузка…</div>
        {:else if !orderbook || orderbook.buyers.length === 0}
          <div class="muted" style="font-size: 12px;">Нет активных покупателей</div>
        {:else}
          <div class="ob-list">
            {#each orderbook.buyers.slice(0, 6) as row (row.id)}
              <div class="ob-row">
                <span class="name">{row.seller}</span>
                <span class="num positive">{row.platinum} пл.</span>
                <span class="muted" style="font-size: 11px;">×{row.quantity}</span>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <form class="action-form" onsubmit={addToWatch}>
      <span class="muted" style="font-size: 12px;">В «Желаемое» ≤</span>
      <input type="number" min="1" max="900000" bind:value={watchPrice} style="width: 90px;" />
      <button type="submit" class="ghost" disabled={watchBusy}>
        {watchBusy ? "…" : "Отслеживать"}
      </button>
    </form>

    {#if owned && store.wfmConnected}
      <form class="action-form" onsubmit={quickSell}>
        <span class="muted" style="font-size: 12px;">В инвентаре {owned.quantity} шт. · продать</span>
        <input type="number" min="1" bind:value={sellPrice} style="width: 80px;" />
        <input type="number" min="1" max={owned.quantity} bind:value={sellQty} style="width: 60px;" />
        <button type="submit" class="primary" disabled={sellBusy}>
          {sellBusy ? "…" : "На WFM"}
        </button>
      </form>
    {/if}
  </aside>
</div>

<style>
  .drawer-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: flex;
    justify-content: flex-end;
    z-index: 60;
  }

  .drawer {
    width: min(620px, 94vw);
    height: 100%;
    border-radius: 0;
    border-left: 1px solid var(--border);
    padding: 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .title {
    font-size: 15px;
    font-weight: 600;
  }

  .chart-box {
    height: 270px;
    min-height: 240px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 6px;
  }

  .grid-two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .subpanel {
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 10px;
  }

  .subhead {
    font-size: 12px;
    font-weight: 600;
    margin-bottom: 6px;
  }

  .ob-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .ob-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }

  .ob-row .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mini-btn {
    padding: 2px 6px;
    font-size: 11px;
    border-radius: 4px;
  }

  .action-form {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--border);
  }
</style>
