<script lang="ts">
  import { store } from "../lib/store.svelte";
  import type { MarketCatalogItem } from "../lib/types";
  import Icon from "./Icon.svelte";
  import ItemThumb from "./ItemThumb.svelte";
  import MarketItem from "./MarketItem.svelte";

  const CATEGORIES = [
    { id: "all", label: "Все" },
    { id: "Прайм-сеты", label: "Прайм-сеты" },
    { id: "Прайм-детали", label: "Прайм-детали" },
    { id: "Реликвии", label: "Реликвии" },
    { id: "Мистификаторы", label: "Мистификаторы" },
    { id: "Моды", label: "Моды" },
    { id: "Прочее", label: "Прочее" },
  ] as const;

  let query = $state("");
  let activeCategory = $state<string>("all");
  let items = $state<MarketCatalogItem[]>([]);
  let loading = $state(false);
  let error = $state("");
  let selected = $state<MarketCatalogItem | null>(null);

  $effect(() => {
    const q = query.trim();
    const cat = activeCategory;
    void store.catalogCount;
    let active = true;
    const timer = setTimeout(async () => {
      loading = true;
      error = "";
      try {
        const res = await store.client.marketSearch(q, cat, q ? 60 : 40);
        if (active) items = res;
      } catch (err) {
        if (active) error = err instanceof Error ? err.message : String(err);
      } finally {
        if (active) loading = false;
      }
    }, q ? 180 : 0);

    return () => {
      active = false;
      clearTimeout(timer);
    };
  });
</script>

<div class="page-head">
  <div>
    <h2 class="page-title">Рынок</h2>
    <p class="muted" style="margin: 2px 0 0 0; font-size: 12px;">
      Поиск по каталогу Warframe Market, живой стакан и история цен за 7, 30 или 90 дней.
    </p>
  </div>
  <div class="spacer"></div>
  <button
    class="ghost"
    disabled={store.catalogSyncing}
    onclick={() => void store.syncCatalog(true)}
    title="Обновить локальный каталог Warframe Market"
  >
    <Icon name="refresh" size={13} />
    <span>{store.catalogSyncing ? "Синхронизация…" : `Каталог (${store.catalogCount})`}</span>
  </button>
</div>

<div class="row wrap" style="gap: 8px; margin-bottom: 12px;">
  <div class="search-box" style="flex: 1; min-width: 240px;">
    <Icon name="search" size={14} />
    <input
      data-page-search
      type="text"
      bind:value={query}
      placeholder="Поиск предмета по русскому или английскому названию…"
    />
    {#if query}
      <button class="icon-btn ghost" aria-label="Очистить" onclick={() => (query = "")}>
        <Icon name="close" size={12} />
      </button>
    {/if}
  </div>

  <div class="segmented wrap">
    {#each CATEGORIES as cat}
      <button
        class="seg-btn"
        class:active={activeCategory === cat.id}
        onclick={() => (activeCategory = cat.id)}
      >
        {cat.label}
      </button>
    {/each}
  </div>
</div>

{#if error}
  <div class="empty-state" style="color: var(--danger);">{error}</div>
{:else if store.catalogCount === 0 && !store.catalogSyncing}
  <div class="empty-state">
    <p>Локальный каталог ещё не загружен.</p>
    <button class="primary" onclick={() => void store.syncCatalog(true)}>Загрузить каталог WFM</button>
  </div>
{:else if loading && items.length === 0}
  <div class="empty-state muted">Поиск по каталогу…</div>
{:else if items.length === 0}
  <div class="empty-state muted">Ничего не найдено. Попробуйте другой запрос или категорию.</div>
{:else}
  <div class="panel table-wrap">
    <table class="data-table">
      <thead>
        <tr>
          <th>Предмет</th>
          <th>Категория</th>
          <th class="num">Дукаты</th>
          <th>Статус</th>
          <th style="width: 90px;"></th>
        </tr>
      </thead>
      <tbody>
        {#each items as item (item.slug)}
          <tr
            class="clickable-row"
            onclick={() => (selected = item)}
          >
            <td>
              <div class="row" style="gap: 10px;">
                <ItemThumb src={item.image_url} alt={item.label} size={30} />
                <div style="min-width: 0;">
                  <div style="font-weight: 500;">{item.label}</div>
                  {#if item.name_en && item.name_en !== item.label}
                    <div class="muted" style="font-size: 11px;">{item.name_en}</div>
                  {/if}
                </div>
              </div>
            </td>
            <td class="muted">{item.category}</td>
            <td class="num">{item.ducats > 0 ? item.ducats : "—"}</td>
            <td>
              {#if item.vaulted}
                <span class="pill warn">В хранилище</span>
              {:else}
                <span class="muted">—</span>
              {/if}
            </td>
            <td style="text-align: right;">
              <button
                class="ghost"
                onclick={(e) => {
                  e.stopPropagation();
                  selected = item;
                }}
              >
                Открыть
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

{#if selected}
  <MarketItem item={selected} close={() => (selected = null)} />
{/if}

<style>
  .search-box {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    height: 34px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--surface-2, var(--surface));
  }

  .search-box input {
    flex: 1;
    border: none;
    background: transparent;
    color: var(--text);
    outline: none;
    padding: 0;
    min-width: 0;
  }

  .clickable-row {
    cursor: pointer;
  }

  .clickable-row:hover td {
    background: color-mix(in srgb, var(--surface-2, #fff) 65%, transparent);
  }

  .wrap {
    flex-wrap: wrap;
  }
</style>
