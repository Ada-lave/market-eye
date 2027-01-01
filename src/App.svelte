<script lang="ts">
  import DailyView from "./components/DailyView.svelte";
  import WatchView from "./components/WatchView.svelte";
  import { onMount } from "svelte";
  import pkg from "../package.json";
  import Icon from "./components/Icon.svelte";
  import InventoryView from "./components/InventoryView.svelte";
  import OverlayStrip from "./components/OverlayStrip.svelte";
  import PortfolioView from "./components/PortfolioView.svelte";
  import RelicsView from "./components/RelicsView.svelte";
  import SettingsView from "./components/SettingsView.svelte";
  import StatusToastCard from "./components/StatusToastCard.svelte";
  import WfmQueueStatus from "./components/WfmQueueStatus.svelte";
  import { formatHotkeyLabel, loadStoredJson, openExternalUrl, saveStoredJson } from "./lib/desktop";
  import { MODULE_GROUPS, PRIMARY_MODULES, type TabName } from "./lib/modules";
  import { renderReleaseNotesMarkdown } from "./lib/release-notes";
  import { store } from "./lib/store.svelte";

  const SIDEBAR_COLLAPSED_KEY = "warframe-eye.sidebar-collapsed.v1";
  let sidebarCollapsed = $state(loadStoredJson<boolean>(SIDEBAR_COLLAPSED_KEY, false));
  $effect(() => {
    saveStoredJson(SIDEBAR_COLLAPSED_KEY, sidebarCollapsed);
  });

  const releaseNotesHtml = renderReleaseNotesMarkdown(store.releaseNotes);

  let visibleModules = $derived(PRIMARY_MODULES);

  let groupedModules = $derived.by(() => {
    let shortcut = 0;
    return MODULE_GROUPS.map((group) => {
      const items = visibleModules
        .filter((mod) => mod.group === group.id)
        .map((mod) => ({ ...mod, shortcut: ++shortcut }));
      return { ...group, items };
    }).filter((group) => group.items.length > 0);
  });

  function onReleaseNotesClick(event: MouseEvent): void {
    const target = event.target as HTMLElement | null;
    const link = target?.closest("a");
    if (!link) return;
    const href = link.getAttribute("href") ?? "";
    if (/^https?:\/\//i.test(href)) {
      event.preventDefault();
      void openExternalUrl(href);
    }
  }

  onMount(() => {
    void store.bootstrap();
  });

  function switchTab(id: TabName): void {
    store.activeTab = id;
    if (id === "portfolio" || id === "daily" || id === "watch") {
      void store.setActiveQueueScope(id);
    }
  }

  function cycleWfmPresence(): void {
    const cur = store.wfmPresenceSettings;
    if (!cur.enabled) {
      void store.updateWfmPresenceSettings({ enabled: true, status: "ingame" });
    } else if (cur.status === "ingame") {
      void store.updateWfmPresenceSettings({ enabled: true, status: "online" });
    } else {
      void store.updateWfmPresenceSettings({ enabled: false });
    }
  }

  function tabBadge(id: TabName): { count: number; warn: boolean } | null {
    if (id === "portfolio" && store.wfmUndercutCount > 0) {
      return { count: store.wfmUndercutCount, warn: true };
    }
    if (id === "watch" && store.watchTriggeredCount > 0) {
      return { count: store.watchTriggeredCount, warn: false };
    }
    return null;
  }

  function onGlobalKeydown(event: KeyboardEvent): void {
    const target = event.target as HTMLElement | null;
    const tag = target?.tagName;
    const inField =
      tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || Boolean(target?.isContentEditable);

    if (event.key === "Escape") {
      if (store.whatsNewOpen) {
        store.dismissWhatsNew();
        return;
      }
      if (store.updateConfirmOpen && !store.installingUpdate) {
        store.cancelAppUpdate();
        return;
      }
      return;
    }

    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey) {
      const idx = Number(event.key) - 1;
      if (Number.isInteger(idx) && idx >= 0 && idx < visibleModules.length) {
        event.preventDefault();
        switchTab(visibleModules[idx].id);
        return;
      }
      if (event.key.toLowerCase() === "f") {
        const search = document.querySelector<HTMLInputElement>("[data-page-search]");
        if (search) {
          event.preventDefault();
          search.focus();
          search.select();
        }
        return;
      }
    }

    if (!inField && !event.ctrlKey && !event.metaKey && !event.altKey && event.key === "/") {
      const search = document.querySelector<HTMLInputElement>("[data-page-search]");
      if (search) {
        event.preventDefault();
        search.focus();
      }
    }
  }
