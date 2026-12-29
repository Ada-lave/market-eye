<script lang="ts">
  import { formatDate } from "../lib/format";
  import { formatHotkeyLabel } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type {
    OverlayPosition,
    RelicSearchItemResponse,
  } from "../lib/types";
  import Icon from "./Icon.svelte";
  import MyRelicsPanel from "./MyRelicsPanel.svelte";
  import OverlayStrip from "./OverlayStrip.svelte";
  import Pagination from "./Pagination.svelte";

  let subTab = $state<"rewards" | "my-relics">("rewards");
  let slots = $state<string[]>(["", "", "", ""]);
  let activeSlot = $state<number | null>(null);
  let suggestions = $state<RelicSearchItemResponse[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let historyPage = $state(1);
  let historyPageSize = $state(10);

  let pagedHistory = $derived.by(() => {
    const totalPages = Math.max(1, Math.ceil(store.relicHistory.length / historyPageSize));
    const safePage = Math.max(1, Math.min(historyPage, totalPages));
    const start = (safePage - 1) * historyPageSize;
    return store.relicHistory.slice(start, start + historyPageSize);
  });

  function onSlotInput(index: number, value: string): void {
    slots[index] = value;
    activeSlot = index;
    if (searchTimer) clearTimeout(searchTimer);
    if (!value.trim()) {
      suggestions = [];
      return;
    }
    searchTimer = setTimeout(async () => {
      try {
        suggestions = await store.client.searchRelics(value, 6);
      } catch {
        suggestions = [];
      }
    }, 180);
  }

  function pickSuggestion(item: RelicSearchItemResponse): void {
    if (activeSlot === null) return;
    slots[activeSlot] = item.russian_name || item.name;
    suggestions = [];
    activeSlot = null;
  }

  async function evaluateManual(showOnOverlay: boolean): Promise<void> {
    const filled = slots.map((s) => s.trim()).filter(Boolean);
    if (filled.length === 0) {
      store.pushToast("Введите хотя бы одну награду для оценки.", "error");
      return;
    }
    await store.evaluateRelicNames(filled, "manual", showOnOverlay);
  }

  function fillSample(): void {
    slots = [
      "Mesa Prime Systems Blueprint",
      "Wisp Prime Chassis Blueprint",
      "Lex Prime Barrel",
      "Forma Blueprint",
    ];
    suggestions = [];
    activeSlot = null;
  }

  function onPositionChange(event: Event): void {
    const value = (event.target as HTMLSelectElement).value as OverlayPosition;
    store.updateOverlaySettings({ position: value });
  }

  function onAutoHideChange(event: Event): void {
    const value = Number((event.target as HTMLSelectElement).value);
    store.updateOverlaySettings({ autoHideSeconds: value });
  }
</script>

<div class="page">
  <div class="row wrap" style="margin-bottom: 14px; gap: 8px;">
    <h2 class="page-title">Реликвии</h2>
    <div class="segmented">
      <button
        class="seg-btn"
        class:active={subTab === "rewards"}
        type="button"
        onclick={() => (subTab = "rewards")}
      >
        Награды · {formatHotkeyLabel(store.hotkeySettings.scanRelics)}
      </button>
      <button
        class="seg-btn"
        class:active={subTab === "my-relics"}
        type="button"
        onclick={() => {
          subTab = "my-relics";
          void store.refreshUserRelics();
        }}
      >
        Мои реликвии · {formatHotkeyLabel(store.hotkeySettings.scanUserRelics)}
        {#if store.userRelics.length > 0}
          <span class="pill" style="margin-left: 4px;">{store.userRelics.length}</span>
        {/if}
      </button>
    </div>
    <div class="spacer"></div>
    {#if subTab === "rewards"}
      <button
        class="primary sm"
        disabled={store.relicScanning}
        onclick={() => void store.triggerRelicScan()}
      >
        <Icon name="scan" size={13} />
        <span>
          {store.relicScanning
            ? "Сканирование…"
            : `Сканировать экран (${formatHotkeyLabel(store.hotkeySettings.scanRelics)})`}
        </span>
      </button>
      <button class="sm" onclick={() => void store.previewOverlay()}>
        <Icon name="overlay" size={13} />
        <span>Предпросмотр оверлея</span>
      </button>
      {#if store.overlayVisible}
        <button class="sm ghost" onclick={() => void store.hideOverlay()}>Скрыть</button>
      {/if}
    {/if}
  </div>

  {#if subTab === "my-relics"}
    <MyRelicsPanel />
  {:else}
  <div class="relics-grid">
    <div class="main-col">
      <div class="panel">
        <div class="row" style="margin-bottom: 10px;">
          <h3 class="section-title" style="margin: 0;">Проверка до 4 наград</h3>
          <div class="spacer"></div>
          <button class="sm ghost" onclick={fillSample}>Заполнить пример</button>
        </div>

        <div class="slots-inputs">
          {#each slots as _, idx}
            <div class="slot-input-wrap">
              <span class="slot-num mono">{idx + 1}</span>
              <input
                type="text"
                placeholder="Название предмета (RU / EN) или Форма…"
                value={slots[idx]}
                oninput={(e) => onSlotInput(idx, (e.target as HTMLInputElement).value)}
                onfocus={() => (activeSlot = idx)}
              />
            </div>
          {/each}
        </div>

        {#if suggestions.length > 0 && activeSlot !== null}
          <div class="suggestions">
            {#each suggestions as item (item.slug)}
              <button class="suggestion-row" onclick={() => pickSuggestion(item)}>
                <span>{item.russian_name || item.name}</span>
                <span class="spacer"></span>
                {#if item.vaulted}
                  <span class="pill mid">Vault</span>
                {/if}
                <span class="muted num">{item.ducats} дук.</span>
              </button>
            {/each}
          </div>
        {/if}

        <div class="row wrap" style="margin-top: 12px;">
          <button
            class="primary sm"
            disabled={store.relicEvaluating}
            onclick={() => void evaluateManual(false)}
          >
            {store.relicEvaluating ? "Оценка…" : "Оценить"}
          </button>
          <button
            class="sm"
            disabled={store.relicEvaluating}
            onclick={() => void evaluateManual(true)}
          >
            Оценить и показать в оверлее
          </button>
          <button class="sm ghost" onclick={() => (slots = ["", "", "", ""])}>Очистить</button>
        </div>
      </div>

      {#if store.lastRelicBatch}
        <div class="panel">
          <div class="row" style="margin-bottom: 10px;">
            <h3 class="section-title" style="margin: 0;">Последний результат</h3>
            <div class="spacer"></div>
            <span class="muted num" style="font-size: 11px;">
              {formatDate(store.lastRelicBatch.evaluated_at)}
            </span>
          </div>
          <OverlayStrip
            compact={true}
            payload={{
              rewards: store.lastRelicBatch.rewards,
              evaluated_at: store.lastRelicBatch.evaluated_at,
              position: store.overlaySettings.position,
              autoHideSeconds: store.overlaySettings.autoHideSeconds,
              source: "manual",
            }}
          />
        </div>
      {/if}

      <div class="panel">
        <div class="row" style="margin-bottom: 10px;">
          <h3 class="section-title" style="margin: 0;">Журнал открытий</h3>
          <div class="spacer"></div>
          {#if store.relicHistory.length > 0}
            <button class="sm ghost" onclick={() => store.clearRelicHistory()}>Очистить</button>
          {/if}
        </div>

        {#if store.relicHistory.length === 0}
          <div class="muted" style="font-size: 12px;">
            История сканирований пока пуста. Нажмите <span class="kbd">F9</span> на экране наград
            или оцените предметы вручную выше.
          </div>
        {:else}
          <div class="history-list">
            {#each pagedHistory as entry (entry.id)}
              {@const best =
                entry.rewards.find((r) => r.best_platinum) ?? entry.rewards[0]}
              <div class="history-row">
                <div style="min-width: 0;">
                  <div class="row" style="gap: 6px;">
                    <span class="pill">{entry.source === "ocr" ? "OCR" : "Ручной"}</span>
                    <strong style="font-size: 12px;">
                      {best ? best.russian_name || best.name : "—"}
                    </strong>
                    {#if best?.platinum !== null && best?.platinum !== undefined}
                      <span class="positive num" style="font-weight: 600;">
                        {best.platinum} пл.
                      </span>
                    {/if}
                  </div>
                  <div class="muted" style="font-size: 11px; margin-top: 3px;">
                    {entry.rewards
                      .map((r) => `${r.russian_name || r.name} (${r.platinum ?? "—"} пл.)`)
                      .join(" · ")}
                  </div>
                </div>
                <span class="muted num" style="font-size: 11px; flex-shrink: 0;">
                  {formatDate(entry.evaluated_at)}
                </span>
              </div>
            {/each}
          </div>
          <Pagination
            total={store.relicHistory.length}
            bind:page={historyPage}
            bind:pageSize={historyPageSize}
            pageSizeOptions={[10, 20, 50]}
            compact={true}
          />
        {/if}
      </div>
    </div>

    <div class="side-col">
      <div class="panel">
        <h3 class="section-title">Параметры оверлея</h3>
        <div class="settings-list">
          <label class="check-row">
            <input
              type="checkbox"
              checked={store.overlaySettings.enabled}
              onchange={() => store.toggleOverlayArmed()}
            />
            <span>Оверлей включён (реагирует на F9)</span>
          </label>

          <label class="field">
            <span class="muted">Позиция полосы на экране</span>
            <select value={store.overlaySettings.position} onchange={onPositionChange}>
              <option value="top">Сверху над слотами наград</option>
              <option value="bottom">Снизу под слотами наград</option>
            </select>
          </label>

          <label class="field">
            <span class="muted">Автоскрытие</span>
            <select
              value={String(store.overlaySettings.autoHideSeconds)}
              onchange={onAutoHideChange}
            >
              <option value="10">10 секунд</option>
              <option value="15">15 секунд (рекомендуется)</option>
              <option value="20">20 секунд</option>
              <option value="0">Не скрывать автоматически</option>
            </select>
          </label>
        </div>
      </div>

      <div class="panel">
        <div class="row" style="margin-bottom: 8px;">
          <h3 class="section-title" style="margin: 0;">OCR и горячие клавиши</h3>
          <div class="spacer"></div>
          <button
            class="sm"
            type="button"
            onclick={() => {
              store.activeTab = "settings";
            }}
          >
            Настроить OCR
          </button>
        </div>
        {#if store.ocrCapabilities}
          <div class="row" style="margin-bottom: 8px;">
            <span class={`pill ${store.ocrCapabilities.available ? "high" : "mid"}`}>
              {store.overlaySettings.ocrEngine === "ppocr"
                ? "PP-OCRv5 (ONNX)"
                : store.ocrCapabilities.engine}
            </span>
            <span class="muted mono" style="font-size: 11px;">{store.ocrCapabilities.os}</span>
          </div>
        {/if}

        <div class="hotkeys">
          <div class="meta-line">
            <span class="muted">Скан наград реликвий / оверлей</span>
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanRelics)}</span>
          </div>
          <div class="meta-line">
            <span class="muted">Скан киоска дукатов (инвентарь)</span>
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanInventory)}</span>
          </div>
          <div class="meta-line">
            <span class="muted">Скан консоли реликвий</span>
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanUserRelics)}</span>
          </div>
          <div class="meta-line">
            <span class="muted">Скрыть оверлей</span>
            <span class="kbd">Esc</span>
          </div>
          <div class="meta-line">
            <span class="muted">Показать / скрыть окно</span>
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.toggleWindow)}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
  {/if}
</div>

<style>
  .subtabs {
    display: inline-flex;
    gap: 6px;
    align-items: center;
  }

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

  .relics-grid {
    display: grid;
    grid-template-columns: minmax(420px, 1.45fr) minmax(270px, 1fr);
    gap: 14px;
    align-items: start;
  }

  .main-col,
  .side-col {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .slots-inputs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }

  .slot-input-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0 8px;
  }

  .slot-input-wrap:focus-within {
    border-color: var(--border-strong);
  }

  .slot-num {
    font-size: 11px;
    color: var(--text-subtle);
  }

  .slot-input-wrap input {
    border: none;
    background: transparent;
    padding: 6px 0;
    width: 100%;
  }

  .suggestions {
    margin-top: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .suggestion-row {
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    justify-content: flex-start;
    padding: 7px 10px;
    font-size: 12px;
  }

  .suggestion-row:last-child {
    border-bottom: none;
  }

  .history-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .history-row {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    padding: 8px 10px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .settings-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
  }

  .hotkeys {
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12px;
  }

  .meta-line {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  @media (max-width: 880px) {
    .relics-grid,
    .slots-inputs {
      grid-template-columns: 1fr;
    }
  }
</style>
