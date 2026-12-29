<script lang="ts">
  import {
    DEFAULT_OCR_CALIBRATION,
    formatHotkeyLabel,
    keyboardEventToShortcut,
    previewZone,
  } from "../lib/desktop";
  import { store } from "../lib/store.svelte";
  import type {
    HotkeySettings,
    OcrEngineId,
    OcrLanguage,
    OcrZoneKey,
    ToastCorner,
  } from "../lib/types";
  import Icon, { type IconName } from "./Icon.svelte";

  type SettingsSection = "wfm" | "overlay" | "hotkeys" | "account";

  let sections = $derived<{ id: SettingsSection; label: string; icon: IconName }[]>([
    { id: "wfm", label: "Warframe Market", icon: "portfolio" },
    { id: "overlay", label: "Оверлей и OCR", icon: "overlay" },
    { id: "hotkeys", label: "Горячие клавиши", icon: "spark" },
    { id: "account", label: "Каталог и клиент", icon: "settings" },
  ]);

  const CALIB_ZONES: { key: OcrZoneKey; label: string }[] = [
    { key: "F9", label: "F9 · Награды" },
    { key: "F10", label: "F10 · Инвентарь" },
    { key: "F11", label: "F11 · Реликвии" },
  ];

  const axes = [
    { key: "scale", label: "Масштаб, %", min: 75, max: 125 },
    { key: "x", label: "Сдвиг X, пикс.", min: -800, max: 800 },
    { key: "y", label: "Сдвиг Y, пикс.", min: -800, max: 800 },
  ] as const;

  let calibZone = $state<OcrZoneKey>("F9");

  type HotkeyField = keyof HotkeySettings;
  const HOTKEY_ROWS: { key: HotkeyField; label: string; hint: string }[] = [
    { key: "scanRelics", label: "Награды реликвий (оверлей)", hint: "Экран выбора награды" },
    { key: "scanInventory", label: "Киоск дукатов (инвентарь)", hint: "Сетка прайм-частей" },
    { key: "scanUserRelics", label: "Мои реликвии (консоль)", hint: "Сетка консоли реликвий" },
    { key: "toggleWindow", label: "Показать / скрыть окно", hint: "Глобальное переключение" },
  ];

  let section = $state<SettingsSection>("wfm");
  let recordingHotkey = $state<HotkeyField | null>(null);
  let confirmDisconnectWfm = $state(false);

  function onHotkeyKeydown(event: KeyboardEvent): void {
    if (!recordingHotkey) return;
    event.preventDefault();
    event.stopPropagation();
    const field = recordingHotkey;
    if (event.key === "Escape") {
      recordingHotkey = null;
      return;
    }
    if (event.key === "Backspace" || event.key === "Delete") {
      recordingHotkey = null;
      void store.updateHotkeySettings({ [field]: "" });
      return;
    }
    const combo = keyboardEventToShortcut(event);
    if (!combo) return;
    recordingHotkey = null;
    void store.updateHotkeySettings({ [field]: combo });
  }

  let updateStatus = $state("");
  let wfmJwtInput = $state("");

  async function runUpdateCheck(): Promise<void> {
    updateStatus = "Проверка…";
    const found = await store.checkForAppUpdate(false);
    if (found) {
      updateStatus = `Доступна версия v${found.version}. Нажмите «Установить v${found.version}».`;
    } else if (store.lastError && Date.now() - store.lastError.at < 3000) {
      updateStatus = `Ошибка проверки: ${store.lastError.message}`;
    } else {
      updateStatus = "У вас установлена последняя версия.";
    }
  }

  async function connectWfm(event: Event): Promise<void> {
    event.preventDefault();
    const ok = await store.connectWfmToken(wfmJwtInput);
    if (ok) {
      wfmJwtInput = "";
      confirmDisconnectWfm = false;
    }
  }
</script>

<svelte:window onkeydown={onHotkeyKeydown} />

