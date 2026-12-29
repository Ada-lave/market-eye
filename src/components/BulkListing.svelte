<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { publishQueue } from "../lib/listingQueue";
  import { store } from "../lib/store.svelte";
  import type { InventoryItemResponse } from "../lib/types";
  import Icon from "./Icon.svelte";

  let { items, close }: { items: InventoryItemResponse[]; close: () => void } = $props();
  const owner = untrack(() => store.wfmProfile?.id);
  let rows = $state(
    untrack(() =>
      items.map((item) => ({
        item,
        price: item.platinum ?? 1,
        quantity: Math.max(1, item.quantity),
        done: false,
      })),
    ),
  );
  let offset = $state(0);
  let visible = $state(true);
  let running = $state(false);
  let stop = $state(false);
  let message = $state("");

  let count = $derived(rows.filter((row) => row.done).length);
  let total = $derived(rows.reduce((sum, row) => sum + (row.price || 0) * (row.quantity || 0), 0));
  let pct = $derived(rows.length > 0 ? Math.round((count / rows.length) * 100) : 0);

  onDestroy(() => {
    stop = true;
  });

  function removeRow(slug: string): void {
    if (running) return;
    rows = rows.filter((r) => r.item.slug !== slug);
    if (rows.length === 0) close();
  }

  function applyOffset(next: number): void {
    offset = next;
    for (const row of rows) {
      if (!row.done) {
        row.price = Math.max(1, (row.item.platinum ?? 1) + offset);
      }
    }
  }

  async function publish(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (running || rows.length === 0) return;
    running = true;
    stop = false;
    message = "";
    try {
      if (store.wfmLoading) {
        message = "Дождитесь обновления списка ордеров и повторите выбор.";
        return;
      }
      await store.refreshWfmOrders(true);
      if (store.wfmError) {
        message = store.wfmError;
        return;
      }
      const listedIds = new Set(
        store.wfmOrders.filter((o) => o.type === "sell").map((o) => o.itemId),
      );
      const result = await publishQueue(
        rows,
        () => stop || !owner || store.wfmProfile?.id !== owner,
        (slug) => {
          const current = store.inventoryItems.find((i) => i.slug === slug);
          if (
            !current?.item_id ||
            current.quantity < 1 ||
            listedIds.has(current.item_id) ||
            store.wfmSellBySlug.has(slug)
          ) {
            return 0;
          }
          return 999;
        },
        ({ item, price, quantity }) =>
          store.createWfmSellOrder({
            itemId: item.item_id,
            slug: item.slug,
            name: item.russian_name || item.name,
            platinum: price,
            quantity,
            visible,
          }),
      );
      if (result === "stopped") message = "Очередь остановлена.";
      if (result === "changed") message = "Инвентарь или ордера изменились. Проверьте выбор.";
      if (result === "failed") {
        message = store.wfmError || "Публикация остановлена. Проверьте ордера WFM.";
      }
    } finally {
      running = false;
    }
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && !running) close();
  }}
/>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget && !running) close();
  }}