</script>

<svelte:window onkeydown={onGlobalKeydown} />

{#if store.bootstrapping}
  <div class="center muted">Загрузка Warframe Eye…</div>
{:else}
  <div class="shell">
    <div class="workspace" class:collapsed={sidebarCollapsed}>
      <aside class="sidebar" aria-label="Навигация">
        <div class="sidebar-head">
          <div class="brand">
            <span class="brand-mark" aria-hidden="true"></span>
            <span class="brand-name">Warframe Eye</span>
          </div>
          <button
            class="icon-btn ghost collapse-btn"
            title={sidebarCollapsed ? "Развернуть меню" : "Свернуть меню"}
            aria-label={sidebarCollapsed ? "Развернуть меню" : "Свернуть меню"}
            onclick={() => (sidebarCollapsed = !sidebarCollapsed)}
          >
            <Icon name="sidebar" size={14} />
          </button>
        </div>

        <nav class="nav" aria-label="Разделы">
          {#each groupedModules as group, gIdx}
            {#if gIdx > 0}
              <div class="nav-divider" aria-hidden="true"></div>
            {/if}
            <div class="nav-group-label">{group.label}</div>
            {#each group.items as mod}
              {@const badge = tabBadge(mod.id)}
              <button
                class="nav-item"
                class:active={store.activeTab === mod.id}
                title={`${mod.label} (Ctrl+${mod.shortcut})`}
                onclick={() => switchTab(mod.id)}
              >
                <Icon name={mod.icon} size={15} />
                <span class="nav-label">{mod.label}</span>
                {#if badge}
                  <span class="nav-badge" class:warn={badge.warn}>{badge.count}</span>
                {/if}
              </button>
            {/each}
          {/each}
        </nav>

        <div class="sidebar-footer">
          {#if store.wfmConnected}
            <button
              class="nav-item utility"
              class:armed={store.wfmPresenceSettings.enabled}
              title="Переключить статус Warframe Market (В игре → Онлайн → Откл.)"
              onclick={cycleWfmPresence}
            >
              <span
                class="status-dot"
                class:on={store.wfmPresenceSettings.enabled && store.wfmPresence.connected}
                class:connecting={store.wfmPresenceSettings.enabled && !store.wfmPresence.connected}
              ></span>
              <span class="nav-label">
                {#if !store.wfmPresenceSettings.enabled}
                  WFM: выкл
                {:else if store.wfmPresenceSettings.status === "online"}
                  WFM: онлайн
                {:else}
                  WFM: в игре
                {/if}
              </span>
            </button>
          {/if}

          <button
            class="nav-item utility"
            class:armed={store.overlaySettings.enabled}
            title={store.overlaySettings.enabled
              ? `Оверлей реликвий активен (${formatHotkeyLabel(store.hotkeySettings.scanRelics)}). Нажмите, чтобы отключить.`
              : "Оверлей реликвий отключён. Нажмите, чтобы включить."}
            onclick={() => store.toggleOverlayArmed()}
          >
            <span class="status-dot" class:on={store.overlaySettings.enabled}></span>
            <Icon name="overlay" size={14} />
            <span class="nav-label">Оверлей</span>
          </button>

          <button
            class="nav-item utility"
            class:active={store.activeTab === "settings"}
            title="Настройки"
            aria-label="Настройки"
            onclick={() => switchTab("settings")}
          >
            <Icon name="settings" size={15} />
            <span class="nav-label">Настройки</span>
          </button>
        </div>
      </aside>

      <main class="content">
      {#if store.activeTab === "portfolio"}
        <PortfolioView />
      {:else if store.activeTab === "relics"}
        <RelicsView />
      {:else if store.activeTab === "market"}
        {#await import("./components/MarketView.svelte")}
          <div class="empty-state">Загрузка рынка…</div>
        {:then module}
          <module.default />
        {:catch}
          <div class="empty-state">Не удалось загрузить вкладку рынка</div>
        {/await}
      {:else if store.activeTab === "daily"}
        <DailyView />
      {:else if store.activeTab === "watch"}
        <WatchView />
      {:else if store.activeTab === "inventory"}
        <InventoryView />
      {:else if store.activeTab === "settings"}
        <SettingsView />
      {:else}
        <RelicsView />
      {/if}
      </main>
    </div>

    <footer class="statusbar">
      <div class="status-group">
        <span class="ws-dot" class:connected={store.catalogCount > 0 && !store.catalogSyncing} class:connecting={store.catalogSyncing}></span>
        <span>
          {#if store.catalogSyncing}
            Синхронизация каталога…
          {:else if store.catalogError}
            Каталог: ошибка
          {:else}
            Локально · {store.catalogCount} предм.
          {/if}
        </span>
        <WfmQueueStatus />
      </div>

      <div class="spacer"></div>

      <div class="status-group">
        {#if store.hotkeySettings.scanRelics}
          <span class="muted">
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanRelics)}</span> реликвии
          </span>
        {/if}
        {#if store.hotkeySettings.scanInventory}
          <span class="muted">
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanInventory)}</span> инвентарь
          </span>
        {/if}
        {#if store.hotkeySettings.scanUserRelics}
          <span class="muted">
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.scanUserRelics)}</span> мои рел.
          </span>
        {/if}
        {#if store.hotkeySettings.toggleWindow}
          <span class="muted">
            <span class="kbd">{formatHotkeyLabel(store.hotkeySettings.toggleWindow)}</span> окно
          </span>
        {/if}
        {#if store.lastError}
          <span class="sep">·</span>
          <button
            class="err-pill"
            title="Скопировать подробности последней ошибки"
            onclick={() => void store.copyErrorText(store.lastError!.details)}
          >
            <Icon name="copy" size={11} />
            <span>Копировать ошибку</span>
          </button>
          <button
            class="ver-btn"
            title="Скрыть индикатор ошибки"
            aria-label="Скрыть индикатор ошибки"
            onclick={() => store.clearLastError()}
          >
            ×
          </button>
        {/if}
        <span class="sep">·</span>
        {#if store.availableUpdate}
          <button
            class="update-pill"
            disabled={store.installingUpdate}
            title={`Доступна версия v${store.availableUpdate.version}. Нажмите, чтобы посмотреть детали и обновить.`}
            onclick={() => store.requestAppUpdate()}
          >
            <span class="update-dot"></span>
            <span>
              {store.installingUpdate
                ? "Обновление…"
                : `Обновить до v${store.availableUpdate.version}`}
            </span>
          </button>
          <span class="sep">·</span>
        {/if}
        {#if store.releaseNotes}
          <button
            class="ver-btn"
            title={`Что нового в v${pkg.version}`}
            onclick={() => store.openWhatsNew()}
          >
            Что нового
          </button>
          <span class="sep">·</span>
        {/if}
        <button
          class="ver-btn mono"
          disabled={store.checkingUpdate}
          title="Нажмите, чтобы проверить обновления"
          onclick={() => void store.checkForAppUpdate(false)}
        >
          {store.checkingUpdate ? "…" : `v${pkg.version}`}
        </button>
      </div>
    </footer>
  </div>
{/if}

{#if store.overlayPreviewPayload}
  <div
    class="preview-overlay-host"
    class:bottom={store.overlayPreviewPayload.position === "bottom"}
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) void store.hideOverlay();
    }}
  >
    <OverlayStrip payload={store.overlayPreviewPayload} />
  </div>
{/if}

{#if store.statusToastPreviews.length > 0}
  <div
    class="deal-preview-host"
    class:bottom={store.toastAlertSettings.corner === "bottom-right"}
  >
    {#each store.statusToastPreviews as item, idx (idx)}
      <StatusToastCard
        title={item.title}
        body={item.body}
        tone={item.tone}
        durationSeconds={item.durationSeconds}
      />
    {/each}
  </div>
{/if}

{#if store.updateConfirmOpen && store.availableUpdate}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) store.cancelAppUpdate();
    }}
  >
    <div class="modal" role="dialog" aria-modal="true" aria-label="Подтверждение обновления">
      <div class="row" style="margin-bottom: 10px;">
        <strong style="font-size: 14px;">
          Обновление до v{store.availableUpdate.version}
        </strong>
        <div class="spacer"></div>
        {#if !store.installingUpdate}
          <button
            class="icon-btn ghost"
            aria-label="Закрыть"
            onclick={() => store.cancelAppUpdate()}
          >
            <Icon name="close" size={14} />
          </button>
        {/if}
      </div>

      <p class="muted" style="margin: 0 0 10px 0; font-size: 12px; line-height: 1.5;">
        После скачивания приложение <strong style="color: var(--text);">автоматически закроется</strong>
        для установки обновления (активные оверлеи и несохранённый список инвентаря будут закрыты).
      </p>

      {#if store.availableUpdate.body}
        {@const updateHtml = renderReleaseNotesMarkdown(store.availableUpdate.body)}
        <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
        <div class="update-notes md-notes" onclick={onReleaseNotesClick}>
          {#if updateHtml}
            {@html updateHtml}
          {:else}
            {store.availableUpdate.body}
          {/if}
        </div>
      {/if}

      {#if store.installingUpdate}
        <div class="update-progress">
          <div class="row" style="font-size: 12px; margin-bottom: 6px;">
            <span class="muted">
              {store.updateStage === "installing"
                ? "Загрузка завершена — закрываем приложение для установки…"
                : "Загрузка обновления…"}
            </span>
            <div class="spacer"></div>
            {#if store.updateProgress !== null}
              <span class="mono">{store.updateProgress}%</span>
            {/if}
          </div>
          <div class="bar-track">
            <div
              class="bar-fill"
              style={`width: ${store.updateProgress ?? 30}%;`}
            ></div>
          </div>
        </div>
      {:else}
        <div class="row" style="justify-content: flex-end; margin-top: 14px;">
          <button class="ghost" onclick={() => store.cancelAppUpdate()}>Позже</button>
          <button class="primary" onclick={() => void store.installAppUpdate()}>
            Скачать и установить
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

{#if store.whatsNewOpen && store.releaseNotes}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) store.dismissWhatsNew();
    }}
  >
    <div class="modal" role="dialog" aria-modal="true" aria-label="Что нового">
      <div class="row" style="margin-bottom: 10px;">
        <strong style="font-size: 14px;">Что нового в v{pkg.version}</strong>
        <div class="spacer"></div>
        <button
          class="icon-btn ghost"
          aria-label="Закрыть"
          onclick={() => store.dismissWhatsNew()}
        >
          <Icon name="close" size={14} />
        </button>
      </div>

      <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
      <div class="update-notes md-notes" onclick={onReleaseNotesClick}>
        {#if releaseNotesHtml}
          {@html releaseNotesHtml}
        {:else}
          {store.releaseNotes}
        {/if}
      </div>

      <div class="row" style="justify-content: flex-end; margin-top: 14px;">
        <button class="primary" onclick={() => store.dismissWhatsNew()}>Понятно</button>
      </div>
    </div>
  </div>
{/if}

{#if store.toasts.length > 0}
  <div class="toasts">
    {#each store.toasts as toast (toast.id)}
      <div class={`toast ${toast.kind}`}>
        <div class="toast-text">{toast.text}</div>
        {#if toast.action}
          <div class="toast-actions">
            <button
              class="sm primary"
              onclick={() => {
                const fn = toast.action?.onClick;
                store.dismissToast(toast.id);
                fn?.();
              }}
            >
              {toast.action.label}
            </button>
            <button
              class="sm ghost"
              aria-label="Закрыть"
              onclick={() => store.dismissToast(toast.id)}
            >
              ×
            </button>
          </div>
        {:else if toast.kind === "error"}
          <div class="toast-actions">
            <button
              class="sm ghost"
              onclick={() => void store.copyErrorText(toast.details || toast.text)}
            >
              <Icon name="copy" size={11} />
              <span>Копировать</span>
            </button>
            <button
              class="sm ghost"
              aria-label="Закрыть"
              onclick={() => store.dismissToast(toast.id)}
            >
              ×
            </button>
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .center {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .shell {
    display: grid;
    grid-template-rows: 1fr 28px;
    height: 100%;
    overflow: hidden;
  }

  .workspace {
    display: grid;
    grid-template-columns: 196px minmax(0, 1fr);
    min-height: 0;
    overflow: hidden;
    transition: grid-template-columns 0.14s ease;
  }

  .workspace.collapsed {
    grid-template-columns: 52px minmax(0, 1fr);
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    background: var(--bg-elevated);
    border-right: 1px solid var(--border);
    min-height: 0;
    overflow: hidden;
  }

  .sidebar-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 44px;
    padding: 0 10px 0 12px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .workspace.collapsed .sidebar-head {
    justify-content: center;
    padding: 0 6px;
  }

  .brand {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .workspace.collapsed .brand {
    display: none;
  }

  .brand-mark {
    width: 10px;
    height: 10px;
    border-radius: 2px;
    background: var(--accent);
    transform: rotate(45deg);
    flex-shrink: 0;
  }

  .brand-name {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .collapse-btn {
    flex-shrink: 0;
  }

  .nav {
    flex: 1;
    overflow-y: auto;
    padding: 10px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .nav-group-label {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-subtle);
    padding: 6px 8px 4px;
    user-select: none;
  }

  .nav-divider {
    height: 1px;
    background: var(--border);
    margin: 6px 4px;
  }

  .workspace.collapsed .nav-group-label {
    display: none;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 32px;
    padding: 0 9px;
    border: none;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-muted);
    position: relative;
    font-size: 12.5px;
    font-weight: 500;
    text-align: left;
  }

  .nav-item:hover:not(:disabled) {
    background: var(--bg-surface);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--bg-active);
    color: var(--text);
  }

  .nav-item.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 2.5px;
    background: var(--accent);
    border-radius: 0 2px 2px 0;
  }

  .nav-item.utility.armed {
    color: var(--text);
  }

  .nav-label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .workspace.collapsed .nav-item {
    justify-content: center;
    padding: 0;
  }

  .workspace.collapsed .nav-label {
    display: none;
  }

  .workspace.collapsed .nav-badge {
    position: absolute;
    top: 2px;
    right: 2px;
    padding: 0 3px;
    font-size: 9px;
    min-width: 14px;
    height: 14px;
  }

  .sidebar-footer {
    padding: 8px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex-shrink: 0;
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-subtle);
    flex-shrink: 0;
  }

  .status-dot.on {
    background: var(--positive);
  }

  .content {
    overflow: hidden;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .statusbar {
    display: flex;
    align-items: center;
    padding: 0 14px;
    background: var(--bg-elevated);
    border-top: 1px solid var(--border);
    font-size: 11px;
    color: var(--text-muted);
  }

  .status-group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .sep {
    color: var(--text-subtle);
  }

  .ws-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--negative);
  }

  .ws-dot.connected {
    background: var(--positive);
  }

  .ws-dot.connecting {
    background: var(--gold);
  }

  .ver-btn {
    border: none;
    background: transparent;
    padding: 0 3px;
    font-size: 11px;
    color: var(--text-subtle);
  }

  .ver-btn:hover:not(:disabled) {
    background: transparent;
    color: var(--text);
  }

  .update-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 7px;
    font-size: 11px;
    border-radius: 4px;
    color: var(--positive);
    border: 1px solid rgba(52, 211, 153, 0.38);
    background: rgba(52, 211, 153, 0.1);
  }

  .update-pill:hover:not(:disabled) {
    background: rgba(52, 211, 153, 0.18);
    border-color: rgba(52, 211, 153, 0.65);
  }

  .update-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--positive);
  }

  .err-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 1px 7px;
    font-size: 11px;
    border-radius: 4px;
    color: var(--negative);
    border: 1px solid rgba(248, 113, 113, 0.38);
    background: rgba(248, 113, 113, 0.1);
  }

  .err-pill:hover:not(:disabled) {
    background: rgba(248, 113, 113, 0.18);
    border-color: rgba(248, 113, 113, 0.65);
  }

  .preview-overlay-host {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 36px 24px;
    pointer-events: auto;
    background: rgba(6, 7, 9, 0.35);
  }

  .preview-overlay-host.bottom {
    align-items: flex-end;
    padding-bottom: 48px;
  }

  .deal-preview-host {
    position: fixed;
    right: 16px;
    top: 56px;
    z-index: 90;
    display: flex;
    flex-direction: column;
    gap: 8px;
    pointer-events: none;
  }

  .deal-preview-host.bottom {
    top: auto;
    bottom: 40px;
  }

  .toasts {
    position: fixed;
    right: 14px;
    bottom: 38px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    z-index: 100;
  }

  .toast {
    padding: 8px 12px;
    border-radius: var(--radius);
    background: var(--bg-surface);
    border: 1px solid var(--border-strong);
    color: var(--text);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45);
    max-width: 390px;
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .toast.error {
    border-color: rgba(248, 113, 113, 0.55);
  }

  .toast-text {
    word-break: break-word;
  }

  .toast-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }

  .update-notes {
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 12px;
    font-size: 12px;
    line-height: 1.5;
    color: var(--text-muted);
    white-space: pre-wrap;
    max-height: 240px;
    overflow: auto;
    margin-bottom: 10px;
  }

  .md-notes {
    white-space: normal;
  }

  .md-notes :global(h1),
  .md-notes :global(h2),
  .md-notes :global(h3),
  .md-notes :global(h4) {
    margin: 10px 0 6px 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
  }

  .md-notes :global(h1:first-child),
  .md-notes :global(h2:first-child),
  .md-notes :global(h3:first-child),
  .md-notes :global(h4:first-child) {
    margin-top: 0;
  }

  .md-notes :global(p) {
    margin: 0 0 8px 0;
  }

  .md-notes :global(p:last-child) {
    margin-bottom: 0;
  }

  .md-notes :global(ul),
  .md-notes :global(ol) {
    margin: 0 0 8px 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .md-notes :global(ul:last-child),
  .md-notes :global(ol:last-child) {
    margin-bottom: 0;
  }

  .md-notes :global(strong) {
    color: var(--text);
    font-weight: 600;
  }

  .md-notes :global(code) {
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 1px 4px;
    border-radius: 3px;
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    color: var(--text);
  }

  .md-notes :global(pre) {
    margin: 6px 0;
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--bg-subtle);
    border: 1px solid var(--border);
    overflow-x: auto;
  }

  .md-notes :global(pre code) {
    padding: 0;
    border: none;
    background: transparent;
  }

  .md-notes :global(a) {
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
  }

  .md-notes :global(blockquote) {
    margin: 6px 0;
    padding: 4px 10px;
    border-left: 2px solid var(--border-strong);
    color: var(--text-muted);
  }

  .update-progress {
    margin-top: 12px;
  }

  .bar-track {
    height: 4px;
    border-radius: 999px;
    background: var(--bg);
    border: 1px solid var(--border);
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    background: var(--positive);
    transition: width 0.15s ease;
  }
  .status-dot.connecting {
    background: var(--gold);
  }

  @media (max-width: 900px) {
    .workspace {
      grid-template-columns: 52px minmax(0, 1fr);
    }
    .sidebar-head {
      justify-content: center;
      padding: 0 6px;
    }
    .brand,
    .nav-group-label,
    .nav-label {
      display: none;
    }
    .nav-item {
      justify-content: center;
      padding: 0;
    }
  }
</style>