<div class="page">
  <div class="row wrap" style="margin-bottom: 14px;">
    <div>
      <h2 class="page-title">Настройки</h2>
      <p class="page-sub">
        Warframe Market, оверлей, OCR, уведомления, горячие клавиши и локальный каталог.
      </p>
    </div>
  </div>

  <div class="settings-shell">
    <aside class="settings-nav" aria-label="Категории настроек">
      {#each sections as item}
        <button
          type="button"
          class="settings-nav-btn"
          class:active={section === item.id}
          onclick={() => {
            section = item.id;
            confirmDisconnectWfm = false;
          }}
        >
          <Icon name={item.icon} size={14} />
          <span>{item.label}</span>
          {#if item.id === "wfm" && store.wfmConnected}
            <span class="pill high" style="margin-left: auto; font-size: 10px;">OK</span>
          {/if}
        </button>
      {/each}
    </aside>

    <div class="settings-content">
      {#if section === "wfm"}
        <div class="panel">
          <div class="row" style="margin-bottom: 8px;">
            <h3 class="section-title" style="margin: 0;">Warframe Market (JWT)</h3>
            <div class="spacer"></div>
            {#if store.wfmProfile}
              <span class="pill high">{store.wfmProfile.ingameName}</span>
            {:else}
              <span class="pill">Не подключён</span>
            {/if}
          </div>

          <p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
            Синхронизирует активные ордера во вкладке «Портфель» и позволяет выставлять предметы из «Инвентаря» и «Сетов» напрямую на Warframe Market. Токен хранится только локально в хранилище ОС.
          </p>

          {#if store.wfmError}
            <div class="wfm-error" style="margin-bottom: 10px;">{store.wfmError}</div>
          {/if}

          {#if store.wfmProfile}
            <div class="row wrap" style="gap: 8px; margin-bottom: 12px;">
              <span class="muted" style="font-size: 12px;">
                Аккаунт: <strong style="color: var(--text);">{store.wfmProfile.ingameName}</strong>
                · ордеров: {store.wfmOrders.length}
              </span>
              <div class="spacer"></div>
              <button
                class="sm"
                disabled={store.wfmLoading}
                onclick={() => void store.refreshWfmOrders(false)}
              >
                {store.wfmLoading ? "Обновление…" : "Обновить ордера"}
              </button>
              {#if confirmDisconnectWfm}
                <button
                  class="danger sm"
                  onclick={() => {
                    confirmDisconnectWfm = false;
                    void store.disconnectWfm();
                  }}
                >
                  Подтвердить отключение
                </button>
                <button class="ghost sm" onclick={() => (confirmDisconnectWfm = false)}>
                  Отмена
                </button>
              {:else}
                <button class="danger sm" onclick={() => (confirmDisconnectWfm = true)}>
                  Отключить
                </button>
              {/if}
            </div>

            <div class="sub-block">
              <div class="row wrap" style="gap: 8px;">
                <label class="row" style="gap: 8px; font-size: 12px; cursor: pointer;">
                  <input
                    type="checkbox"
                    checked={store.wfmPresenceSettings.enabled}
                    onchange={(e) =>
                      void store.updateWfmPresenceSettings({
                        enabled: (e.currentTarget as HTMLInputElement).checked,
                      })}
                  />
                  <span>Продлевать онлайн на WFM, пока приложение открыто</span>
                </label>
                <div class="spacer"></div>
                {#if store.wfmPresenceSettings.enabled}
                  {#if store.wfmPresence.connected}
                    <span class="pill high">
                      {store.wfmPresence.status === "online" ? "WFM: онлайн" : "WFM: в игре"}
                    </span>
                  {:else if store.wfmPresence.active}
                    <span class="pill">Подключение…</span>
                  {/if}
                {/if}
              </div>
              {#if store.wfmPresenceSettings.enabled}
                <div class="row wrap" style="gap: 8px; margin-top: 8px;">
                  <label class="row" style="gap: 8px; font-size: 12px;">
                    <span class="muted">Статус на WFM:</span>
                    <select
                      value={store.wfmPresenceSettings.status}
                      onchange={(e) =>
                        void store.updateWfmPresenceSettings({
                          status: (e.currentTarget as HTMLSelectElement).value as "ingame" | "online",
                        })}
                    >
                      <option value="ingame">В игре (ingame)</option>
                      <option value="online">Онлайн на сайте (online)</option>
                    </select>
                  </label>
                </div>
                <p class="muted" style="margin: 6px 0 0 0; font-size: 11px;">
                  Включайте статус «В игре» только когда Warframe запущен и вы готовы отвечать на сообщения.
                </p>
                {#if store.wfmPresence.error}
                  <div class="wfm-error" style="margin-top: 8px;">{store.wfmPresence.error}</div>
                {/if}
              {/if}
            </div>
          {/if}

          <form class="row" style="gap: 8px; margin-top: 12px;" onsubmit={connectWfm}>
            <input
              type="password"
              autocomplete="off"
              placeholder={store.wfmProfile
                ? "Вставьте новый JWT для замены…"
                : "Вставьте значение cookie JWT из warframe.market…"}
              bind:value={wfmJwtInput}
              style="flex: 1;"
            />
            <button
              type="submit"
              class="primary sm"
              disabled={store.wfmConnecting || !wfmJwtInput.trim()}
            >
              {store.wfmConnecting ? "Проверка…" : store.wfmProfile ? "Обновить" : "Подключить"}
            </button>
          </form>

          <details class="wfm-help">
            <summary class="muted">Как получить JWT-токен из браузера?</summary>
            <ol class="muted">
              <li>Откройте <strong>warframe.market</strong> и войдите в свой аккаунт.</li>
              <li>Нажмите <span class="kbd">F12</span> → вкладка <strong>Application</strong> (Chrome/Edge) или <strong>Storage</strong> (Firefox) → <strong>Cookies</strong> → <code>https://warframe.market</code>.</li>
              <li>Скопируйте значение cookie с именем <strong>JWT</strong> и вставьте выше.</li>
            </ol>
          </details>
        </div>
      {:else if section === "overlay"}
        <div class="panel">
          <div class="row" style="margin-bottom: 10px;">
            <h3 class="section-title" style="margin: 0;">Игровые уведомления (оверлей)</h3>
            <div class="spacer"></div>
            <button class="sm" onclick={() => void store.testNotificationOverlay()}>Тест</button>
          </div>

          <div class="overlay-alert-opts">
            <label class="check-row">
              <input
                type="checkbox"
                checked={store.toastAlertSettings.overlayEnabled}
                onchange={(e) =>
                  store.updateToastAlertSettings({
                    overlayEnabled: (e.target as HTMLInputElement).checked,
                  })}
              />
              <span>Всплывающий оверлей поверх игры (click-through)</span>
            </label>

            <label class="check-row">
              <input
                type="checkbox"
                checked={store.toastAlertSettings.soundEnabled}
                onchange={(e) =>
                  store.updateToastAlertSettings({
                    soundEnabled: (e.target as HTMLInputElement).checked,
                  })}
              />
              <span>Тихий звуковой сигнал при срабатывании «Желаемого»</span>
            </label>

            <label class="check-row">
              <input
                type="checkbox"
                checked={store.toastAlertSettings.osNotificationEnabled}
                onchange={(e) =>
                  store.updateToastAlertSettings({
                    osNotificationEnabled: (e.target as HTMLInputElement).checked,
                  })}
              />
              <span>Дублировать системными уведомлениями ОС</span>
            </label>

            <div class="form-grid" style="margin-top: 4px;">
              <label class="field">
                <span class="muted">Угол экрана</span>
                <select
                  value={store.toastAlertSettings.corner}
                  onchange={(e) =>
                    store.updateToastAlertSettings({
                      corner: (e.target as HTMLSelectElement).value as ToastCorner,
                    })}
                >
                  <option value="top-right">Сверху справа</option>
                  <option value="bottom-right">Снизу справа</option>
                </select>
              </label>

              <label class="field">
                <span class="muted">Длительность</span>
                <select
                  value={String(store.toastAlertSettings.durationSeconds)}
                  onchange={(e) =>
                    store.updateToastAlertSettings({
                      durationSeconds: Number((e.target as HTMLSelectElement).value),
                    })}
                >
                  <option value="5">5 секунд</option>
                  <option value="7">7 секунд</option>
                  <option value="10">10 секунд</option>
                </select>
              </label>
            </div>
          </div>
        </div>

        <div class="panel">
          <div class="row" style="margin-bottom: 8px;">
            <h3 class="section-title" style="margin: 0;">Распознавание экрана (OCR)</h3>
            <div class="spacer"></div>
            {#if store.ocrCapabilities}
              <span class={`pill ${store.ocrCapabilities.available ? "high" : "mid"}`}>
                {store.overlaySettings.ocrEngine === "ppocr"
                  ? "PP-OCRv5 (ONNX)"
                  : store.ocrCapabilities.engine}
              </span>
            {/if}
          </div>

          {#if store.ocrCapabilities}
            <p class="muted" style="margin: 0 0 10px 0; font-size: 12px;">
              {store.ocrCapabilities.note}
            </p>

            <div class="overlay-alert-opts">
              <div class="form-grid">
                <label class="field">
                  <span class="muted">Движок OCR</span>
                  <select
                    value={store.overlaySettings.ocrEngine}
                    onchange={(e) => {
                      const value = (e.currentTarget as HTMLSelectElement).value as OcrEngineId;
                      if (value === "ppocr" && !store.ocrCapabilities?.ppocr_installed) {
                        void store.downloadPpOcr();
                        return;
                      }
                      store.updateOverlaySettings({ ocrEngine: value });
                    }}
                    disabled={store.ocrModelDownloading}
                  >
                    <option value="windows">Windows OCR (встроенный)</option>
                    <option value="ppocr">
                      PP-OCRv5 ONNX (RU + EN){store.ocrCapabilities.ppocr_installed
                        ? ""
                        : " — скачать ~10 МБ"}
                    </option>
                  </select>
                </label>

                <label class="field">
                  <span class="muted">Язык Windows OCR</span>
                  <select
                    value={store.overlaySettings.ocrLanguage}
                    onchange={(e) =>
                      store.updateOverlaySettings({
                        ocrLanguage: (e.currentTarget as HTMLSelectElement).value as OcrLanguage,
                      })}
                    disabled={store.overlaySettings.ocrEngine === "ppocr"}
                  >
                    <option value="auto">Авто (RU + EN)</option>
                    <option value="ru">Русский</option>
                    <option value="en">English</option>
                  </select>
                </label>
              </div>

              <div class="row wrap" style="gap: 8px;">
                {#if store.ocrCapabilities.ppocr_installed}
                  <span class="pill high">
                    PP-OCRv5: {(store.ocrCapabilities.ppocr_size_bytes / (1024 * 1024)).toFixed(1)} МБ
                  </span>
                  <button
                    class="sm"
                    type="button"
                    onclick={() => void store.deletePpOcr()}
                    disabled={store.ocrModelDownloading}
                  >
                    Удалить модели
                  </button>
                {:else}
                  <button
                    class="sm"
                    type="button"
                    onclick={() => void store.downloadPpOcr()}
                    disabled={store.ocrModelDownloading}
                  >
                    {store.ocrModelDownloading
                      ? "Скачивание PP-OCRv5…"
                      : "Скачать PP-OCRv5 (~10 МБ)"}
                  </button>
                {/if}
              </div>

              {#if store.ocrModelDownloading && store.ocrModelProgress}
                <div class="muted mono" style="font-size: 11px;">
                  Файл {store.ocrModelProgress.file_index}/{store.ocrModelProgress.file_count}:
                  {store.ocrModelProgress.file} — {store.ocrModelProgress.percent}%
                </div>
              {/if}

              <div class="sub-block">
                <div class="row wrap" style="margin-bottom: 8px; gap: 8px;">
                  <span class="section-title" style="margin: 0;">Калибровка зон OCR</span>
                  <div class="spacer"></div>
                  <button
                    type="button"
                    class="sm ghost"
                    onclick={() =>
                      store.updateOverlaySettings({
                        calibration: {
                          ...store.overlaySettings.calibration,
                          [calibZone]: { ...DEFAULT_OCR_CALIBRATION },
                        },
                      })}
                  >
                    Сбросить {calibZone}
                  </button>
                </div>
                <div class="row wrap" style="margin-bottom: 10px; gap: 6px;">
                  {#each CALIB_ZONES as z}
                    <button
                      type="button"
                      class={`sm ${calibZone === z.key ? "primary" : ""}`}
                      onclick={() => (calibZone = z.key)}
                    >
                      {z.label}
                    </button>
                  {/each}
                </div>
                <div class="calib-grid">
                  {#each axes as axis}
                    <label class="field">
                      <span class="muted">{axis.label}</span>
                      <input
                        type="number"
                        min={axis.min}
                        max={axis.max}
                        value={store.overlaySettings.calibration[calibZone][axis.key]}
                        onchange={(e) => {
                          const currentZone = store.overlaySettings.calibration[calibZone];
                          const value = Math.round(e.currentTarget.valueAsNumber);
                          const safe = Number.isFinite(value)
                            ? Math.max(axis.min, Math.min(axis.max, value))
                            : currentZone[axis.key];
                          e.currentTarget.value = String(safe);
                          store.updateOverlaySettings({
                            calibration: {
                              ...store.overlaySettings.calibration,
                              [calibZone]: { ...currentZone, [axis.key]: safe },
                            },
                          });
                        }}
                      />
                    </label>
                  {/each}
                </div>
                <div class="row wrap" style="margin-top: 10px; gap: 6px;">
                  <button
                    type="button"
                    class="sm"
                    onclick={() =>
                      previewZone(calibZone).catch((err) => store.pushToast(String(err), "error"))}
                  >
                    Предпросмотр {calibZone} (5 с)
                  </button>
                </div>
              </div>

              <label class="check-row" style="margin-top: 4px;">
                <input
                  type="checkbox"
                  checked={store.overlaySettings.ocrDebugDump}
                  onchange={(e) =>
                    store.updateOverlaySettings({
                      ocrDebugDump: (e.currentTarget as HTMLInputElement).checked,
                    })}
                />
                <span>Сохранять отладочный дамп последнего скана (BMP + текст)</span>
              </label>
              {#if store.lastOcrDebugPath}
                <div class="muted mono" style="font-size: 11px; word-break: break-all;">
                  Дамп: {store.lastOcrDebugPath}
                </div>
              {/if}
            </div>
          {:else}
            <div class="muted" style="font-size: 12px;">Определение возможностей…</div>
          {/if}
        </div>
      {:else if section === "hotkeys"}
        <div class="panel">
          <div class="row" style="margin-bottom: 8px;">
            <h3 class="section-title" style="margin: 0;">Глобальные горячие клавиши</h3>
            <div class="spacer"></div>
            <button
              class="sm"
              type="button"
              onclick={() => {
                recordingHotkey = null;
                void store.resetHotkeySettings();
              }}
            >
              Сбросить
            </button>
          </div>
          <p class="muted" style="margin: 0 0 12px 0; font-size: 12px;">
            Нажмите на кнопку клавиши, затем нужную комбинацию (F1–F12 или Ctrl/Alt/Shift + клавиша).
            Esc — отмена, Backspace — отключить.
          </p>

          <div class="hotkey-list">
            {#each HOTKEY_ROWS as row (row.key)}
              <div class="hotkey-row">
                <div>
                  <div style="font-size: 12px; font-weight: 500;">{row.label}</div>
                  <div class="muted" style="font-size: 11px;">{row.hint}</div>
                </div>
                <button
                  class={`sm mono ${recordingHotkey === row.key ? "primary" : ""}`}
                  type="button"
                  onclick={() =>
                    (recordingHotkey = recordingHotkey === row.key ? null : row.key)}
                >
                  {recordingHotkey === row.key
                    ? "Нажмите клавишу…"
                    : formatHotkeyLabel(store.hotkeySettings[row.key])}
                </button>
              </div>
            {/each}
          </div>

          {#if store.hotkeyWarnings.length > 0}
            <div class="negative" style="font-size: 11px; margin-top: 8px;">
              {store.hotkeyWarnings.join(" · ")}
            </div>
          {/if}
        </div>

        <div class="panel">
          <h3 class="section-title">Внутриоконные клавиши</h3>
          <div class="meta-lines">
            <div class="meta-line">
              <span class="muted">Переключение вкладок</span>
              <span class="kbd">Ctrl+1 … Ctrl+6</span>
            </div>
            <div class="meta-line">
              <span class="muted">Фокус в поиск текущей вкладки</span>
              <span><span class="kbd">/</span> или <span class="kbd">Ctrl+F</span></span>
            </div>
            <div class="meta-line">
              <span class="muted">Закрыть инспектор или модалку</span>
              <span class="kbd">Esc</span>
            </div>
          </div>
        </div>
      {:else}
        <div class="panel">
          <h3 class="section-title">Каталог и клиент</h3>
          <div class="meta-lines">
            <div class="meta-line">
              <span class="muted">Режим работы</span>
              <span>Standalone (локальная база SQLite)</span>
            </div>
            <div class="meta-line">
              <span class="muted">Предметов в каталоге WFM</span>
              <span class="num">{store.catalogCount}</span>
            </div>
            <div class="meta-line">
              <span class="muted">Таблиц дропов реликвий</span>
              <span class="num">{store.userRelicsDropTablesCount}</span>
            </div>
          </div>

          <div class="row wrap" style="margin-top: 14px; gap: 8px;">
            <button
              class="sm"
              disabled={store.catalogSyncing}
              onclick={() => void store.syncCatalog(true)}
            >
              {store.catalogSyncing ? "Синхронизация…" : "Обновить каталог WFM"}
            </button>
            {#if store.availableUpdate}
              <button
                class="primary sm"
                disabled={store.installingUpdate}
                onclick={() => store.requestAppUpdate()}
              >
                {store.installingUpdate
                  ? "Установка…"
                  : `Установить v${store.availableUpdate.version}`}
              </button>
            {:else}
              <button
                class="sm"
                disabled={store.checkingUpdate}
                onclick={runUpdateCheck}
              >
                {store.checkingUpdate ? "Проверка…" : "Проверить обновления"}
              </button>
            {/if}
          </div>

          {#if updateStatus}
            <div class="muted" style="font-size: 12px; margin-top: 8px;">{updateStatus}</div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .settings-shell {
    display: grid;
    grid-template-columns: 220px minmax(0, 760px);
    gap: 16px;
    align-items: start;
  }

  .settings-nav {
    display: flex;
    flex-direction: column;
    gap: 4px;
    position: sticky;
    top: 0;
  }

  .settings-nav-btn {
    width: 100%;
    justify-content: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-color: transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 13px;
  }

  .settings-nav-btn:hover {
    background: var(--bg-elevated);
    color: var(--text);
  }

  .settings-nav-btn.active {
    background: var(--bg-surface);
    border-color: var(--border);
    color: var(--text);
  }

  .dirty-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--gold);
    margin-left: auto;
  }

  .settings-content {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }

  .sub-block {
    padding-top: 10px;
    margin-top: 10px;
    border-top: 1px solid var(--border);
  }

  .overlay-alert-opts {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 12px;
  }

  .calib-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
  }

  .toggles {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 13px;
  }

  .meta-lines {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }

  .meta-line {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .wfm-error {
    font-size: 12px;
    color: var(--negative);
    background: rgba(248, 113, 113, 0.08);
    border: 1px solid rgba(248, 113, 113, 0.35);
    border-radius: var(--radius);
    padding: 7px 10px;
  }

  .wfm-help {
    margin-top: 10px;
    font-size: 12px;
  }

  .wfm-help summary {
    cursor: pointer;
    user-select: none;
  }

  .wfm-help ol {
    margin: 6px 0 0 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    line-height: 1.45;
  }

  .hotkey-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .hotkey-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }

  @media (max-width: 780px) {
    .settings-shell {
      grid-template-columns: 1fr;
    }
    .settings-nav {
      flex-direction: row;
      flex-wrap: wrap;
      position: static;
    }
    .settings-nav-btn {
      width: auto;
    }
    .calib-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