>
  <form
    class="modal"
    style="width: min(700px, 95vw); max-height: 90vh; display: flex; flex-direction: column;"
    onsubmit={publish}
  >
    <div class="row" style="margin-bottom: 10px;">
      <div>
        <strong style="font-size: 14px;">Массовое выставление на Warframe Market</strong>
        <div class="muted" style="font-size: 11px;">
          Позиций в очереди: {rows.length} · сумма {total} пл.
        </div>
      </div>
      <div class="spacer"></div>
      {#if !running}
        <button type="button" class="icon-btn ghost" aria-label="Закрыть" onclick={close}>
          <Icon name="close" size={14} />
        </button>
      {/if}
    </div>

    <fieldset disabled={running || count === rows.length} class="bulk-body">
      <div class="row wrap" style="margin-bottom: 10px; gap: 10px;">
        <div class="segmented">
          <button
            type="button"
            class="seg-btn"
            class:active={offset === -1}
            onclick={() => applyOffset(-1)}
          >
            Рынок − 1 пл.
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={offset === 0}
            onclick={() => applyOffset(0)}
          >
            По рынку
          </button>
          <button
            type="button"
            class="seg-btn"
            class:active={offset === 1}
            onclick={() => applyOffset(1)}
          >
            Рынок + 1 пл.
          </button>
        </div>

        <div class="spacer"></div>

        <label class="row" style="font-size: 12px; cursor: pointer;">
          <input type="checkbox" bind:checked={visible} />
          <span>Видимые ордера</span>
        </label>
      </div>

      <div class="table-box bulk-table-wrap">
        <table>
          <thead>
            <tr>
              <th>Предмет</th>
              <th>Цена (пл.)</th>
              <th>Кол-во</th>
              <th style="text-align: right;">Сумма</th>
              <th style="width: 36px;"></th>
            </tr>
          </thead>
          <tbody>
            {#each rows as row (row.item.slug)}
              <tr class:done-row={row.done}>
                <td>
                  <div class="row" style="gap: 6px;">
                    {#if row.done}
                      <span class="positive"><Icon name="check" size={13} /></span>
                    {/if}
                    <strong style="font-weight: 500;">
                      {row.item.russian_name || row.item.name}
                    </strong>
                  </div>
                </td>
                <td>
                  <input
                    required
                    type="number"
                    min="1"
                    max="900000"
                    disabled={row.done}
                    bind:value={row.price}
                  />
                </td>
                <td>
                  <input
                    required
                    type="number"
                    min="1"
                    max="999"
                    disabled={row.done}
                    bind:value={row.quantity}
                    style="width: 70px;"
                  />
                </td>
                <td class="num" style="text-align: right;">
                  <strong>{(row.price || 0) * (row.quantity || 0)} пл.</strong>
                </td>
                <td style="text-align: right;">
                  {#if !row.done && !running}
                    <button
                      type="button"
                      class="icon-btn ghost"
                      title="Убрать из очереди"
                      aria-label="Убрать из очереди"
                      onclick={() => removeRow(row.item.slug)}
                    >
                      <Icon name="close" size={12} />
                    </button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </fieldset>

    <div class="bulk-progress">
      <div class="row" style="font-size: 12px; margin-bottom: 5px;">
        <span class="muted">Прогресс публикации</span>
        <div class="spacer"></div>
        <span class="num">
          <strong>{count}</strong> / {rows.length} ({pct}%)
        </span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" style={`width: ${pct}%;`}></div>
      </div>
    </div>

    {#if message}
      <div class="err-banner">{message}</div>
    {/if}

    <div class="row" style="justify-content: flex-end; margin-top: 14px; gap: 8px;">
      {#if running}
        <button type="button" class="danger" disabled={stop} onclick={() => (stop = true)}>
          {stop ? "Остановка…" : "Остановить"}
        </button>
      {:else}
        <button type="button" class="ghost" onclick={close}>Закрыть</button>
        {#if count < rows.length && !message}
          <button class="primary" type="submit">
            <Icon name="tag" size={13} />
            <span>Опубликовать ({rows.length - count})</span>
          </button>
        {/if}
      {/if}
    </div>
  </form>
</div>

<style>
  .bulk-body {
    border: 0;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }

  .bulk-table-wrap {
    max-height: 46vh;
    overflow: auto;
  }

  input[type="number"] {
    width: 90px;
    padding: 4px 8px;
  }

  tr.done-row {
    background: rgba(52, 211, 153, 0.06);
  }

  .bulk-progress {
    margin-top: 12px;
  }

  .progress-track {
    height: 6px;
    border-radius: 999px;
    background: var(--bg-surface);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    background: var(--positive);
    border-radius: 999px;
    transition: width 0.2s ease;
  }

  .err-banner {
    margin-top: 10px;
    padding: 8px 10px;
    border-radius: var(--radius);
    border: 1px solid rgba(248, 113, 113, 0.35);
    background: rgba(248, 113, 113, 0.08);
    color: var(--negative);
    font-size: 12px;
  }
</style>
